//! How the helper answers. A program that ends can only leave a number behind.

use crate::FirewallError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Done,
    BadRequest,
    NotAProgram,
    NeededByWindows,
    AlreadyBlocked,
    NotOurs,
    SavedDifferently,
    NeedsAdmin,
    Failed,
}

impl Outcome {
    const ALL: [Self; 9] = [
        Self::Done,
        Self::BadRequest,
        Self::NotAProgram,
        Self::NeededByWindows,
        Self::AlreadyBlocked,
        Self::NotOurs,
        Self::SavedDifferently,
        Self::NeedsAdmin,
        Self::Failed,
    ];

    /// Not 1 or 2, because Windows and Rust use those when a program crashes.
    pub fn code(self) -> u8 {
        match self {
            Self::Done => 0,
            Self::BadRequest => 10,
            Self::NotAProgram => 11,
            Self::NeededByWindows => 12,
            Self::AlreadyBlocked => 13,
            Self::NotOurs => 14,
            Self::SavedDifferently => 15,
            Self::NeedsAdmin => 16,
            Self::Failed => 17,
        }
    }

    pub fn from_code(code: u32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|outcome| u32::from(outcome.code()) == code)
    }
}

impl From<Result<(), FirewallError>> for Outcome {
    fn from(result: Result<(), FirewallError>) -> Self {
        match result {
            Ok(()) => Self::Done,
            Err(FirewallError::NotAProgram) => Self::NotAProgram,
            Err(FirewallError::NeededByWindows) => Self::NeededByWindows,
            Err(FirewallError::AlreadyBlocked) => Self::AlreadyBlocked,
            Err(FirewallError::NotOurs) => Self::NotOurs,
            Err(FirewallError::SavedDifferently) => Self::SavedDifferently,
            Err(FirewallError::NeedsAdmin) => Self::NeedsAdmin,
            Err(FirewallError::System(_) | FirewallError::Unsupported) => Self::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_means_one_thing() {
        for outcome in Outcome::ALL {
            let code = u32::from(outcome.code());
            assert_eq!(Outcome::from_code(code), Some(outcome));
        }
        assert_eq!(Outcome::from_code(1), None);
    }
}
