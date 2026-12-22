//! What we know about the program behind a connection.

use std::collections::HashMap;

use crate::{TcpConnection, UdpListener};

/// Everything read from the operating system in one go.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub connections: Vec<TcpConnection>,
    pub listeners: Vec<UdpListener>,
    /// The processes that own them, by process ID. Missing when one has already ended.
    pub processes: HashMap<u32, ProcessInfo>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProcessInfo {
    /// The file name, such as `demo.exe`.
    pub name: String,
    /// The full path. `None` when it can't be read without admin rights.
    pub path: Option<String>,
    /// Milliseconds since 1970. `None` when it can't be read without admin rights.
    pub started: Option<i64>,
    /// The Windows services running inside this process.
    pub services: Vec<String>,
    pub script: Script,
}

/// Programs like `node.exe` run other people's code, so their own name says little.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Script {
    /// An ordinary program.
    #[default]
    NotAHost,
    Identified {
        path: String,
        package: Option<String>,
    },
    /// Code that was typed or piped in, or a command line we couldn't be sure about.
    NotIdentified,
    /// The command line can't be read without admin rights.
    NeedsAdmin,
}
