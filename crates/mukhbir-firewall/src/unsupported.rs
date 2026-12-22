//! Other systems. Nothing here can block an app yet.

use crate::{FirewallError, Rule, RuleId};

pub fn all_rules() -> Result<Vec<Rule>, FirewallError> {
    Err(FirewallError::Unsupported)
}

pub fn add(_: &Rule) -> Result<(), FirewallError> {
    Err(FirewallError::Unsupported)
}

pub fn remove(_: &RuleId) -> Result<(), FirewallError> {
    Err(FirewallError::Unsupported)
}

pub fn remove_all() -> Result<(), FirewallError> {
    Err(FirewallError::Unsupported)
}

pub fn is_on() -> Result<bool, FirewallError> {
    Err(FirewallError::Unsupported)
}

pub fn new_id() -> Result<RuleId, FirewallError> {
    Err(FirewallError::Unsupported)
}

pub fn program(_: &str) -> Result<String, FirewallError> {
    Err(FirewallError::Unsupported)
}
