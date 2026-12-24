//! Starts a recording in a strict order, so that nothing can begin unseen:
//!
//! 1. The helper listens.
//! 2. A small test of our own proves that events arrive.
//! 3. The helper lists what is already running.
//! 4. Only then does the terminal open.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use mukhbir_core::{ProcessId, ProcessInfo, Recording, same_file};
use mukhbir_ipc::{Event, EventKind, Losses, Message, Running};
use mukhbir_record::Order;

use crate::RecordError;

/// How long each step before the terminal may take.
const PATIENCE: Duration = Duration::from_secs(10);
/// After "stop", the helper listens for three more seconds and then sends what is left.
const PATIENCE_AT_END: Duration = Duration::from_secs(30);
/// More than a very large install needs. It only protects the computer's memory.
const MAX_EVENTS: usize = 1_000_000;

/// The way to the helper. `messages` closes when it has gone.
pub struct Line {
    pub messages: Receiver<Message>,
    /// False when the helper has gone.
    pub order: Box<dyn FnMut(Order) -> bool + Send>,
}

/// Our own test: this process connected to this address, inside this computer.
pub struct SelfTest {
    pub process: ProcessId,
    pub address: SocketAddr,
}

/// What a recording needs from the operating system.
pub trait Computer: Send + 'static {
    fn self_test(&self) -> Result<SelfTest, RecordError>;
    /// Without admin rights.
    fn open_terminal(&self) -> Result<ProcessId, RecordError>;
    /// What can be found out while the processes live, such as their scripts.
    fn details(&self, processes: &[Running]) -> Vec<(ProcessId, ProcessInfo)>;
    fn now_ms(&self) -> i64;
}

/// A recording that is running.
pub struct LiveRecording {
    order: Box<dyn FnMut(Order) -> bool + Send>,
    collecting: JoinHandle<Recording>,
    /// The helper has gone, or has sent everything.
    has_ended: Arc<AtomicBool>,
    give_up: Arc<AtomicBool>,
}

fn wait(messages: &Receiver<Message>, until: Instant) -> Result<Message, RecordError> {
    let now = Instant::now();
    if now >= until {
        return Err(RecordError::NoEvents);
    }
    match messages.recv_timeout(until - now) {
        Ok(Message::Failed(problem)) => Err(RecordError::Helper(problem)),
        Ok(Message::Finished(_)) | Err(_) => Err(RecordError::NoEvents),
        Ok(message) => Ok(message),
    }
}

/// `also` is the path of a program that's already running. All of its processes count, because
/// apps like VS Code have many.
pub fn begin(
    line: Line,
    computer: impl Computer,
    also: Option<&str>,
) -> Result<LiveRecording, RecordError> {
    let Line {
        messages,
        mut order,
    } = line;
    let mut recording = Recording::default();
    if wait(&messages, Instant::now() + PATIENCE)? != Message::Listening {
        return Err(RecordError::NoEvents);
    }

    let test = computer.self_test()?;
    let until = Instant::now() + PATIENCE;
    let (mut saw_start, mut saw_connection) = (false, false);
    while !(saw_start && saw_connection) {
        if let Message::Event(event) = wait(&messages, until)? {
            match &event.kind {
                EventKind::Started { process, .. } => {
                    saw_start |= (process.pid, process.created) == test.process;
                }
                EventKind::Connected { pid, to } => {
                    saw_connection |= *pid == test.process.0 && *to == test.address;
                }
                _ => {}
            }
            recording.events.push(event);
        }
    }
    recording.hidden.push(test.process);

    if !order(Order::ListRunning) {
        return Err(RecordError::NoEvents);
    }
    let until = Instant::now() + PATIENCE;
    recording.snapshot = loop {
        match wait(&messages, until)? {
            Message::Running(running) => break running,
            Message::Event(event) => recording.events.push(event),
            _ => {}
        }
    };

    if let Some(also) = also {
        let chosen = recording
            .snapshot
            .iter()
            .filter(|process| same_file(&process.program, also));
        recording
            .roots
            .extend(chosen.map(|process| (process.pid, process.created)));
        if recording.roots.is_empty() {
            return Err(RecordError::AppHasClosed);
        }
    }

    recording.started = computer.now_ms();
    let terminal = computer.open_terminal()?;
    recording.roots.push(terminal);

    let has_ended = Arc::new(AtomicBool::new(false));
    let ended = has_ended.clone();
    let give_up = Arc::new(AtomicBool::new(false));
    let gave_up = give_up.clone();
    let collecting = std::thread::spawn(move || {
        let recording = collect(recording, terminal, &messages, &computer, &gave_up);
        ended.store(true, Relaxed);
        recording
    });
    Ok(LiveRecording {
        order,
        collecting,
        has_ended,
        give_up,
    })
}

fn collect(
    mut recording: Recording,
    terminal: ProcessId,
    messages: &Receiver<Message>,
    computer: &impl Computer,
    give_up: &AtomicBool,
) -> Recording {
    let mut details: HashMap<_, _> = computer.details(&recording.snapshot).into_iter().collect();
    let mut dropped = 0;
    // Stays like this unless the helper says how it went.
    let mut losses = Losses {
        ended_early: true,
        ..Default::default()
    };
    while !give_up.load(Relaxed) {
        let message = match messages.recv_timeout(Duration::from_millis(100)) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        match message {
            Message::Event(event) if recording.events.len() < MAX_EVENTS => {
                if let EventKind::Started { process, .. } = &event.kind {
                    details.extend(computer.details(std::slice::from_ref(process)));
                }
                recording.events.push(event);
            }
            Message::Event(Event { .. }) => dropped += 1,
            Message::Finished(all) => {
                losses = all;
                break;
            }
            Message::Failed(_) => break,
            Message::Listening | Message::Running(_) => {}
        }
    }
    losses.dropped += dropped;
    // We started it ourselves, so there is no script to look for.
    details.insert(terminal, ProcessInfo::default());
    recording.stopped = computer.now_ms();
    recording.details = details;
    recording.losses = losses;
    recording
}

impl LiveRecording {
    /// True when it stopped by itself, so waiting longer is no use.
    pub fn has_ended(&self) -> bool {
        self.has_ended.load(Relaxed)
    }

    /// Takes a few seconds, because some events come late.
    pub fn stop(self) -> Result<Recording, RecordError> {
        self.stop_within(PATIENCE_AT_END)
    }

    fn stop_within(mut self, patience: Duration) -> Result<Recording, RecordError> {
        // If the helper has gone, the recording says so itself.
        let _ = (self.order)(Order::Stop);
        let until = Instant::now() + patience;
        while !self.collecting.is_finished() {
            let late = Instant::now().saturating_duration_since(until);
            // A helper that hangs must not cost us what it already sent. That's then incomplete.
            self.give_up.store(late > Duration::ZERO, Relaxed);
            if late > PATIENCE {
                return Err(RecordError::NoAnswer);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.collecting.join().map_err(|_| RecordError::NoAnswer)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc::{Sender, channel};

    use super::*;

    const TEST: ProcessId = (70, 90);
    const TERMINAL: ProcessId = (10, 100);

    #[derive(Clone, Default)]
    struct FakeComputer {
        steps: Arc<Mutex<Vec<&'static str>>>,
    }

    impl Computer for FakeComputer {
        fn self_test(&self) -> Result<SelfTest, RecordError> {
            self.steps.lock().unwrap().push("test");
            let address = address();
            Ok(SelfTest {
                process: TEST,
                address,
            })
        }
        fn open_terminal(&self) -> Result<ProcessId, RecordError> {
            self.steps.lock().unwrap().push("terminal");
            Ok(TERMINAL)
        }
        fn details(&self, _: &[Running]) -> Vec<(ProcessId, ProcessInfo)> {
            vec![]
        }
        fn now_ms(&self) -> i64 {
            1
        }
    }

    fn address() -> SocketAddr {
        "127.0.0.1:5000".parse().unwrap()
    }

    fn started((pid, created): ProcessId) -> Message {
        let process = Running {
            pid,
            created,
            parent: 5,
            program: r"C:\Demo\demo.exe".into(),
        };
        let kind = EventKind::Started {
            process,
            creator: 5,
        };
        Message::Event(Event {
            time: created,
            kind,
        })
    }

    fn connected(pid: u32, to: SocketAddr) -> Message {
        Message::Event(Event {
            time: 95,
            kind: EventKind::Connected { pid, to },
        })
    }

    /// `computer.steps` also notes when the helper is asked for something.
    fn helper(computer: &FakeComputer) -> (Sender<Message>, Line) {
        let (sender, messages) = channel();
        let steps = computer.steps.clone();
        let order = move |order| {
            let step = match order {
                Order::ListRunning => "list",
                Order::Stop => "stop",
            };
            steps.lock().unwrap().push(step);
            true
        };
        (
            sender,
            Line {
                messages,
                order: Box::new(order),
            },
        )
    }

    fn all_good() -> Vec<Message> {
        vec![
            Message::Listening,
            started(TEST),
            connected(TEST.0, address()),
            Message::Running(vec![]),
        ]
    }

    /// The helper says this, and then goes away.
    fn begin_with(
        messages: Vec<Message>,
    ) -> (Vec<&'static str>, Result<LiveRecording, RecordError>) {
        let computer = FakeComputer::default();
        let (sender, line) = helper(&computer);
        messages
            .into_iter()
            .for_each(|message| sender.send(message).unwrap());
        drop(sender);
        let result = begin(line, computer.clone(), None);
        (computer.steps.lock().unwrap().clone(), result)
    }

    #[test]
    fn the_terminal_opens_last() {
        let (steps, result) = begin_with(all_good());
        assert!(result.is_ok());
        assert_eq!(steps, ["test", "list", "terminal"]);
    }

    #[test]
    fn the_terminal_never_opens_if_a_check_fails() {
        let other_place = "127.0.0.1:5001".parse().unwrap();
        let mut cases: Vec<Vec<Message>> = vec![
            vec![],
            vec![Message::Failed("no admin rights".into())],
            // Started twice, but the connection was never seen, or was another one.
            vec![Message::Listening, started(TEST), started(TEST)],
            vec![
                Message::Listening,
                started(TEST),
                connected(TEST.0, other_place),
            ],
            vec![Message::Listening, started(TEST), connected(71, address())],
            // The same process ID, but another process.
            vec![
                Message::Listening,
                started((70, 91)),
                connected(TEST.0, address()),
            ],
            vec![Message::Listening, connected(TEST.0, address())],
            vec![Message::Listening, Message::Finished(Losses::default())],
        ];
        let mut without_list = all_good();
        without_list.pop();
        cases.push(without_list);
        for messages in cases {
            let (steps, result) = begin_with(messages.clone());
            assert!(result.is_err(), "{messages:?}");
            assert!(!steps.contains(&"terminal"), "{messages:?}");
        }
    }

    #[test]
    fn collects_until_the_helper_has_finished() {
        let computer = FakeComputer::default();
        let (sender, line) = helper(&computer);
        all_good()
            .into_iter()
            .for_each(|message| sender.send(message).unwrap());
        let live = begin(line, computer.clone(), None).unwrap();
        assert!(!live.has_ended());
        sender.send(started(TERMINAL)).unwrap();
        let losses = Losses {
            events: 3,
            ..Default::default()
        };
        sender.send(Message::Finished(losses.clone())).unwrap();
        let recording = live.stop().unwrap();
        assert_eq!(recording.losses, losses);
        assert_eq!(recording.events.len(), 3);
        assert_eq!(
            (recording.roots, recording.hidden),
            (vec![TERMINAL], vec![TEST])
        );
        assert_eq!(computer.steps.lock().unwrap().last(), Some(&"stop"));
    }

    #[test]
    fn every_process_of_a_chosen_app_is_recorded_too() {
        let running = |pid, name: &str| Running {
            pid,
            created: 1,
            parent: 0,
            program: format!(r"C:\Demo\{name}"),
        };
        for (also, roots) in [
            (
                r"c:\demo\EDITOR.exe",
                Some(vec![(21, 1), (23, 1), TERMINAL]),
            ),
            (r"C:\Demo\closed.exe", None),
        ] {
            let computer = FakeComputer::default();
            let (sender, line) = helper(&computer);
            let mut messages = all_good();
            let list = vec![
                running(21, "editor.exe"),
                running(22, "other.exe"),
                running(23, "editor.exe"),
            ];
            *messages.last_mut().unwrap() = Message::Running(list);
            messages
                .into_iter()
                .for_each(|message| sender.send(message).unwrap());
            drop(sender);
            let result = begin(line, computer.clone(), Some(also));
            let opened = computer.steps.lock().unwrap().contains(&"terminal");
            assert_eq!(opened, roots.is_some());
            assert_eq!(result.ok().map(|live| live.stop().unwrap().roots), roots);
        }
    }

    #[test]
    fn events_do_not_extend_the_deadline() {
        let (sender, messages) = channel();
        sender.send(Message::Listening).unwrap();
        assert!(matches!(
            wait(&messages, Instant::now()),
            Err(RecordError::NoEvents)
        ));
    }

    #[test]
    fn a_helper_that_hangs_does_not_cost_the_recording() {
        let computer = FakeComputer::default();
        let (sender, line) = helper(&computer);
        for message in all_good() {
            sender.send(message).unwrap();
        }
        let live = begin(line, computer, None).unwrap();
        sender.send(started((20, 200))).unwrap();
        // It stays connected, but never says that it's done.
        let recording = live.stop_within(Duration::from_millis(300)).unwrap();
        assert!(recording.losses.ended_early);
        assert!(!recording.events.is_empty());
        drop(sender);
    }

    #[test]
    fn a_helper_that_disappears_makes_it_incomplete() {
        let (_, result) = begin_with(all_good());
        let live = result.unwrap();
        while !live.has_ended() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(live.stop().unwrap().losses.ended_early);
    }
}
