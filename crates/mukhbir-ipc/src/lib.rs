//! What the admin helper tells the app during a recording. Kept small, because the helper runs
//! as admin and should contain as little as possible.
//!
//! All times are in Windows' own unit: 100 nanoseconds, counted from the year 1601.

use std::net::{IpAddr, SocketAddr};

use serde::{Deserialize, Serialize};

/// One thing that happened while recording.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub time: i64,
    pub kind: EventKind,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    Started {
        process: Running,
        /// The process that really made it. A program can name another one as the parent.
        creator: u32,
    },
    Stopped {
        pid: u32,
    },
    Connected {
        pid: u32,
        to: SocketAddr,
    },
    SentUdp {
        pid: u32,
        to: SocketAddr,
    },
    /// A program looked up a website's name.
    Resolved {
        pid: u32,
        name: String,
        answers: Vec<IpAddr>,
    },
}

/// A process, from its start event or from the list of running ones.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Running {
    pub pid: u32,
    /// With `pid`, this tells it apart from every other process.
    pub created: i64,
    pub parent: u32,
    /// The full path if we have it, otherwise the file name.
    pub program: String,
}

/// Everything that could make a recording miss something.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Losses {
    /// Counted by Windows.
    pub events: u64,
    pub buffers: u64,
    /// Events we asked for but couldn't read.
    pub unreadable: u64,
    /// Events that arrived faster than we could pass them on.
    pub dropped: u64,
    /// Windows stopped sending events, or the helper ended before it was told to.
    pub ended_early: bool,
}

/// What the helper sends to the app, in this order: `Listening`, events with one `Running` among
/// them, and `Finished`. If something goes wrong it sends `Failed` and ends.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Message {
    Listening,
    Event(Event),
    Running(Vec<Running>),
    Finished(Losses),
    Failed(String),
}
