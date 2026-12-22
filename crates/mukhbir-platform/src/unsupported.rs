//! Stands in on systems that don't have an implementation yet.

use mukhbir_core::{Signature, Snapshot};

use crate::{Capture, CaptureError, Signatures};

pub struct UnsupportedCapture;

impl Capture for UnsupportedCapture {
    fn snapshot(&mut self) -> Result<Snapshot, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}

impl Signatures for UnsupportedCapture {
    fn stamp(&self, _: &str) -> Option<String> {
        None
    }

    fn read(&self, _: &str) -> Signature {
        Signature::NotChecked
    }
}
