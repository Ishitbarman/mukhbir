//! Made-up connections, so tests never depend on a real computer.

use std::collections::HashMap;

use mukhbir_core::TcpConnection;

use crate::{Capture, CaptureError};

#[derive(Default)]
pub struct FakeCapture {
    pub connections: Vec<TcpConnection>,
    pub names: HashMap<u32, String>,
    /// When true, every call fails.
    pub broken: bool,
}

impl FakeCapture {
    fn answer<T>(&self, value: T) -> Result<T, CaptureError> {
        if self.broken {
            return Err(CaptureError::System {
                what: "test data",
                code: 5,
            });
        }
        Ok(value)
    }
}

impl Capture for FakeCapture {
    fn tcp_connections(&self) -> Result<Vec<TcpConnection>, CaptureError> {
        self.answer(self.connections.clone())
    }

    fn process_names(&self) -> Result<HashMap<u32, String>, CaptureError> {
        self.answer(self.names.clone())
    }
}
