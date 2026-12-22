use tempfile::TempDir;

use super::*;
use crate::{TcpConnection, TcpState};

const NOW: i64 = 1_800_000_000_000;

fn new_history() -> (TempDir, History) {
    let folder = tempfile::tempdir().unwrap();
    let history = open(&folder);
    (folder, history)
}

fn open(folder: &TempDir) -> History {
    History::open(&folder.path().join("history.db")).unwrap()
}

fn node_script(pid: u32, remote: &str) -> Observed {
    Observed {
        connection: TcpConnection {
            pid,
            local: "192.0.2.10:50000".parse().unwrap(),
            remote: remote.parse().unwrap(),
            state: TcpState::Established,
        },
        process: Some(ProcessInfo {
            name: "node.exe".into(),
            path: Some(r"C:\node\node.exe".into()),
            started: Some(1000),
            services: vec![],
            script: Script::Identified {
                path: r"C:\work\demo.js".into(),
                package: Some("demo".into()),
            },
        }),
        location: Location {
            country_code: Some("XE".into()),
            country: Some("Exampleland".into()),
            owner: Some("100% Example_Net".into()),
            asn: Some(65000),
        },
        domain: None,
    }
}

fn all(history: &History) -> Vec<ConnectionRow> {
    history.search("").unwrap().rows
}

/// (kind, first seen) for everything in the permanent list.
fn first_seen(history: &History) -> Vec<(String, i64)> {
    history
        .database
        .prepare("SELECT kind, first_seen FROM first_seen ORDER BY kind, key")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn a_91_day_old_connection_is_deleted_but_never_its_first_seen_records() {
    let (_folder, mut history) = new_history();
    let started = NOW - 91 * DAY_MS;
    let mut old = node_script(1, "203.0.113.5:443");
    old.domain = Some(("example.com".into(), "dns".into()));
    history.record(&[old], started).unwrap();
    history.record(&[], started + 1000).unwrap();
    assert_eq!(all(&history).len(), 1);

    history.record(&[], NOW).unwrap();

    assert_eq!(all(&history), []);
    let kept: Vec<_> = ["app", "domain", "ip", "script"]
        .map(|kind| (kind.to_string(), started))
        .into();
    assert_eq!(first_seen(&history), kept);
}

#[test]
fn an_89_day_old_connection_is_kept() {
    let (_folder, mut history) = new_history();
    let started = NOW - 89 * DAY_MS;
    history
        .record(&[node_script(1, "203.0.113.5:443")], started)
        .unwrap();
    history.record(&[], started + 1000).unwrap();
    history.record(&[], NOW).unwrap();
    assert_eq!(all(&history).len(), 1);
}

#[test]
fn a_connection_that_is_still_open_is_kept_however_old_it_is() {
    let (_folder, mut history) = new_history();
    let open = [node_script(1, "203.0.113.5:443")];
    history.record(&open, NOW - 200 * DAY_MS).unwrap();
    history.record(&open, NOW).unwrap();
    assert_eq!(all(&history).len(), 1);
}

#[test]
fn delete_everything_also_clears_first_seen() {
    let (folder, mut history) = new_history();
    let open = [node_script(1, "203.0.113.5:443")];
    history.record(&open, NOW).unwrap();

    history.delete_everything().unwrap();

    assert_eq!(all(&history), []);
    assert_eq!(first_seen(&history), []);
    for file in std::fs::read_dir(folder.path()).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        for deleted in ["203.0.113.5", "demo.js", "Exampleland"] {
            let found = bytes
                .windows(deleted.len())
                .any(|part| part == deleted.as_bytes());
            assert!(!found, "{deleted} is still in a file");
        }
    }
    // The app is still online, so it comes back as something new.
    history.record(&open, NOW + 1000).unwrap();
    assert_eq!(all(&history)[0].started, Some(NOW + 1000));
}

#[test]
fn two_connections_to_one_address_can_have_different_domains() {
    let (_folder, mut history) = new_history();
    let with_domain = |port: &str, domain: &str| {
        let mut item = node_script(1, "203.0.113.5:443");
        item.connection.local = format!("192.0.2.10:{port}").parse().unwrap();
        item.domain = Some((domain.into(), "dns".into()));
        item
    };
    let open = [
        with_domain("50001", "a.example.com"),
        with_domain("50002", "b.example.com"),
    ];
    history.record(&open, NOW).unwrap();

    let mut found: Vec<_> = all(&history)
        .into_iter()
        .map(|row| (row.remote_ip, row.domain))
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            ("203.0.113.5".to_string(), Some("a.example.com".to_string())),
            ("203.0.113.5".to_string(), Some("b.example.com".to_string())),
        ]
    );
}

#[test]
fn a_domain_needs_a_source() {
    let (_folder, mut history) = new_history();
    history
        .record(&[node_script(1, "203.0.113.5:443")], NOW)
        .unwrap();
    let update = "UPDATE connections SET domain = 'example.com'";
    assert!(history.database.execute(update, []).is_err());
}

#[test]
fn history_survives_a_restart() {
    let (folder, mut history) = new_history();
    history
        .record(&[node_script(1, "203.0.113.5:443")], NOW)
        .unwrap();
    drop(history);

    let rows = all(&open(&folder));
    assert_eq!(rows[0].title, "node: demo");
    assert_eq!(rows[0].country.as_deref(), Some("Exampleland"));
    assert_eq!(rows[0].asn, Some(65000));
}

#[test]
fn a_restart_continues_open_connections_and_closes_the_rest() {
    let (folder, mut history) = new_history();
    let stays = node_script(1, "203.0.113.5:443");
    let goes = node_script(1, "203.0.113.6:443");
    history.record(&[stays.clone(), goes], NOW).unwrap();
    drop(history);

    let mut history = open(&folder);
    history.record(&[stays], NOW + DAY_MS).unwrap();

    let rows = history.search("203.0.113.5").unwrap().rows;
    assert_eq!(
        (rows.len(), rows[0].started, rows[0].ended),
        (1, Some(NOW), None)
    );
    // It ended while Mukhbir was closed, so the last sighting is the best we know.
    let rows = history.search("203.0.113.6").unwrap().rows;
    assert_eq!((rows.len(), rows[0].ended), (1, Some(NOW)));
}

#[test]
fn a_new_state_is_still_the_same_connection() {
    let (_folder, mut history) = new_history();
    let mut item = node_script(1, "203.0.113.5:443");
    history.record(&[item.clone()], NOW).unwrap();
    item.connection.state = TcpState::CloseWait;
    history.record(&[item], NOW + 1000).unwrap();
    assert_eq!(all(&history).len(), 1);
}

#[test]
fn a_reused_process_id_is_a_different_connection() {
    let (_folder, mut history) = new_history();
    let first = node_script(1, "203.0.113.5:443");
    let mut second = first.clone();
    second.process.as_mut().unwrap().started = Some(2000);
    history.record(&[first], NOW).unwrap();
    history.record(&[second], NOW + 1000).unwrap();
    assert_eq!(all(&history).len(), 2);
}

#[test]
fn an_unknown_start_time_does_not_create_duplicates() {
    let (folder, mut history) = new_history();
    let mut item = node_script(1, "203.0.113.5:443");
    item.process = None;
    history.record(&[item.clone()], NOW).unwrap();
    drop(history);
    let mut history = open(&folder);
    history.record(&[item], NOW + 1000).unwrap();
    assert_eq!(all(&history).len(), 1);
    assert_eq!(all(&history)[0].title, "Process has ended");
}

#[test]
fn first_seen_keeps_the_first_time() {
    let (_folder, mut history) = new_history();
    history
        .record(&[node_script(1, "203.0.113.5:443")], NOW)
        .unwrap();
    history
        .record(&[node_script(2, "203.0.113.5:443")], NOW + 1000)
        .unwrap();
    assert!(first_seen(&history).iter().all(|(_, time)| *time == NOW));
}

#[test]
fn a_failed_save_can_be_tried_again() {
    let (_folder, mut history) = new_history();
    let open = [node_script(1, "203.0.113.5:443")];
    history
        .database
        .execute_batch("ALTER TABLE first_seen RENAME TO hidden")
        .unwrap();
    assert!(history.record(&open, NOW).is_err());
    history
        .database
        .execute_batch("ALTER TABLE hidden RENAME TO first_seen")
        .unwrap();
    history.record(&open, NOW + 1000).unwrap();
    assert_eq!(all(&history).len(), 1);
    assert_eq!(first_seen(&history).len(), 3);
}

#[test]
fn search_treats_wildcards_and_sql_as_plain_text() {
    let (_folder, mut history) = new_history();
    history
        .record(&[node_script(1, "203.0.113.5:443")], NOW)
        .unwrap();
    let count = |text: &str| history.search(text).unwrap().rows.len();
    for found in [
        "EXAMPLELAND",
        " demo.js ",
        "100% Example_",
        "203.0.113",
        "443",
    ] {
        assert_eq!(count(found), 1, "{found}");
    }
    for missing in ["exampleland_", "%demo%", "' OR 1=1 --", "\\", "nothing"] {
        let expected = usize::from(missing == "\\"); // Paths do contain backslashes.
        assert_eq!(count(missing), expected, "{missing}");
    }
}

#[test]
fn search_returns_the_newest_and_says_when_there_are_more() {
    let (_folder, mut history) = new_history();
    for index in 0..=PAGE_SIZE as i64 {
        let port = 1000 + index;
        let item = node_script(1, &format!("203.0.113.5:{port}"));
        history.record(&[item], NOW + index).unwrap();
    }
    let page = history.search("").unwrap();
    assert_eq!((page.rows.len(), page.more), (PAGE_SIZE, true));
    assert_eq!(page.rows[0].remote_port, 1000 + PAGE_SIZE as u16);
    assert!(!history.search("1000").unwrap().more);
}

#[test]
fn a_second_copy_of_mukhbir_cannot_use_the_same_file() {
    let (folder, _history) = new_history();
    let second = History::open(&folder.path().join("history.db"));
    assert!(matches!(second, Err(HistoryError::InUse)));
}

#[test]
fn refuses_a_file_it_does_not_understand_and_leaves_it_alone() {
    let (folder, history) = new_history();
    history
        .database
        .pragma_update(None, "user_version", 99)
        .unwrap();
    drop(history);
    let file = folder.path().join("history.db");
    assert!(matches!(
        History::open(&file),
        Err(HistoryError::NewerVersion)
    ));
    assert!(file.exists());

    let damaged = folder.path().join("damaged.db");
    std::fs::write(&damaged, "this is not a database, but someone may want it").unwrap();
    assert!(matches!(
        History::open(&damaged),
        Err(HistoryError::Database(_))
    ));
    assert!(
        std::fs::read_to_string(&damaged)
            .unwrap()
            .starts_with("this is not")
    );
}
