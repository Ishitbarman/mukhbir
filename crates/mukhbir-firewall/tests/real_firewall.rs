//! Changes the real firewall, so it runs only when asked: on GitHub's throwaway computers, or in
//! a virtual machine. It needs admin rights:
//!
//! `MUKHBIR_CHANGE_FIREWALL=1 cargo test -p mukhbir-firewall --test real_firewall -- --ignored`
#![cfg(windows)]

use std::path::Path;
use std::process::Command;

use mukhbir_firewall::{
    FirewallError, Rule, add, all_rules, blocks, new_id, program, remove, remove_all,
};

/// Removes our rules even when a check fails.
struct CleanUp;

impl Drop for CleanUp {
    fn drop(&mut self) {
        let _ = remove_all();
    }
}

fn rules_of_others() -> Vec<String> {
    let mut rules: Vec<_> = all_rules()
        .unwrap()
        .iter()
        .filter(|rule| !rule.is_ours())
        .map(|rule| format!("{rule:?}"))
        .collect();
    rules.sort();
    rules
}

/// Windows can take a moment to apply a rule.
fn soon(is_true: impl Fn() -> bool) -> bool {
    (0..10).any(|_| {
        is_true() || {
            std::thread::sleep(std::time::Duration::from_millis(500));
            false
        }
    })
}

fn can_connect(curl: &Path) -> bool {
    Command::new(curl)
        .args([
            "--silent",
            "--head",
            "--max-time",
            "10",
            "https://github.com",
        ])
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
#[ignore = "changes the real firewall"]
fn blocks_one_program_and_undoes_it() {
    assert_eq!(
        std::env::var("MUKHBIR_CHANGE_FIREWALL").as_deref(),
        Ok("1"),
        "set this only on a computer that may be changed"
    );
    assert_eq!(
        blocks().unwrap(),
        [],
        "a computer without our rules is needed"
    );
    let others = rules_of_others();
    let _clean_up = CleanUp;

    let folder = tempfile::tempdir().unwrap();
    let real = Path::new(r"C:\Windows\System32\curl.exe");
    let copy = folder.path().join("copy & of 'curl'.exe");
    std::fs::copy(real, &copy).unwrap();
    assert!(can_connect(&copy), "the test needs the internet");

    let path = program(copy.to_str().unwrap()).unwrap();
    let id = new_id().unwrap();
    let rule = Rule::block(&id, &path);
    add(&rule).unwrap();
    assert_eq!(
        blocks().unwrap(),
        [rule],
        "Windows has exactly the rule we showed"
    );
    let again = Rule::block(&new_id().unwrap(), &path);
    assert_eq!(add(&again), Err(FirewallError::AlreadyBlocked));
    assert!(soon(|| !can_connect(&copy)), "the copy is blocked");
    assert!(can_connect(real), "the real one still works");

    remove(&id).unwrap();
    assert_eq!(blocks().unwrap(), []);
    assert!(soon(|| can_connect(&copy)), "it works again");
    assert_eq!(remove(&id), Err(FirewallError::NotOurs));

    for name in ["one.exe", "two.exe"] {
        let path = folder.path().join(name);
        std::fs::write(&path, "").unwrap();
        let path = program(path.to_str().unwrap()).unwrap();
        add(&Rule::block(&new_id().unwrap(), &path)).unwrap();
    }
    assert_eq!(blocks().unwrap().len(), 2);
    remove_all().unwrap();
    assert_eq!(blocks().unwrap(), []);
    assert_eq!(rules_of_others(), others, "no other rule has changed");
}
