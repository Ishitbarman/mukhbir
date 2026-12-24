//! The words about blocking: what to know before, and how a block is doing.

use crate::identity::has_version_folder;
use crate::{BlockFacts, ScriptHost, safe_label, safe_path};

/// What to know before blocking this program.
pub fn block_warnings(program: &str) -> Vec<String> {
    let mut warnings = Vec::new();
    let name = file_name(program);
    if ScriptHost::from_name(name).is_some() {
        warnings.push(format!(
            "{} runs scripts and apps of many kinds. This blocks all of them, not only one.",
            safe_label(name)
        ));
    }
    if has_version_folder(program) {
        warnings.push(
            "This app keeps each version in its own folder. After an update, you'll have to \
             block it again."
                .into(),
        );
    }
    warnings
        .push("A connection that is already open may stay open until the app next uses it.".into());
    warnings
}

/// How a block is doing, and whether it needs your attention.
pub fn block_status(
    facts: &BlockFacts,
    is_unchanged: bool,
    firewall_is_on: bool,
) -> (String, bool) {
    if !firewall_is_on {
        let text = "This block isn't working, because Windows Firewall is off.";
        return (text.into(), true);
    }
    if !is_unchanged {
        let text = "Something changed this rule in Windows Firewall, so it may not block the app. \
                    Undo it, then block the app again.";
        return (text.into(), true);
    }
    if facts.is_online || facts.failed.is_some() {
        let text = "This block isn't working. The app went online anyway. Another security program \
                    with its own firewall may be in the way.";
        return (text.into(), true);
    }
    if let Some(path) = &facts.also_runs_from {
        let path = safe_path(path);
        let text = format!("The app also runs from another folder, which isn't blocked: {path}");
        return (text, true);
    }
    if facts.has_old_connection {
        let text = "Blocked. A connection from before the block is still open. Close the app to \
                    end it.";
        return (text.into(), false);
    }
    ("Blocked.".into(), false)
}

/// The notification when a blocked app goes online.
pub fn block_failed_notice(program: &str) -> crate::Notice {
    crate::Notice {
        title: format!(
            "{} is blocked, but went online",
            safe_label(file_name(program))
        ),
        text: "This block isn't working. Open Mukhbir and choose Blocked to see why.".into(),
    }
}

pub fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warns_that_node_runs_many_apps() {
        let warnings = block_warnings(r"C:\Program Files\nodejs\node.exe");
        assert!(warnings[0].starts_with("node.exe runs scripts and apps of many kinds."));
        assert_eq!(warnings.len(), 2);
        assert_eq!(block_warnings(r"C:\Demo\demo.exe").len(), 1);
    }

    #[test]
    fn warns_about_version_folders() {
        let warnings = block_warnings(r"C:\Demo\app-1.0.9\demo.exe");
        assert!(warnings[0].contains("block it again"));
    }

    #[test]
    fn says_when_a_block_does_not_work() {
        let fine = BlockFacts::default();
        assert_eq!(block_status(&fine, true, true), ("Blocked.".into(), false));
        let failed = BlockFacts {
            failed: Some(1),
            ..fine.clone()
        };
        let (text, is_problem) = block_status(&failed, true, true);
        assert!(text.starts_with("This block isn't working.") && is_problem);
        assert!(
            block_status(&fine, true, false)
                .0
                .contains("Firewall is off")
        );
        assert!(
            block_status(&fine, false, true)
                .0
                .contains("changed this rule")
        );
        let moved = BlockFacts {
            also_runs_from: Some(r"C:\Demo\2.0\demo.exe".into()),
            ..fine.clone()
        };
        assert!(block_status(&moved, true, true).1);
        let old = BlockFacts {
            has_old_connection: true,
            ..fine
        };
        assert!(!block_status(&old, true, true).1);
    }
}
