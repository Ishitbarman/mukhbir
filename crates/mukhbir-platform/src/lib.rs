//! The only crate that asks the operating system about connections.
//!
//! The rest of the app uses the [`Capture`] trait, so adding Linux or macOS later means
//! adding one more implementation here.

use std::collections::HashMap;

use mukhbir_core::TcpConnection;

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

/// Reads the connections that are open right now.
pub trait Capture: Send + Sync {
    fn tcp_connections(&self) -> Result<Vec<TcpConnection>, CaptureError>;

    /// The program name of every running process, by process ID.
    fn process_names(&self) -> Result<HashMap<u32, String>, CaptureError>;
}

/// The implementation for the system we're running on.
pub fn system_capture() -> Box<dyn Capture> {
    #[cfg(windows)]
    return Box::new(windows::WindowsCapture);
    #[cfg(not(windows))]
    return Box::new(unsupported::UnsupportedCapture);
}
