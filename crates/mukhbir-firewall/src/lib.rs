//! Mukhbir's firewall rules: what one looks like, which programs may be blocked, and how to add
//! and remove one.
//!
//! The window uses this to show a rule, and the helper uses the same code to add it, so what you
//! see is what you get. Everything that reads works without admin rights.

mod outcome;
mod refuse;
mod rule;
#[cfg(not(windows))]
mod unsupported;
#[cfg(windows)]
mod windows;

pub use outcome::Outcome;
pub use rule::{Rule, RuleId};
#[cfg(not(windows))]
pub use unsupported::{add, all_rules, is_on, new_id, program, remove, remove_all};
#[cfg(windows)]
pub use windows::{add, all_rules, is_on, new_id, program, remove, remove_all};

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum FirewallError {
    #[error("that isn't a program on this computer")]
    NotAProgram,
    #[error("Windows needs this program, so Mukhbir won't block it")]
    NeededByWindows,
    #[error("this program is already blocked")]
    AlreadyBlocked,
    #[error("that rule doesn't exist, or Mukhbir didn't add it")]
    NotOurs,
    #[error("Windows saved a different rule, so it was removed again")]
    SavedDifferently,
    #[error("admin rights are needed")]
    NeedsAdmin,
    #[error("Windows Firewall refused (error {0:#010x})")]
    System(i32),
    #[error("Mukhbir can't block apps on this system")]
    Unsupported,
}

/// The rules that Mukhbir added. Windows is always asked, because only it knows what is active.
pub fn blocks() -> Result<Vec<Rule>, FirewallError> {
    Ok(all_rules()?.into_iter().filter(Rule::is_ours).collect())
}
