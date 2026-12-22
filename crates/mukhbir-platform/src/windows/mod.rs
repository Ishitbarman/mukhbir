//! Windows: connections from IP Helper, names from the process list. Neither needs admin.

mod processes;
mod tcp_table;

use std::collections::HashMap;

use mukhbir_core::TcpConnection;

use crate::{Capture, CaptureError};

pub struct WindowsCapture;

impl Capture for WindowsCapture {
    fn tcp_connections(&self) -> Result<Vec<TcpConnection>, CaptureError> {
        let mut connections = tcp_table::ipv4()?;
        connections.extend(tcp_table::ipv6()?);
        Ok(connections)
    }

    fn process_names(&self) -> Result<HashMap<u32, String>, CaptureError> {
        processes::names()
    }
}
