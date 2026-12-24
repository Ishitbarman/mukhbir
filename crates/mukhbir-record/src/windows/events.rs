//! Turns raw Windows events into the few facts a recording needs.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::SyncSender;

use mukhbir_ipc::{Event, EventKind, Running};
use windows::Win32::System::Diagnostics::Etw::*;
use windows::core::GUID;

use super::processes::Drives;
use super::session::{Handler, wide};

/// One source of events, and the only events we want from it.
pub struct Source {
    pub id: GUID,
    pub keywords: u64,
    pub events: &'static [u16],
}

const PROCESS: GUID = GUID::from_u128(0x22fb2cd6_0e7b_422b_a0c7_2fad1fd0e716);
const NETWORK: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
const DNS: GUID = GUID::from_u128(0x1c95126e_7eea_49a9_a3fe_a378b03ddb4d);

pub const SOURCES: [Source; 3] = [
    // Processes only, not threads or files. Started and stopped.
    Source {
        id: PROCESS,
        keywords: 0x10,
        events: &[1, 2],
    },
    // Connected over TCP and sent over UDP, each for IPv4 and IPv6.
    Source {
        id: NETWORK,
        keywords: 0x30,
        events: &[12, 28, 42, 58],
    },
    // A name was looked up.
    Source {
        id: DNS,
        keywords: 0,
        events: &[3008],
    },
];

/// The same program sending to the same place again within this time says nothing new.
const REPEAT: i64 = 10_000_000; // One second.
const MAX_REPEATS: usize = 10_000;

/// Runs for every event, so it must be quick. Windows drops events when it isn't.
pub struct Collector {
    pub events: SyncSender<Event>,
    pub drives: Drives,
    pub unreadable: AtomicU64,
    pub dropped: AtomicU64,
    /// Every event that Windows handed over, wanted or not.
    pub received: AtomicU64,
    pub sent_udp: Mutex<HashMap<(u32, SocketAddr), i64>>,
}

impl Handler for Collector {
    fn handle(&self, record: &EVENT_RECORD) {
        self.received.fetch_add(1, Relaxed);
        let header = &record.EventHeader;
        let id = header.EventDescriptor.Id;
        let source = SOURCES.iter().find(|source| source.id == header.ProviderId);
        if !source.is_some_and(|source| source.events.contains(&id)) {
            return;
        }
        let Some(kind) = self.read(record, id) else {
            self.unreadable.fetch_add(1, Relaxed);
            return;
        };
        let time = header.TimeStamp;
        if let EventKind::Started { process, .. } = &kind {
            self.forget(process.pid);
        }
        if let EventKind::SentUdp { pid, to } = &kind
            && self.is_repeat((*pid, *to), time)
        {
            return;
        }
        if self.events.try_send(Event { time, kind }).is_err() {
            self.dropped.fetch_add(1, Relaxed);
        }
    }
}

impl Collector {
    /// Windows can give the ID of a process that ended to a new one.
    fn forget(&self, pid: u32) {
        if let Ok(mut before) = self.sent_udp.lock() {
            before.retain(|(sender, _), _| *sender != pid);
        }
    }

    fn is_repeat(&self, sent: (u32, SocketAddr), time: i64) -> bool {
        let Ok(mut before) = self.sent_udp.lock() else {
            return false;
        };
        if before.get(&sent).is_some_and(|last| time - last < REPEAT) {
            return true;
        }
        if before.len() >= MAX_REPEATS {
            before.clear();
        }
        before.insert(sent, time);
        false
    }

    fn read(&self, record: &EVENT_RECORD, id: u16) -> Option<EventKind> {
        // The header can name another process, so the one inside the event counts.
        let pid = |name| Some(number(record, name)? as u32);
        Some(match id {
            1 => {
                let program = text(record, "ImageName")?;
                EventKind::Started {
                    process: Running {
                        pid: pid("ProcessID")?,
                        created: number(record, "CreateTime")? as i64,
                        parent: pid("ParentProcessID")?,
                        program: self.drives.normal_path(&program).unwrap_or(program),
                    },
                    creator: record.EventHeader.ProcessId,
                }
            }
            2 => EventKind::Stopped {
                pid: pid("ProcessID")?,
            },
            12 | 28 => EventKind::Connected {
                pid: pid("PID")?,
                to: destination(record)?,
            },
            42 | 58 => EventKind::SentUdp {
                pid: pid("PID")?,
                to: destination(record)?,
            },
            3008 => EventKind::Resolved {
                // This event has no process field. It's logged by the program that asks.
                pid: record.EventHeader.ProcessId,
                name: text(record, "QueryName")?,
                answers: answers(&text(record, "QueryResults")?),
            },
            _ => return None,
        })
    }
}

/// Such as `type: 5 alias.example.com;::ffff:192.0.2.1;`.
fn answers(text: &str) -> Vec<IpAddr> {
    text.split([';', ' '])
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// Addresses and ports are in network order, so their bytes are used as they are.
fn destination(record: &EVENT_RECORD) -> Option<SocketAddr> {
    let address = property(record, "daddr")?;
    let ip = if let Ok(four) = <[u8; 4]>::try_from(address.as_slice()) {
        IpAddr::V4(Ipv4Addr::from(four))
    } else {
        IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(address).ok()?))
    };
    let port = u16::from_be_bytes(property(record, "dport")?.try_into().ok()?);
    Some(SocketAddr::new(ip, port))
}

fn number(record: &EVENT_RECORD, name: &str) -> Option<u64> {
    let bytes = property(record, name)?;
    let mut all = [0; 8];
    all.get_mut(..bytes.len())?.copy_from_slice(&bytes);
    Some(u64::from_le_bytes(all))
}

fn text(record: &EVENT_RECORD, name: &str) -> Option<String> {
    let units: Vec<u16> = property(record, name)?
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

fn property(record: &EVENT_RECORD, name: &str) -> Option<Vec<u8>> {
    let name = wide(name);
    let which = [PROPERTY_DATA_DESCRIPTOR {
        PropertyName: name.as_ptr() as u64,
        ArrayIndex: u32::MAX,
        ..Default::default()
    }];
    let mut size = 0;
    // SAFETY: the event is valid during its callback, and `name` outlives both calls.
    if unsafe { TdhGetPropertySize(record, None, &which, &mut size) } != 0 {
        return None;
    }
    let mut data = vec![0; size as usize];
    // SAFETY: same as above. The buffer has the size that Windows asked for.
    (unsafe { TdhGetProperty(record, None, &which, &mut data) } == 0).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_process_with_an_old_id_is_no_repeat() {
        let collector = Collector {
            events: std::sync::mpsc::sync_channel(1).0,
            drives: Drives::read(),
            unreadable: 0.into(),
            dropped: 0.into(),
            received: 0.into(),
            sent_udp: Default::default(),
        };
        let to = "192.0.2.1:443".parse().unwrap();
        assert!(!collector.is_repeat((10, to), 1));
        assert!(collector.is_repeat((10, to), 2));
        assert!(!collector.is_repeat((10, to), REPEAT + 1));
        collector.forget(10);
        assert!(!collector.is_repeat((10, to), REPEAT + 2));
    }

    #[test]
    fn finds_the_addresses_among_the_answers() {
        let found = answers("type: 5 alias.example.com;::ffff:192.0.2.1;2001:db8::1;");
        assert_eq!(
            found,
            ["::ffff:192.0.2.1", "2001:db8::1"].map(|ip| ip.parse::<IpAddr>().unwrap())
        );
        assert!(answers("").is_empty());
    }
}
