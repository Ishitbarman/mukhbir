//! Stands in on systems that don't have an implementation yet.

use std::collections::HashMap;

use mukhbir_core::TcpConnection;

use crate::{Capture, CaptureError};

pub struct UnsupportedCapture;

impl Capture for UnsupportedCapture {
    fn tcp_connections(&self) -> Result<Vec<TcpConnection>, CaptureError> {
        Err(CaptureError::Unsupported)
    }

    fn process_names(&self) -> Result<HashMap<u32, String>, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}
