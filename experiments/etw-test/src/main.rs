//! A throwaway test: do Windows' live events (ETW) give Install Watch what it needs?
//!
//! It listens for a few seconds and makes a little activity of its own. It prints only pass or
//! fail and counts, never what your apps were doing, and saves nothing.

mod events;
mod session;

use std::io::Read;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::Win32::System::Diagnostics::Etw::*;
use windows::Win32::System::Threading::GetProcessTimes;
use windows::core::{GUID, PCWSTR};

use events::{Collector, Event, Logged};
use session::{Counters, Handler, Session, wide};

const LISTENING: &str = "MukhbirEtwTest";
const OVERLOADED: &str = "MukhbirEtwOverload";
/// A made-up provider that only this test uses.
const OUR_PROVIDER: GUID = GUID::from_u128(0x6b1d3c52_94e7_4c0a_8f35_d2a97c41e06b);
const WEBSITE: &str = "example.com";
/// Reserved for documentation, so nothing ever answers.
const NOWHERE: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 1);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        [] => run(),
        ["child", v4, v6] => child(v4, v6).map(|()| 0),
        ["grandchild", v4, v6] => grandchild(v4, v6).map(|()| 0),
        _ => Err("this program takes no options".into()),
    };
    match result {
        Ok(0) => ExitCode::SUCCESS,
        Ok(failed) => {
            println!("\n{failed} check(s) FAILED");
            ExitCode::FAILURE
        }
        Err(problem) => {
            println!("STOPPED: {problem}");
            ExitCode::FAILURE
        }
    }
}

/// Starts one more process and says which one. Ends at once.
fn child(v4: &str, v6: &str) -> Result<(), String> {
    let program = std::env::current_exe().map_err(explain)?;
    let mut grandchild = Command::new(program)
        .args(["grandchild", v4, v6])
        .spawn()
        .map_err(explain)?;
    println!("{}", grandchild.id());
    grandchild.wait().map_err(explain)?;
    Ok(())
}

/// Makes two connections inside this computer, then ends at once.
fn grandchild(v4: &str, v6: &str) -> Result<(), String> {
    let port = |text: &str| text.parse::<u16>().map_err(explain);
    TcpStream::connect((Ipv4Addr::LOCALHOST, port(v4)?)).map_err(explain)?;
    if port(v6)? != 0 {
        TcpStream::connect((Ipv6Addr::LOCALHOST, port(v6)?)).map_err(explain)?;
    }
    Ok(())
}

/// Prints each result and counts the failures.
#[derive(Default)]
struct Report {
    failed: u32,
}

impl Report {
    fn check(&mut self, passed: bool, what: &str) {
        println!("{}  {what}", if passed { "PASS" } else { "FAIL" });
        self.failed += u32::from(!passed);
    }
}

fn run() -> Result<u32, String> {
    println!("Listening for a few seconds. This prints only pass or fail and counts.\n");
    let mut report = Report::default();
    let session = Session::start(LISTENING, (64, 256), Collector::default()).map_err(|error| {
        format!(
            "{error}\nThis test needs admin rights. Start PowerShell with \"Run as administrator\"."
        )
    })?;
    session.enable(&events::PROCESS, 0x10)?; // Processes only, not threads or files.
    session.enable(&events::NETWORK, 0x30)?; // IPv4 and IPv6.
    session.enable(&events::DNS, 0)?;
    report.check(true, "admin rights are enough to listen");
    std::thread::sleep(Duration::from_millis(500));

    let activity = Activity::make()?;
    let made = Instant::now();
    let mut found = activity.find(&session.handler.seen.lock().unwrap());
    while !found.is_complete(&activity) && made.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
        found = activity.find(&session.handler.seen.lock().unwrap());
    }
    let waited = made.elapsed();
    let handler = session.handler.clone();
    let counters = session.stop()?;
    let seen = handler.seen.lock().unwrap();
    activity.report(&activity.find(&seen), &mut report);

    let unreadable = handler.unreadable.lock().unwrap();
    report.check(unreadable.is_empty(), "every event could be read");
    if !unreadable.is_empty() {
        let mut kinds: Vec<_> = unreadable.iter().collect();
        kinds.sort();
        kinds.dedup();
        println!(
            "      {} not read. Event ID and version: {kinds:?}",
            unreadable.len()
        );
    }
    let nothing_lost = counters.events_lost == 0 && counters.buffers_lost == 0;
    report.check(nothing_lost, "a normal recording loses nothing");
    report.check(
        session::is_gone(LISTENING),
        "the session is gone after stopping",
    );
    println!(
        "      {} events in total, waited {} ms for ours",
        seen.len(),
        waited.as_millis()
    );
    let network = seen.iter().filter_map(|logged| match logged.event {
        Event::Connected { pid, .. } | Event::SentUdp { pid, .. } => Some(pid == logged.logged_by),
        _ => None,
    });
    let (same, different): (Vec<bool>, Vec<bool>) = network.partition(|same| *same);
    println!(
        "      Network events whose header names the same process: {}, another one: {}",
        same.len(),
        different.len()
    );

    overload(&mut report)?;
    if report.failed == 0 {
        println!("\nAll checks passed.");
    }
    Ok(report.failed)
}

/// What this test did, so we know which events must appear.
struct Activity {
    child: u32,
    child_created: i64,
    grandchild: u32,
    v4: SocketAddr,
    /// `None` when this computer has no IPv6.
    v6: Option<SocketAddr>,
    /// The address we reached for `WEBSITE`, or `None` without internet.
    website: Option<SocketAddr>,
}

#[derive(Default)]
struct Found {
    child: Option<Event>,
    grandchild: Option<Logged>,
    grandchild_stopped: Option<Logged>,
    v4: bool,
    v6: bool,
    website: bool,
    udp: bool,
    /// The answers for `WEBSITE` include the address we connected to.
    name: bool,
}

impl Activity {
    fn make() -> Result<Self, String> {
        let v4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(explain)?;
        let v4_address = v4.local_addr().map_err(explain)?;
        let v6 = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).ok();
        let v6_address = v6.as_ref().and_then(|listener| listener.local_addr().ok());
        let v6_port = v6_address.map_or(0, |address| address.port());

        let mut child = Command::new(std::env::current_exe().map_err(explain)?)
            .args([
                "child",
                &v4_address.port().to_string(),
                &v6_port.to_string(),
            ])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(explain)?;
        let mut output = String::new();
        let mut pipe = child.stdout.take().ok_or("no output from the child")?;
        pipe.read_to_string(&mut output).map_err(explain)?;
        if !child.wait().map_err(explain)?.success() {
            return Err(format!("the test's own child process failed: {output}"));
        }

        UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
            .and_then(|socket| socket.send_to(b"?", (NOWHERE, 9)))
            .map_err(explain)?;
        let website = (WEBSITE, 443)
            .to_socket_addrs()
            .ok()
            .and_then(|mut addresses| {
                addresses.find(|address| {
                    TcpStream::connect_timeout(address, Duration::from_secs(3)).is_ok()
                })
            });
        Ok(Self {
            child: child.id(),
            child_created: created(&child)?,
            grandchild: output.trim().parse().map_err(explain)?,
            v4: v4_address,
            v6: v6_address,
            website,
        })
    }

    fn find(&self, seen: &[Logged]) -> Found {
        let us = std::process::id();
        let mut found = Found::default();
        for logged in seen {
            match &logged.event {
                Event::Started { pid, .. } if *pid == self.child => {
                    found.child = Some(logged.event.clone());
                }
                Event::Started { pid, .. } if *pid == self.grandchild => {
                    found.grandchild = Some(logged.clone());
                }
                Event::Stopped { pid, .. } if *pid == self.grandchild => {
                    found.grandchild_stopped = Some(logged.clone());
                }
                Event::Connected { pid, to } if *pid == self.grandchild => {
                    found.v4 |= *to == self.v4;
                    found.v6 |= Some(*to) == self.v6;
                }
                Event::Connected { pid, to } if *pid == us => {
                    found.website |= Some(*to) == self.website;
                }
                Event::SentUdp { pid, to } if *pid == us => {
                    found.udp |= *to == SocketAddr::from((NOWHERE, 9));
                }
                Event::Resolved { pid, name, answers } if *pid == us && name == WEBSITE => {
                    let ip = self.website.map(|address| address.ip().to_string());
                    found.name |= ip.is_some_and(|ip| {
                        let mut parts = answers.split([';', ' ']);
                        parts.any(|part| part == ip || part == format!("::ffff:{ip}"))
                    });
                }
                _ => {}
            }
        }
        found
    }

    fn report(&self, found: &Found, report: &mut Report) {
        let (mut parents, mut sequences, mut time, mut path) = (false, false, false, false);
        if let (
            Some(Event::Started {
                sequence: child,
                created,
                parent,
                image,
                ..
            }),
            Some(Logged {
                event:
                    Event::Started {
                        sequence: grandchild,
                        parent: grandchilds_parent,
                        parent_sequence,
                        ..
                    },
                ..
            }),
            Some(Logged {
                event: Event::Stopped {
                    sequence: stopped, ..
                },
                ..
            }),
        ) = (&found.child, &found.grandchild, &found.grandchild_stopped)
        {
            parents = *parent == std::process::id() && *grandchilds_parent == self.child;
            sequences = *child != 0
                && child != grandchild
                && parent_sequence == child
                && stopped == grandchild;
            time = *created == self.child_created;
            path = normal_path(image).is_some_and(|path| is_this_program(&path));
        }
        report.check(
            found.child.is_some()
                && found.grandchild.is_some()
                && found.grandchild_stopped.is_some(),
            "short-lived processes are seen starting and stopping",
        );
        report.check(parents, "the parent of each process is right");
        report.check(sequences, "sequence numbers link child, parent and exit");
        report.check(time, "the start time matches what Windows says elsewhere");
        report.check(path, "the Windows device path turns into a normal path");
        report.check(found.v4, "a connection inside this computer is seen (IPv4)");
        if self.v6.is_some() {
            report.check(found.v6, "a connection inside this computer is seen (IPv6)");
        } else {
            println!("SKIP  IPv6 isn't available here");
        }
        report.check(found.udp, "a UDP destination is seen");
        if self.website.is_some() {
            report.check(found.website, "a connection to a website is seen");
            report.check(
                found.name,
                "the website's name matches that connection's address",
            );
        } else {
            println!("SKIP  no internet connection, so no website or name checks");
        }
        if let (Some(start), Some(stop)) = (&found.grandchild, &found.grandchild_stopped) {
            let lived = (stop.time - start.time) / 10_000;
            println!("      The process that connected lived for {lived} ms");
        }
    }
}

impl Found {
    fn is_complete(&self, activity: &Activity) -> bool {
        let has_website = activity.website.is_some();
        self.child.is_some()
            && self.grandchild_stopped.is_some()
            && self.v4
            && self.udp
            && (self.v6 || activity.v6.is_none())
            && ((self.website && self.name) || !has_website)
    }
}

/// Reads slowly on purpose.
#[derive(Default)]
struct Slow {
    received: AtomicU32,
}

impl Handler for Slow {
    fn handle(&self, event: &EVENT_RECORD) {
        if event.EventHeader.ProviderId == OUR_PROVIDER {
            self.received.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

/// Floods a tiny separate session with our own events, so that some must get lost.
fn overload(report: &mut Report) -> Result<(), String> {
    const SENT: u32 = 50_000;
    let session = Session::start(OVERLOADED, (4, 4), Slow::default())?;
    let mut provider = REGHANDLE::default();
    // SAFETY: the ID and the handle are valid during the call, and there is no callback.
    let result = unsafe { EventRegister(&OUR_PROVIDER, None, None, &mut provider) };
    if result != 0 {
        return Err(format!("EventRegister: error {result}"));
    }
    session.enable(&OUR_PROVIDER, 0)?;
    std::thread::sleep(Duration::from_millis(300));
    let text = wide(&"x".repeat(200));
    for _ in 0..SENT {
        // SAFETY: the provider is registered, and the text ends with a zero. A refused event is
        // one of those that Windows should count as lost.
        unsafe {
            EventWriteString(
                provider,
                TRACE_LEVEL_INFORMATION as u8,
                0,
                PCWSTR(text.as_ptr()),
            )
        };
    }
    // SAFETY: the provider was registered above and isn't used again.
    unsafe { EventUnregister(provider) };
    let handler = session.handler.clone();
    let Counters {
        events_lost,
        buffers_lost,
    } = session.stop()?;
    let received = handler.received.load(Ordering::Relaxed);
    report.check(
        received < SENT && (events_lost > 0 || buffers_lost > 0),
        "Windows says so when events are lost",
    );
    println!(
        "      Sent {SENT}, received {received}, reported lost: {events_lost} events and {buffers_lost} buffers"
    );
    report.check(
        session::is_gone(OVERLOADED),
        "the second session is gone too",
    );
    Ok(())
}

/// When the process started, in the same units as the events.
fn created(process: &std::process::Child) -> Result<i64, String> {
    let handle = HANDLE(process.as_raw_handle());
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: the handle is open as long as `process` lives, and the outputs are writable.
    unsafe { GetProcessTimes(handle, created, exited, kernel, user) }.map_err(explain)?;
    Ok(((created.dwHighDateTime as i64) << 32) | created.dwLowDateTime as i64)
}

/// Turns `\Device\HarddiskVolume3\a.exe` into `C:\a.exe`.
fn normal_path(device_path: &str) -> Option<String> {
    ('A'..='Z').find_map(|letter| {
        let drive = format!("{letter}:");
        let mut device = [0; 512];
        // SAFETY: the name ends with a zero, and Windows is told the size of the buffer.
        let length = unsafe { QueryDosDeviceW(PCWSTR(wide(&drive).as_ptr()), Some(&mut device)) };
        if length == 0 {
            return None;
        }
        let end = device.iter().position(|unit| *unit == 0)?;
        let rest = device_path.strip_prefix(&String::from_utf16_lossy(&device[..end]))?;
        // Without this, volume 3 would also match volume 30.
        rest.starts_with('\\').then(|| format!("{drive}{rest}"))
    })
}

fn is_this_program(path: &str) -> bool {
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    let this = std::env::current_exe().ok().and_then(|path| real(&path));
    this.is_some() && this == real(Path::new(path))
}

fn explain(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_paths_become_normal_paths() {
        let mut device = [0; 512];
        let drive = wide("C:");
        // SAFETY: the name ends with a zero, and Windows is told the size of the buffer.
        unsafe { QueryDosDeviceW(PCWSTR(drive.as_ptr()), Some(&mut device)) };
        let end = device.iter().position(|unit| *unit == 0).unwrap();
        let device = String::from_utf16_lossy(&device[..end]);
        let path = normal_path(&format!(r"{device}\Demo\a.exe"));
        assert_eq!(path.as_deref(), Some(r"C:\Demo\a.exe"));
        assert_eq!(normal_path(&format!(r"{device}99\Demo\a.exe")), None);
    }
}
