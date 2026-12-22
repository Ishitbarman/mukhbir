//! Stands in on systems that don't have an implementation yet.

use mukhbir_core::{Signature, Snapshot};

use mukhbir_firewall::{FirewallError, Rule, RuleId};

use crate::{Capture, CaptureError, Change, ChangeError, Firewall, Signatures};

pub struct UnsupportedCapture;

impl Capture for UnsupportedCapture {
    fn snapshot(&mut self) -> Result<Snapshot, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}

impl Signatures for UnsupportedCapture {
    fn read(&self, _: &str) -> Signature {
        Signature::NotChecked
    }
}

pub struct UnsupportedFirewall;

impl Firewall for UnsupportedFirewall {
    fn blocks(&self) -> Result<Vec<Rule>, FirewallError> {
        Err(FirewallError::Unsupported)
    }

    fn is_on(&self) -> Result<bool, FirewallError> {
        Err(FirewallError::Unsupported)
    }

    fn program(&self, _: &str) -> Result<String, FirewallError> {
        Err(FirewallError::Unsupported)
    }

    fn new_id(&self) -> Result<RuleId, FirewallError> {
        Err(FirewallError::Unsupported)
    }

    fn can_change(&self) -> bool {
        false
    }

    fn change(&self, _: &Change, _: isize) -> Result<(), ChangeError> {
        Err(ChangeError::NotInstalled)
    }
}
