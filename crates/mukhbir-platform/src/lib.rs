//! The only crate that asks the operating system about apps and connections.
//!
//! The rest of the app uses the [`Capture`] trait, so adding Linux or macOS later means
//! adding one more implementation here.

use mukhbir_core::{Signature, Snapshot};

#[cfg(any(test, feature = "fake"))]
pub mod fake;
#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("the system refused to list {what} (error {code})")]
    System { what: &'static str, code: u32 },
    #[error("the system returned a damaged list of connections")]
    Malformed,
    #[error("the list of connections kept changing while it was being read")]
    Busy,
    #[error("Mukhbir can't read connections on this system yet")]
    Unsupported,
}

/// Reads what is open right now.
pub trait Capture: Send {
    /// It may remember details between calls, so that it doesn't read them again each second.
    fn snapshot(&mut self) -> Result<Snapshot, CaptureError>;
}

/// Reads who made a program. It can take a while for a large file.
pub trait Signatures: Send {
    /// Changes whenever the file does. `None` when the file can't be read.
    fn stamp(&self, path: &str) -> Option<String>;
    fn read(&self, path: &str) -> Signature;
}

pub fn system_signatures() -> Box<dyn Signatures> {
    #[cfg(windows)]
    return Box::new(windows::WindowsSignatures);
    #[cfg(not(windows))]
    return Box::new(unsupported::UnsupportedCapture);
}

/// The implementation for the system we're running on.
pub fn system_capture() -> Box<dyn Capture> {
    #[cfg(windows)]
    return Box::new(windows::WindowsCapture::default());
    #[cfg(not(windows))]
    return Box::new(unsupported::UnsupportedCapture);
}
