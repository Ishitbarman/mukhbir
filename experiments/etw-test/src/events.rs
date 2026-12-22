//! Turns raw Windows events into the few facts this test needs.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Mutex;

use windows::Win32::System::Diagnostics::Etw::*;
use windows::core::GUID;

use crate::session::{Handler, wide};

pub const PROCESS: GUID = GUID::from_u128(0x22fb2cd6_0e7b_422b_a0c7_2fad1fd0e716);
pub const NETWORK: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
pub const DNS: GUID = GUID::from_u128(0x1c95126e_7eea_49a9_a3fe_a378b03ddb4d);

#[derive(Clone, Debug)]
pub enum Event {
    Started {
        pid: u32,
        sequence: u64,
        created: i64,
        parent: u32,
        parent_sequence: u64,
        image: String,
    },
    Stopped {
        pid: u32,
        sequence: u64,
    },
    Connected {
        pid: u32,
        to: SocketAddr,
    },
    SentUdp {
        pid: u32,
        to: SocketAddr,
    },
    Resolved {
        pid: u32,
        name: String,
        answers: String,
    },
}

/// The process that Windows says logged the event, the time, and what happened.
#[derive(Clone, Debug)]
pub struct Logged {
    pub logged_by: u32,
    pub time: i64,
    pub event: Event,
}

#[derive(Default)]
pub struct Collector {
    pub seen: Mutex<Vec<Logged>>,
    /// Events we asked for but couldn't read.
    pub unreadable: Mutex<Vec<(u16, u8)>>,
}

impl Handler for Collector {
    fn handle(&self, record: &EVENT_RECORD) {
        let header = &record.EventHeader;
        let id = header.EventDescriptor.Id;
        let wanted = match header.ProviderId {
            PROCESS => matches!(id, 1 | 2),
            NETWORK => matches!(id, 12 | 28 | 42 | 58),
            DNS => id == 3008,
            _ => false,
        };
        if !wanted {
            return;
        }
        match read(record, id) {
            Some(event) => self.seen.lock().unwrap().push(Logged {
                logged_by: header.ProcessId,
                time: header.TimeStamp,
                event,
            }),
            None => {
                let version = header.EventDescriptor.Version;
                self.unreadable.lock().unwrap().push((id, version));
            }
        }
    }
}

fn read(record: &EVENT_RECORD, id: u16) -> Option<Event> {
    Some(match id {
        1 => Event::Started {
            pid: number(record, "ProcessID")? as u32,
            sequence: number(record, "ProcessSequenceNumber")?,
            created: number(record, "CreateTime")? as i64,
            parent: number(record, "ParentProcessID")? as u32,
            parent_sequence: number(record, "ParentProcessSequenceNumber")?,
            image: text(record, "ImageName")?,
        },
        2 => Event::Stopped {
            pid: number(record, "ProcessID")? as u32,
            sequence: number(record, "ProcessSequenceNumber")?,
        },
        12 | 28 => Event::Connected {
            pid: number(record, "PID")? as u32,
            to: destination(record)?,
        },
        42 | 58 => Event::SentUdp {
            pid: number(record, "PID")? as u32,
            to: destination(record)?,
        },
        3008 => Event::Resolved {
            // This event has no process field, so the header is all we have.
            pid: record.EventHeader.ProcessId,
            name: text(record, "QueryName")?,
            answers: text(record, "QueryResults")?,
        },
        _ => return None,
    })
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
