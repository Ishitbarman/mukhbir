//! The only crate that asks the operating system about apps and connections.
//!
//! The rest of the app uses the [`Capture`] trait, so adding Linux or macOS later means
//! adding one more implementation here.

use mukhbir_core::{Signature, Snapshot};
use mukhbir_firewall::{FirewallError, Outcome, Rule, RuleId};

pub use recording::{Computer, Line, LiveRecording, SelfTest, begin};
#[cfg(windows)]
pub use windows::{WindowsRecorder, ran_self_test};

#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod recording;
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

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum RecordError {
    #[error("you said no, so nothing was recorded")]
    Declined,
    #[error("recording works only when Mukhbir is installed in Program Files")]
    NotInstalled,
    #[error("Mukhbir is running as admin, and so would everything you install. Start it normally")]
    AlreadyAdmin,
    #[error("Mukhbir's helper could not start (error {0})")]
    NotStarted(u32),
    #[error("Mukhbir's helper didn't answer")]
    NoAnswer,
    #[error("Mukhbir couldn't talk to its helper ({0})")]
    Pipe(String),
    #[error("Mukhbir's helper couldn't record ({0})")]
    Helper(String),
    #[error("Mukhbir's own test couldn't run ({0})")]
    SelfTest(String),
    #[error("Windows didn't report Mukhbir's own test, so a recording would miss things too")]
    NoEvents,
    #[error("the app you chose has closed")]
    AppHasClosed,
    #[error("the terminal couldn't open ({0})")]
    Terminal(String),
    #[error("Mukhbir can't record on this system yet")]
    Unsupported,
}

/// Records what an install does, with the helper's admin rights.
pub trait Recorder: Send + Sync {
    /// Says why not, before Windows asks anything.
    fn can_record(&self) -> Result<(), RecordError>;
    /// Returns once the terminal is open. `also` is a program that's already running and should
    /// be recorded too. `window` is where Windows' question belongs.
    fn start(&self, also: Option<&str>, window: isize) -> Result<LiveRecording, RecordError>;
}

/// Reads what is open right now.
pub trait Capture: Send {
    /// It may remember details between calls, so that it doesn't read them again each second.
    fn snapshot(&mut self) -> Result<Snapshot, CaptureError>;
}

/// Reads who made a program. It can take a while for a large file.
pub trait Signatures: Send {
    fn read(&self, path: &str) -> Signature;
}

/// One change to the firewall, which needs admin rights.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Block(Rule),
    Unblock(RuleId),
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum ChangeError {
    #[error("you said no, so nothing changed")]
    Declined,
    #[error("blocking works only when Mukhbir is installed in Program Files")]
    NotInstalled,
    #[error("Mukhbir's helper could not start (error {0})")]
    NotStarted(u32),
    #[error("Mukhbir's helper didn't answer")]
    NoAnswer,
    #[error("{}", refusal(*.0))]
    Refused(Outcome),
}

fn refusal(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::NotAProgram => "that isn't a program on this computer",
        Outcome::NeededByWindows => "Windows needs this program, so Mukhbir won't block it",
        Outcome::AlreadyBlocked => "this program is already blocked",
        Outcome::NotOurs => "that rule doesn't exist, or Mukhbir didn't add it",
        Outcome::SavedDifferently => "Windows saved a different rule, so it was removed again",
        Outcome::NeedsAdmin => "Windows didn't give Mukhbir's helper admin rights",
        Outcome::Done | Outcome::BadRequest | Outcome::Failed => "Windows Firewall refused",
    }
}

/// Reads Mukhbir's rules, and asks the helper to change them.
pub trait Firewall: Send + Sync {
    fn blocks(&self) -> Result<Vec<Rule>, FirewallError>;
    fn is_on(&self) -> Result<bool, FirewallError>;
    /// The real place of a program that may be blocked.
    fn program(&self, path: &str) -> Result<String, FirewallError>;
    fn new_id(&self) -> Result<RuleId, FirewallError>;
    /// False when this copy isn't installed, so that nobody could trust its helper.
    fn can_change(&self) -> bool;
    /// Windows asks the user first. `window` is where that question belongs.
    fn change(&self, change: &Change, window: isize) -> Result<(), ChangeError>;
}

pub fn system_recorder() -> Box<dyn Recorder> {
    #[cfg(windows)]
    return Box::new(windows::WindowsRecorder::default());
    #[cfg(not(windows))]
    return Box::new(unsupported::UnsupportedCapture);
}

pub fn system_firewall() -> Box<dyn Firewall> {
    #[cfg(windows)]
    return Box::new(windows::WindowsFirewall);
    #[cfg(not(windows))]
    return Box::new(unsupported::UnsupportedFirewall);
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
