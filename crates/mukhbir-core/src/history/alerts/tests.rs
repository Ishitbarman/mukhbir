use tempfile::TempDir;

use super::*;
use crate::{Location, ProcessInfo, Script, TcpConnection, TcpState};

const NOW: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60 * 1000;

struct Fixture {
    // Closed before its folder is deleted, because Windows keeps open files.
    history: History,
    folder: TempDir,
    now: i64,
}

fn app(pid: u32, path: &str) -> Observed {
    Observed {
        connection: TcpConnection {
            pid,
            local: "192.0.2.10:50000".parse().unwrap(),
            remote: "203.0.113.5:443".parse().unwrap(),
            state: TcpState::Established,
        },
        process: Some(ProcessInfo {
            name: path.rsplit('\\').next().unwrap().into(),
            path: Some(path.into()),
            started: Some(i64::from(pid)),
            services: vec![],
            script: Script::NotAHost,
        }),
        location: Location::default(),
        domain: None,
        is_incoming: false,
    }
}

fn node(pid: u32, script: Script) -> Observed {
    let mut item = app(pid, r"C:\node\node.exe");
    item.process.as_mut().unwrap().script = script;
    item
}

fn script(pid: u32, name: &str) -> Observed {
    let path = format!(r"C:\work\{name}");
    node(
        pid,
        Script::Identified {
            path,
            package: None,
        },
    )
}

fn signed(publisher: &str) -> Signature {
    Signature::Signed {
        publisher: publisher.into(),
    }
}

impl Fixture {
    /// Alerts have already begun, and `known` was online at the time.
    fn new(known: &[Observed]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let history = History::open(&folder.path().join("history.db")).unwrap();
        let mut fixture = Self {
            folder,
            history,
            now: NOW,
        };
        fixture.look(known);
        fixture.look(&[]);
        fixture
    }

    /// One second later.
    fn look(&mut self, observed: &[Observed]) {
        self.now += 1000;
        self.history.record(observed, self.now).unwrap();
    }

    fn titles(&self) -> Vec<String> {
        let alerts = self.history.alerts().unwrap().alerts;
        alerts.into_iter().map(|alert| alert.title).collect()
    }

    /// What Windows shows during this time, looking every second.
    fn notices(&mut self, ms: i64) -> Vec<String> {
        let mut titles = Vec::new();
        for _ in 0..ms / 1000 {
            self.now += 1000;
            let notices = self.history.take_notices(self.now).unwrap();
            titles.extend(notices.into_iter().map(|notice| notice.title));
        }
        titles
    }

    fn restart(self) -> Self {
        let Self {
            folder,
            history,
            now,
        } = self;
        drop(history);
        let history = History::open(&folder.path().join("history.db")).unwrap();
        Self {
            folder,
            history,
            now,
        }
    }

    fn sign(&mut self, item: &Observed, signature: Signature) {
        let request = self.history.request(
            app_key(item.process.as_ref().unwrap()),
            item.process.clone().unwrap().path.unwrap(),
        );
        self.history
            .save_signature(&request, &signature, self.now)
            .unwrap();
    }
}

#[test]
fn what_is_online_at_the_first_look_is_known() {
    let mut fixture = Fixture::new(&[app(1, r"C:\Demo\old.exe"), script(2, "old.js")]);
    fixture.look(&[app(3, r"C:\Demo\old.exe"), script(4, "old.js")]);
    assert_eq!(fixture.titles(), [""; 0]);
    let known = fixture.history.alerts().unwrap().known;
    assert_eq!(known.len(), 2);
    assert!(known.iter().all(|app| app.baseline));
    assert_eq!(known[0].scripts, [r"old.js (C:\work\old.js)"]);
}

#[test]
fn a_name_that_arrives_late_still_belongs_to_the_first_look() {
    let folder = tempfile::tempdir().unwrap();
    let mut history = History::open(&folder.path().join("history.db")).unwrap();
    let complete = app(1, r"C:\Demo\old.exe");
    let mut nameless = complete.clone();
    nameless.process = None;
    history.record(&[nameless], NOW).unwrap();
    history.record(&[complete], NOW + 1000).unwrap();
    assert_eq!(history.alert_count().unwrap(), 0);
}

#[test]
fn a_new_app_gives_one_alert_even_after_a_restart() {
    let mut fixture = Fixture::new(&[]);
    fixture.look(&[app(1, r"C:\Demo\new.exe")]);
    assert_eq!(fixture.titles(), ["new.exe went online for the first time"]);
    assert_eq!(fixture.notices(3000), [""; 0], "it waits for more");
    assert_eq!(
        fixture.notices(5000),
        ["new.exe went online for the first time"]
    );

    let mut fixture = fixture.restart();
    fixture.look(&[]);
    fixture.look(&[app(2, r"C:\Demo\new.exe")]);
    assert_eq!(fixture.titles().len(), 1);
    assert_eq!(fixture.notices(10 * MINUTE), [""; 0]);
}

#[test]
fn a_notification_that_was_not_shown_yet_survives_a_restart() {
    let mut fixture = Fixture::new(&[]);
    fixture.look(&[app(1, r"C:\Demo\new.exe")]);
    let mut fixture = fixture.restart();
    assert_eq!(fixture.notices(6000).len(), 1);
}

#[test]
fn five_new_apps_give_one_notification() {
    let mut fixture = Fixture::new(&[]);
    let apps: Vec<_> = (1..=5)
        .map(|n| app(n, &format!(r"C:\Demo\{n}.exe")))
        .collect();
    fixture.look(&apps[..2]);
    fixture.look(&apps);
    assert_eq!(fixture.titles().len(), 5);
    assert_eq!(fixture.notices(MINUTE), ["5 new apps went online"]);
}

#[test]
fn an_update_in_a_new_version_folder_is_not_new() {
    let mut fixture = Fixture::new(&[app(1, r"C:\Demo\app-1.0.9\demo.exe")]);
    fixture.look(&[app(2, r"C:\Demo\app-1.0.10\demo.exe")]);
    assert_eq!(fixture.titles(), [""; 0]);
}

#[test]
fn a_bare_name_is_never_known_and_never_an_alert() {
    let mut hidden = app(1, r"C:\Demo\hidden.exe");
    let process = hidden.process.as_mut().unwrap();
    (process.path, process.started) = (None, None);
    let mut fixture = Fixture::new(&[]);
    fixture.look(&[hidden]);
    assert_eq!(fixture.titles(), [""; 0]);
    // The same name at a place we can read is new.
    fixture.look(&[app(2, r"C:\Demo\hidden.exe")]);
    assert_eq!(fixture.titles().len(), 1);
}

#[test]
fn each_new_script_gives_an_alert_although_its_program_is_known() {
    let mut fixture = Fixture::new(&[script(1, "old.js")]);
    fixture.look(&[script(2, "a.js")]);
    assert_eq!(fixture.titles(), ["node.exe ran a new script: a.js"]);
    assert_eq!(fixture.notices(6000), ["node.exe ran a new script: a.js"]);
    fixture.look(&[]);
    fixture.look(&[script(3, "a.js")]);
    assert_eq!(fixture.titles().len(), 1);

    // The next one shows in Mukhbir at once. Its notification waits, to stay quiet.
    fixture.look(&[script(4, "b.js")]);
    assert_eq!(fixture.titles()[0], "node.exe ran a new script: b.js");
    assert_eq!(fixture.notices(2 * MINUTE), [""; 0]);
    assert_eq!(fixture.notices(MINUTE), ["node.exe ran a new script: b.js"]);
}

#[test]
fn many_scripts_of_one_program_give_one_notification() {
    let mut fixture = Fixture::new(&[script(1, "old.js")]);
    let scripts: Vec<_> = (2..8).map(|n| script(n, &format!("{n}.js"))).collect();
    fixture.look(&scripts);
    assert_eq!(fixture.notices(6000), ["node.exe ran 6 new scripts"]);
}

#[test]
fn a_new_program_with_a_new_script_gives_one_notification() {
    let mut fixture = Fixture::new(&[]);
    fixture.look(&[script(1, "a.js")]);
    assert_eq!(fixture.titles().len(), 2);
    assert_eq!(
        fixture.notices(10 * MINUTE),
        ["node.exe went online for the first time"]
    );
}

#[test]
fn unidentified_scripts_give_one_alert_an_hour() {
    let typed = |pid| node(pid, Script::NotIdentified);
    let mut fixture = Fixture::new(&[script(1, "old.js")]);
    fixture.look(&[typed(2)]);
    let title = "node.exe ran a script that can't be identified";
    assert_eq!(fixture.titles(), [title]);
    assert_eq!(fixture.notices(6000), [title]);

    // More connections of the same process are nothing new, also after a restart.
    let mut second = typed(2);
    second.connection.remote = "203.0.113.6:443".parse().unwrap();
    let mut fixture = fixture.restart();
    fixture.look(&[typed(2), second]);
    assert_eq!(
        fixture.history.alerts().unwrap().alerts[0].text,
        "It was typed or piped in, so there is no file to name."
    );

    fixture.look(&[typed(3)]);
    let alerts = fixture.history.alerts().unwrap().alerts;
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].text, "This happened 2 times within an hour.");
    assert_eq!(fixture.notices(59 * MINUTE), [""; 0]);

    fixture.now += 2 * MINUTE;
    fixture.look(&[typed(4)]);
    assert_eq!(fixture.titles().len(), 2);
}

#[test]
fn a_command_line_that_needs_admin_rights_is_not_an_unidentified_script() {
    let mut fixture = Fixture::new(&[script(1, "old.js")]);
    fixture.look(&[node(2, Script::NeedsAdmin)]);
    assert_eq!(fixture.titles(), [""; 0]);
}

#[test]
fn an_ordinary_update_is_quiet_but_a_new_publisher_is_not() {
    let old = app(1, r"C:\Demo\1.0.0\demo.exe");
    let new = app(2, r"C:\Demo\2.0.0\demo.exe");
    let mut fixture = Fixture::new(std::slice::from_ref(&old));
    fixture.sign(&old, signed("Demo Ltd"));
    fixture.sign(&new, signed("Demo Ltd"));
    assert_eq!(fixture.titles(), [""; 0]);

    fixture.sign(&new, signed("Other Ltd"));
    let alerts = fixture.history.alerts().unwrap().alerts;
    assert_eq!(alerts[0].title, "demo.exe has a different publisher");
    assert_eq!(alerts[0].text, "It was Demo Ltd. Now it is Other Ltd.");
    // Only once.
    fixture.sign(&new, signed("Other Ltd"));
    assert_eq!(fixture.titles().len(), 1);
}

#[test]
fn a_failed_check_never_hides_a_lost_signature() {
    let demo = app(1, r"C:\Demo\demo.exe");
    let mut fixture = Fixture::new(std::slice::from_ref(&demo));
    fixture.sign(&demo, Signature::NotChecked);
    fixture.sign(&demo, signed("Demo Ltd"));
    fixture.sign(&demo, Signature::NotChecked);
    assert_eq!(fixture.titles(), [""; 0]);
    let known = fixture.history.alerts().unwrap().known;
    assert_eq!(known[0].publisher.as_deref(), Some("Demo Ltd"));
    assert!(known[0].check_failed);

    fixture.sign(&demo, Signature::Unsigned);
    assert_eq!(fixture.titles(), ["demo.exe is no longer signed"]);
}

#[test]
fn asks_for_each_signature_once_per_process_and_for_all_known_apps_at_the_start() {
    let demo = app(1, r"C:\Demo\demo.exe");
    let mut fixture = Fixture::new(std::slice::from_ref(&demo));
    let paths = |requests: Vec<SignatureRequest>| -> Vec<String> {
        requests.into_iter().map(|request| request.path).collect()
    };
    let mut ask =
        |observed: &[Observed]| paths(fixture.history.signatures_to_check(observed).unwrap());
    assert_eq!(ask(&[]), [r"C:\Demo\demo.exe"]);
    assert_eq!(ask(&[]), [""; 0]);
    assert_eq!(ask(std::slice::from_ref(&demo)).len(), 1);
    assert_eq!(ask(&[demo]).len(), 0);
    // It was closed and started again, so the file may be another one.
    assert_eq!(ask(&[app(2, r"C:\Demo\demo.exe")]).len(), 1);
}

#[test]
fn copies_that_start_together_are_checked_once() {
    let mut fixture = Fixture::new(&[]);
    let copies = [1, 2, 3].map(|pid| app(pid, r"C:\Demo\demo.exe"));
    assert_eq!(
        fixture.history.signatures_to_check(&copies).unwrap().len(),
        1
    );
    assert_eq!(
        fixture.history.signatures_to_check(&copies).unwrap().len(),
        0
    );
}

#[test]
fn a_program_that_hides_its_start_time_is_checked_too() {
    let mut hidden = app(1, r"C:\Demo\hidden.exe");
    hidden.process.as_mut().unwrap().started = None;
    let mut fixture = Fixture::new(&[]);
    let hidden = std::slice::from_ref(&hidden);
    fixture.look(hidden);
    assert_eq!(fixture.titles().len(), 1);
    assert_eq!(
        fixture.history.signatures_to_check(hidden).unwrap().len(),
        1
    );
}

#[test]
fn deleting_everything_starts_a_new_baseline() {
    let demo = app(1, r"C:\Demo\demo.exe");
    let mut fixture = Fixture::new(&[]);
    fixture.look(std::slice::from_ref(&demo));
    let late = fixture
        .history
        .signatures_to_check(std::slice::from_ref(&demo))
        .unwrap()
        .remove(0);
    fixture.history.set_muted(1, true).unwrap();
    fixture.history.delete_everything().unwrap();
    assert_eq!(fixture.titles(), [""; 0]);

    // An answer that was already on its way must not come back.
    fixture
        .history
        .save_signature(&late, &signed("Demo Ltd"), NOW)
        .unwrap();
    assert_eq!(fixture.history.alerts().unwrap().known, []);

    fixture.look(std::slice::from_ref(&demo));
    assert_eq!(fixture.titles(), [""; 0], "it was open, so it's known");
    assert!(!fixture.history.alerts().unwrap().known[0].muted);
    fixture.look(&[demo, app(2, r"C:\Demo\new.exe")]);
    assert_eq!(fixture.titles().len(), 1);
}

#[test]
fn muting_silences_scripts_but_never_a_changed_publisher() {
    let old = script(1, "old.js");
    let mut fixture = Fixture::new(std::slice::from_ref(&old));
    fixture.sign(&old, signed("Demo Ltd"));
    let id = fixture.history.alerts().unwrap().known[0].id;
    fixture.history.set_muted(id, true).unwrap();
    fixture.look(&[script(2, "a.js"), node(3, Script::NotIdentified)]);
    assert_eq!(fixture.titles().len(), 2, "Mukhbir still lists them");
    assert_eq!(fixture.notices(10 * MINUTE), [""; 0]);

    fixture.sign(&old, Signature::Unsigned);
    assert_eq!(fixture.notices(6000), ["node.exe is no longer signed"]);

    fixture.history.set_muted(id, false).unwrap();
    fixture.look(&[script(4, "b.js")]);
    assert_eq!(fixture.notices(6000).len(), 1);
}

#[test]
fn a_dismissed_alert_is_gone_and_old_ones_are_deleted() {
    let mut fixture = Fixture::new(&[]);
    fixture.look(&[app(1, r"C:\Demo\1.exe"), app(2, r"C:\Demo\2.exe")]);
    let id = fixture.history.alerts().unwrap().alerts[0].id;
    fixture.history.dismiss(Some(id), fixture.now).unwrap();
    assert_eq!(fixture.history.alert_count().unwrap(), 1);
    // Someone who has already dealt with it doesn't need a notification.
    assert_eq!(fixture.notices(6000).len(), 1);

    let count = |history: &History| -> i64 {
        history
            .database
            .query_row("SELECT count(*) FROM alerts", [], |row| row.get(0))
            .unwrap()
    };
    fixture.now += 91 * DAY_MS;
    fixture.look(&[]);
    assert_eq!(count(&fixture.history), 1, "the open one stays");
    fixture.history.dismiss(None, fixture.now).unwrap();
    assert_eq!(fixture.titles(), [""; 0]);
}

#[test]
fn hidden_characters_are_visible_in_alerts() {
    let mut fixture = Fixture::new(&[]);
    fixture.look(&[app(1, "C:\\Demo\\\u{202E}fdp.exe")]);
    let shown = "[U+202E]fdp.exe went online for the first time";
    assert_eq!(fixture.titles(), [shown]);
    assert_eq!(fixture.notices(6000), [shown]);
}

#[test]
fn a_failed_save_loses_no_alert() {
    let mut fixture = Fixture::new(&[]);
    let new = [app(1, r"C:\Demo\new.exe")];
    let database = &fixture.history.database;
    database
        .execute_batch(
            "CREATE TRIGGER broken BEFORE INSERT ON alerts BEGIN SELECT raise(ABORT, 'full'); END",
        )
        .unwrap();
    assert!(fixture.history.record(&new, fixture.now).is_err());
    let database = &fixture.history.database;
    database.execute_batch("DROP TRIGGER broken").unwrap();
    fixture.look(&new);
    assert_eq!(fixture.titles().len(), 1);
}

#[test]
fn some_things_are_said_only_once() {
    let fixture = Fixture::new(&[]);
    assert!(fixture.history.first_time("hint").unwrap());
    let fixture = fixture.restart();
    assert!(!fixture.history.first_time("hint").unwrap());
}

/// A virus scanner can hold a new file for a moment. That must not stop us from ever knowing its
/// publisher, or a later swap would go unnoticed.
#[test]
fn a_file_that_was_busy_is_checked_again() {
    let demo = app(1, r"C:\Demo\demo.exe");
    let mut fixture = Fixture::new(std::slice::from_ref(&demo));
    let demo = std::slice::from_ref(&demo);
    let request = fixture.history.signatures_to_check(demo).unwrap().remove(0);
    fixture
        .history
        .save_signature(&request, &Signature::NotChecked, NOW)
        .unwrap();
    let again = [app(2, r"C:\Demo\demo.exe")];
    assert_eq!(
        fixture.history.signatures_to_check(&again).unwrap().len(),
        1
    );

    let mut fixture = fixture.restart();
    let requests = fixture.history.signatures_to_check(&[]).unwrap();
    assert_eq!(requests.len(), 1, "it is also asked for at the next start");
}

#[test]
fn a_late_name_belongs_to_the_first_look_even_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("history.db");
    let complete = app(1, r"C:\Demo\old.exe");
    let mut nameless = complete.clone();
    nameless.process = None;
    let mut later = app(2, r"C:\Demo\later.exe");
    let process = later.process.take();
    let mut history = History::open(&file).unwrap();
    history
        .record(std::slice::from_ref(&nameless), NOW)
        .unwrap();
    history
        .record(&[nameless, later.clone()], NOW + 1000)
        .unwrap();
    drop(history);

    let mut history = History::open(&file).unwrap();
    later.process = process;
    history.record(&[complete, later], NOW + 2000).unwrap();
    let alerts = history.alerts().unwrap().alerts;
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].title, "later.exe went online for the first time");
}

#[test]
fn muting_also_stops_a_notification_that_is_waiting() {
    let mut fixture = Fixture::new(&[script(1, "old.js")]);
    let id = fixture.history.alerts().unwrap().known[0].id;
    fixture.look(&[script(2, "a.js")]);
    fixture.history.set_muted(id, true).unwrap();
    assert_eq!(fixture.notices(10 * MINUTE), [""; 0]);
}

#[test]
fn a_silent_alert_does_not_hold_up_the_next_notification() {
    let mut fixture = Fixture::new(&[script(1, "old.js")]);
    let id = fixture.history.alerts().unwrap().known[0].id;
    fixture.history.set_muted(id, true).unwrap();
    fixture.look(&[script(2, "a.js")]);
    fixture.history.set_muted(id, false).unwrap();
    fixture.look(&[script(3, "b.js")]);
    assert_eq!(fixture.notices(6000), ["node.exe ran a new script: b.js"]);
}

/// Reading a large program each time it reconnects would keep the computer busy.
#[test]
fn a_program_that_reconnects_is_not_checked_again() {
    let demo = [app(1, r"C:\Demo\demo.exe")];
    let mut fixture = Fixture::new(&[]);
    let mut ask = |observed: &[Observed]| {
        let requests = fixture.history.signatures_to_check(observed);
        requests.unwrap().len()
    };
    assert_eq!([ask(&demo), ask(&[]), ask(&demo)], [1, 0, 0]);

    // The same process under another name is a different file.
    assert_eq!(ask(&[app(1, r"C:\Demo\renamed.exe")]), 1);

    // Without a start time, it could be another process with the same ID.
    let mut unknown = app(2, r"C:\Demo\hidden.exe");
    unknown.process.as_mut().unwrap().started = None;
    let unknown = [unknown];
    assert_eq!(
        [ask(&unknown), ask(&unknown), ask(&[]), ask(&unknown)],
        [1, 0, 0, 1]
    );
}
