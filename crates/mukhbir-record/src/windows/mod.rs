mod events;
mod pipe;
mod processes;
mod session;

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{RecvTimeoutError, TryRecvError, channel, sync_channel};
use std::time::{Duration, Instant};

use mukhbir_ipc::{Event, Losses, Message};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{Owned, w};

use self::events::{Collector, SOURCES};
use self::pipe::Sender;
pub use self::pipe::{OrderSender, Pipes, Receiver, is_on_a_local_drive};
use self::processes::Drives;
use self::session::Session;
use crate::{Channel, Order};

/// Windows keeps running after a crash with this name, so the next recording can stop it.
const SESSION: &str = "MukhbirInstallWatch";
/// The size of one buffer in KB, and how many there may be.
const BUFFERS: (u32, u32) = (64, 256);
/// How many events may wait for the pipe.
const WAITING: usize = 100_000;
/// Windows holds events back for up to a second. A short script would be gone by then, and the
/// app couldn't find out its name any more.
const HURRY: Duration = Duration::from_millis(20);
/// Some events come a little late.
const AFTER_STOP: Duration = Duration::from_secs(3);

/// Records until the app says stop or goes away. This is what the helper runs.
pub fn record(channel: &Channel) -> Result<(), String> {
    let (mut sender, mut orders) = pipe::connect(channel).map_err(|error| error.to_string())?;
    let result = listen(&mut sender, move || orders.receive());
    if let Err(problem) = &result {
        // The app may have gone. Then nobody needs to know.
        let _ = sender.send(&Message::Failed(problem.clone()));
    }
    result
}

/// Stops what a crashed helper left behind.
pub fn clean_up() {
    session::stop_leftover(SESSION);
}

fn listen(
    sender: &mut Sender,
    mut next_order: impl FnMut() -> Option<Order> + Send + 'static,
) -> Result<(), String> {
    // SAFETY: the name ends with a zero. `Owned` closes the handle, and Windows does so after a
    // crash. `GetLastError` directly follows the call it belongs to.
    let (_only_one, is_second) = unsafe {
        let lock = CreateMutexW(None, false, w!(r"Global\MukhbirInstallWatch"));
        let is_second = GetLastError() == ERROR_ALREADY_EXISTS;
        (
            Owned::new(lock.map_err(|error| error.message())?),
            is_second,
        )
    };
    if is_second {
        return Err("another recording is running".into());
    }

    let (to_app, events) = sync_channel::<Event>(WAITING);
    let collector = Collector {
        events: to_app,
        drives: Drives::read(),
        unreadable: AtomicU64::new(0),
        dropped: AtomicU64::new(0),
        received: AtomicU64::new(0),
        sent_udp: Default::default(),
    };
    let session = Session::start(SESSION, BUFFERS, collector)?;
    for source in &SOURCES {
        session.enable(source)?;
    }
    let gone = |error: std::io::Error| format!("the app has gone ({error})");
    sender.send(&Message::Listening).map_err(gone)?;

    let (new_order, orders) = channel();
    std::thread::spawn(move || {
        while let Some(order) = next_order() {
            if new_order.send(order).is_err() {
                break;
            }
        }
    });

    let mut stop_at = None;
    let mut hurried = Instant::now();
    let mut ended_early = false;
    while stop_at.is_none_or(|time| Instant::now() < time) {
        match events.recv_timeout(HURRY) {
            Ok(event) => sender.send(&Message::Event(event)).map_err(gone)?,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if hurried.elapsed() >= HURRY {
            session.hurry();
            hurried = Instant::now();
        }
        match orders.try_recv() {
            Ok(Order::ListRunning) => {
                let running = processes::running().map_err(|error| error.message())?;
                sender.send(&Message::Running(running)).map_err(gone)?;
            }
            Ok(Order::Stop) => stop_at = Some(Instant::now() + AFTER_STOP),
            Err(TryRecvError::Disconnected) if stop_at.is_none() => {
                return Err("the app has gone".into());
            }
            Err(_) => {}
        }
        if session.has_ended() {
            ended_early = true;
            break;
        }
    }

    let collector = session.handler.clone();
    let counters = session.stop();
    // What was still on its way.
    while let Ok(event) = events.try_recv() {
        sender.send(&Message::Event(event)).map_err(gone)?;
    }
    let (counters, ended_badly) = match counters {
        Ok(counters) => (counters, false),
        Err(_) => (Default::default(), true),
    };
    let losses = Losses {
        events: counters.events_lost.into(),
        buffers: counters.buffers_lost.into(),
        unreadable: collector.unreadable.load(Relaxed),
        dropped: collector.dropped.load(Relaxed),
        ended_early: ended_early || ended_badly,
    };
    sender.send(&Message::Finished(losses)).map_err(gone)
}
