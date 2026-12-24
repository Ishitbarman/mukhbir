//! Blocking an app and undoing it.
//!
//! The window never sends a path or a rule. It names a row, gets the exact rule to show, and can
//! then only say yes to that one.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use mukhbir_core::{
    ActiveBlock, BlockFacts, block_status, block_warnings, file_name, safe_label, safe_path,
    same_file,
};
use mukhbir_firewall::{Rule, RuleId};
use mukhbir_platform::{Change, Firewall};
use serde::Serialize;

use crate::monitor::lock;

/// A rule that the user can still say yes to.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    id: String,
    app: String,
    rule: Rule,
    warnings: Vec<String>,
    /// False when this copy isn't installed.
    can_change: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedApp {
    id: String,
    app: String,
    rule: Rule,
    since: Option<i64>,
    failed: Option<i64>,
    status: String,
    is_problem: bool,
}

impl BlockedApp {
    pub fn is_problem(&self) -> bool {
        self.is_problem
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedApps {
    pub apps: Vec<BlockedApp>,
    pub can_change: bool,
}

/// What Windows Firewall said the last time we asked.
#[derive(Clone)]
pub struct Seen {
    pub rules: Vec<Rule>,
    pub is_on: bool,
    at: Instant,
}

pub struct Blocks {
    firewall: Box<dyn Firewall>,
    offered: Mutex<Option<Rule>>,
    seen: Mutex<Option<Seen>>,
    /// Held while Windows asks the user, so that there is only one question at a time.
    asking: Mutex<()>,
}

impl Blocks {
    pub fn new(firewall: Box<dyn Firewall>) -> Self {
        Self {
            firewall,
            offered: Mutex::new(None),
            seen: Mutex::new(None),
            asking: Mutex::new(()),
        }
    }

    /// The rules, asking Windows again when the last answer is older than `max_age`.
    pub fn seen(&self, max_age: Duration) -> Result<Seen, String> {
        let mut seen = lock(&self.seen);
        if let Some(seen) = seen.as_ref().filter(|seen| seen.at.elapsed() < max_age) {
            return Ok(seen.clone());
        }
        *seen = None;
        let at = Instant::now();
        let rules = self.firewall.blocks().map_err(|error| error.to_string())?;
        let is_on = self.firewall.is_on().map_err(|error| error.to_string())?;
        Ok(seen.insert(Seen { rules, is_on, at }).clone())
    }

    pub fn preview(&self, path: &str) -> Result<Preview, String> {
        let program = self
            .firewall
            .program(path)
            .map_err(|error| error.to_string())?;
        let seen = self.seen(Duration::ZERO)?;
        if seen
            .rules
            .iter()
            .any(|rule| same_file(&rule.program, &program))
        {
            return Err("this program is already blocked".into());
        }
        let id = self.firewall.new_id().map_err(|error| error.to_string())?;
        let rule = Rule::block(&id, &program);
        let preview = Preview {
            id: id.as_str().into(),
            app: safe_label(file_name(&program)),
            rule: shown(&rule),
            warnings: block_warnings(&program),
            can_change: self.firewall.can_change(),
        };
        *lock(&self.offered) = Some(rule);
        Ok(preview)
    }

    /// Adds the rule from the newest preview, if `id` is the one that was shown.
    pub fn block(&self, id: &str, window: isize) -> Result<(), String> {
        let offered = lock(&self.offered).clone();
        let rule = offered
            .filter(|rule| rule.id().is_some_and(|offered| offered.as_str() == id))
            .ok_or("that rule isn't on screen any more")?;
        self.change(&Change::Block(rule.clone()), window)?;
        // Unless the window has asked about another app in the meantime.
        lock(&self.offered).take_if(|offered| *offered == rule);
        // The helper has checked too, but only this proves it to us.
        match self.seen(Duration::ZERO)?.rules.contains(&rule) {
            true => Ok(()),
            false => Err("Windows Firewall doesn't have the rule".into()),
        }
    }

    pub fn unblock(&self, id: &str, window: isize) -> Result<(), String> {
        let id = RuleId::parse(id).ok_or("that rule doesn't exist")?;
        let is_there = |seen: &Seen| {
            seen.rules
                .iter()
                .any(|rule| rule.id().as_ref() == Some(&id))
        };
        if !is_there(&self.seen(Duration::ZERO)?) {
            return Ok(()); // Someone removed it already, so there is nothing to ask.
        }
        self.change(&Change::Unblock(id.clone()), window)?;
        match is_there(&self.seen(Duration::ZERO)?) {
            true => Err("Windows Firewall still has the rule".into()),
            false => Ok(()),
        }
    }

    fn change(&self, change: &Change, window: isize) -> Result<(), String> {
        let Ok(_asking) = self.asking.try_lock() else {
            return Err("Windows is already asking you about another change".into());
        };
        let result = self.firewall.change(change, window);
        // Whatever happened, the old answer may be wrong now.
        *lock(&self.seen) = None;
        result.map_err(|error| error.to_string())
    }

    /// `facts` can be empty when the history can't be used. Undo still works then.
    pub fn list(&self, seen: &Seen, facts: &[BlockFacts]) -> BlockedApps {
        let app = |rule: &Rule| {
            let id = rule.id()?;
            let nothing = BlockFacts::default();
            let facts = facts.iter().find(|facts| facts.id == id.as_str());
            let facts = facts.unwrap_or(&nothing);
            let (status, is_problem) = block_status(facts, is_unchanged(rule), seen.is_on);
            Some(BlockedApp {
                id: id.as_str().into(),
                app: safe_label(file_name(&rule.program)),
                rule: shown(rule),
                since: facts.since,
                failed: facts.failed,
                status,
                is_problem,
            })
        };
        let mut apps: Vec<_> = seen.rules.iter().filter_map(app).collect();
        apps.sort_by_key(|app| (app.app.to_lowercase(), app.id.clone()));
        BlockedApps {
            apps,
            can_change: self.firewall.can_change(),
        }
    }
}

pub fn active(rules: &[Rule]) -> Vec<ActiveBlock> {
    let active = |rule: &Rule| {
        Some(ActiveBlock {
            id: rule.id()?.as_str().into(),
            program: rule.program.clone(),
        })
    };
    rules.iter().filter_map(active).collect()
}

pub fn is_unchanged(rule: &Rule) -> bool {
    rule.id()
        .is_some_and(|id| *rule == Rule::block(&id, &rule.program))
}

/// The same rule, with every text safe to show.
fn shown(rule: &Rule) -> Rule {
    Rule {
        description: safe_label(&rule.description),
        program: safe_path(&rule.program),
        limits: safe_label(&rule.limits),
        ..rule.clone()
    }
}

#[cfg(test)]
mod tests {
    use mukhbir_platform::fake::FakeFirewall;

    use super::*;

    const DEMO: &str = r"C:\Demo\demo.exe";

    fn blocks() -> (FakeFirewall, Blocks) {
        let fake = FakeFirewall::default();
        (fake.clone(), Blocks::new(Box::new(fake)))
    }

    #[test]
    fn adds_exactly_the_rule_that_was_shown() {
        let (fake, blocks) = blocks();
        let preview = blocks.preview(DEMO).unwrap();
        assert!(
            fake.0.lock().unwrap().rules.is_empty(),
            "looking changes nothing"
        );
        blocks.block(&preview.id, 0).unwrap();
        assert_eq!(fake.0.lock().unwrap().rules, [preview.rule]);
        assert_eq!(
            blocks.preview(DEMO).unwrap_err(),
            "this program is already blocked"
        );

        blocks.unblock(&preview.id, 0).unwrap();
        assert!(fake.0.lock().unwrap().rules.is_empty());
        blocks.unblock(&preview.id, 0).unwrap();
    }

    #[test]
    fn only_the_newest_preview_counts() {
        let (fake, blocks) = blocks();
        let old = blocks.preview(DEMO).unwrap();
        blocks.preview(r"C:\Demo\other.exe").unwrap();
        assert!(blocks.block(&old.id, 0).is_err());
        assert!(blocks.block("", 0).is_err());
        assert!(fake.0.lock().unwrap().rules.is_empty());
    }

    #[test]
    fn saying_no_changes_nothing_and_you_can_try_again() {
        let (fake, blocks) = blocks();
        let preview = blocks.preview(DEMO).unwrap();
        fake.0.lock().unwrap().declines = true;
        let answer = blocks.block(&preview.id, 0).unwrap_err();
        assert_eq!(answer, "you said no, so nothing changed");
        assert!(fake.0.lock().unwrap().rules.is_empty());
        fake.0.lock().unwrap().declines = false;
        blocks.block(&preview.id, 0).unwrap();
    }

    #[test]
    fn refuses_what_windows_needs() {
        let (_, blocks) = blocks();
        let answer = blocks.preview(r"C:\Windows\System32\svchost.exe");
        assert!(answer.unwrap_err().contains("Windows needs this program"));
    }

    #[test]
    fn a_rule_that_someone_changed_is_a_problem() {
        let (fake, blocks) = blocks();
        let preview = blocks.preview(DEMO).unwrap();
        blocks.block(&preview.id, 0).unwrap();
        fake.0.lock().unwrap().rules[0].enabled = false;
        let seen = blocks.seen(Duration::ZERO).unwrap();
        let list = blocks.list(&seen, &[]);
        assert!(list.apps[0].is_problem);
        assert!(list.apps[0].status.contains("changed this rule"));
    }
}
