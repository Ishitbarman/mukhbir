//! Made-up connections, so tests never depend on a real computer.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use mukhbir_core::{Signature, Snapshot};

use mukhbir_firewall::{FirewallError, Rule, RuleId};

use crate::{Capture, CaptureError, Change, ChangeError, Firewall, Signatures};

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
    fn read(&self, path: &str) -> Signature {
        self.0.get(path).cloned().unwrap_or(Signature::NotChecked)
    }
}

/// A firewall that only exists in memory. Clones share it, so a test can look inside.
#[derive(Clone, Default)]
pub struct FakeFirewall(pub Arc<Mutex<FakeRules>>);

#[derive(Default)]
pub struct FakeRules {
    pub rules: Vec<Rule>,
    pub is_off: bool,
    /// When true, the rules can't be read.
    pub is_broken: bool,
    /// The user says no to every question.
    pub declines: bool,
    ids: u128,
}

impl Firewall for FakeFirewall {
    fn blocks(&self) -> Result<Vec<Rule>, FirewallError> {
        let fake = self.0.lock().unwrap();
        match fake.is_broken {
            true => Err(FirewallError::System(5)),
            false => Ok(fake.rules.clone()),
        }
    }

    fn is_on(&self) -> Result<bool, FirewallError> {
        Ok(!self.0.lock().unwrap().is_off)
    }

    fn program(&self, path: &str) -> Result<String, FirewallError> {
        match path.ends_with("svchost.exe") {
            true => Err(FirewallError::NeededByWindows),
            false => Ok(path.into()),
        }
    }

    fn new_id(&self) -> Result<RuleId, FirewallError> {
        let mut fake = self.0.lock().unwrap();
        fake.ids += 1;
        Ok(RuleId::parse(&format!("{:032x}", fake.ids)).unwrap())
    }

    fn can_change(&self) -> bool {
        true
    }

    fn change(&self, change: &Change, _: isize) -> Result<(), ChangeError> {
        let mut fake = self.0.lock().unwrap();
        if fake.declines {
            return Err(ChangeError::Declined);
        }
        match change {
            Change::Block(rule) => fake.rules.push(rule.clone()),
            Change::Unblock(id) => fake.rules.retain(|rule| rule.id().as_ref() != Some(id)),
        }
        Ok(())
    }
}
