//! Stands in on systems that don't have an implementation yet.

use mukhbir_core::Snapshot;

use crate::{Capture, CaptureError};

pub struct UnsupportedCapture;

impl Capture for UnsupportedCapture {
    fn snapshot(&mut self) -> Result<Snapshot, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}
