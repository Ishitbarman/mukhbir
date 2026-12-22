//! Made-up connections, so tests never depend on a real computer.

use mukhbir_core::Snapshot;

use crate::{Capture, CaptureError};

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
