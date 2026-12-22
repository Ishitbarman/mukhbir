//! Made-up connections, so tests never depend on a real computer.

use std::collections::HashMap;

use mukhbir_core::{Signature, Snapshot};

use crate::{Capture, CaptureError, Signatures};

#[derive(Default)]
pub struct FakeCapture {
    pub snapshot: Snapshot,
    /// When true, every call fails.
    pub broken: bool,
}

impl Capture for FakeCapture {
    fn snapshot(&mut self) -> Result<Snapshot, CaptureError> {
        if self.broken {
            return Err(CaptureError::System {
                what: "test data",
                code: 5,
            });
        }
        Ok(self.snapshot.clone())
    }
}

/// Signatures by path. Other files can't be read.
#[derive(Default)]
pub struct FakeSignatures(pub HashMap<String, Signature>);

impl Signatures for FakeSignatures {
    fn stamp(&self, path: &str) -> Option<String> {
        self.0.get(path).map(|signature| format!("{signature:?}"))
    }

    fn read(&self, path: &str) -> Signature {
        self.0.get(path).cloned().unwrap_or(Signature::NotChecked)
    }
}
