//! Reads the connections once a second on its own thread, and saves them to the history.
//!
//! It doesn't wait for the window to ask. Windows slows down a minimised window, and that
//! would leave gaps in the history.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mukhbir_core::{
    Alerts, ConnectionRow, History, HistoryError, HistoryPage, ListenerRow, Locations, Notice,
    Settings, SignatureRequest, connection_rows, listener_rows, observe,
};
use mukhbir_platform::{Capture, Signatures};
use serde::Serialize;

const EVERY: Duration = Duration::from_secs(1);
/// After this long without news, old connections must not be shown as current.
const TOO_OLD: Duration = Duration::from_secs(10);

/// What the window shows for "right now".
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveView {
    pub connections: Vec<ConnectionRow>,
    pub listeners: Vec<ListenerRow>,
    pub has_locations: bool,
    /// Why the history isn't being saved, or `None` when it is.
    pub history_problem: Option<String>,
    pub alert_count: i64,
    /// Goes up when someone clicks a notification. The window then opens the alerts.
    pub alerts_wanted: u32,
}

struct Latest {
    view: Result<LiveView, String>,
    at: Instant,
}

/// Shared between the recording thread and the window.
pub struct Monitor {
    latest: Mutex<Option<Latest>>,
    history: Mutex<Result<History, String>>,
    to_check: Sender<SignatureRequest>,
    alerts_wanted: AtomicU32,
}

impl Monitor {
    /// Also returns the list of programs for `check_signatures`.
    pub fn new(history_file: PathBuf) -> (Self, Receiver<SignatureRequest>) {
        let history = History::open(&history_file).map_err(|error| error.to_string());
        let (to_check, requests) = channel();
        let monitor = Self {
            latest: Mutex::new(None),
            history: Mutex::new(history),
            to_check,
            alerts_wanted: AtomicU32::new(0),
        };
        (monitor, requests)
    }

    /// Runs until the app closes.
    pub fn run(
        &self,
        mut capture: Box<dyn Capture>,
        locations: &Locations,
        notify: impl Fn(Notice),
    ) {
        loop {
            let notices = self.check(capture.as_mut(), locations, now_ms());
            notices.into_iter().for_each(&notify);
            std::thread::sleep(EVERY);
        }
    }

    /// Reads who made each program. This can take a while, so it has its own thread, and holds up
    /// nothing else while it reads a file.
    pub fn check_signatures(
        &self,
        requests: Receiver<SignatureRequest>,
        signatures: &dyn Signatures,
    ) {
        for request in requests {
            // A problem with the history is already shown in the window.
            let _ = self.check_signature(&request, signatures);
        }
    }

    fn check_signature(
        &self,
        request: &SignatureRequest,
        signatures: &dyn Signatures,
    ) -> Result<(), String> {
        let stamp = signatures.stamp(&request.path);
        let stamp = stamp.as_deref();
        if self.with_history(|history| history.needs_check(request, stamp))? {
            let signature = signatures.read(&request.path);
            self.with_history(|history| {
                history.save_signature(request, &signature, stamp, now_ms())
            })?;
        }
        Ok(())
    }

    /// Returns the notifications to show.
    fn check(&self, capture: &mut dyn Capture, locations: &Locations, now: i64) -> Vec<Notice> {
        // Held for the whole look. Otherwise "Delete everything" could finish in the middle, and
        // we would then save a connection from before it.
        let mut history = lock(&self.history);
        // Taken first, so that a slow look counts as old news.
        let at = Instant::now();
        let mut notices = Vec::new();
        let view = match capture.snapshot() {
            Ok(snapshot) => {
                let observed = observe(&snapshot, locations);
                let saved = match &mut *history {
                    Ok(history) => self
                        .save(history, &observed, now)
                        .map_err(|error| error.to_string()),
                    Err(problem) => Err(problem.clone()),
                };
                let (alert_count, history_problem) = match saved {
                    Ok((count, new)) => {
                        notices = new;
                        (count, None)
                    }
                    Err(problem) => (0, Some(problem)),
                };
                Ok(LiveView {
                    connections: connection_rows(&observed),
                    listeners: listener_rows(&snapshot),
                    has_locations: locations.is_complete(),
                    history_problem,
                    alert_count,
                    alerts_wanted: 0,
                })
            }
            // Nothing is saved here. A failed look doesn't mean that connections have ended.
            Err(error) => Err(error.to_string()),
        };
        *lock(&self.latest) = Some(Latest { view, at });
        notices
    }

    /// Returns how many alerts are open, and the notifications to show.
    fn save(
        &self,
        history: &mut History,
        observed: &[mukhbir_core::Observed],
        now: i64,
    ) -> Result<(i64, Vec<Notice>), HistoryError> {
        history.record(observed, now)?;
        for request in history.signatures_to_check(observed)? {
            // Fails only while the app is closing.
            let _ = self.to_check.send(request);
        }
        Ok((history.alert_count()?, history.take_notices(now)?))
    }

    /// Someone clicked a notification.
    pub fn want_alerts(&self) {
        self.alerts_wanted.fetch_add(1, Ordering::Relaxed);
    }

    /// `None` until the first look has finished.
    pub fn live(&self) -> Result<Option<LiveView>, String> {
        match &*lock(&self.latest) {
            None => Ok(None),
            Some(latest) if latest.at.elapsed() > TOO_OLD => {
                Err("Mukhbir has stopped getting updates".into())
            }
            Some(latest) => latest.view.clone().map(|view| {
                Some(LiveView {
                    alerts_wanted: self.alerts_wanted.load(Ordering::Relaxed),
                    ..view
                })
            }),
        }
    }

    fn with_history<T>(
        &self,
        action: impl FnOnce(&mut History) -> Result<T, HistoryError>,
    ) -> Result<T, String> {
        let mut history = lock(&self.history);
        let history = history.as_mut().map_err(|problem| problem.clone())?;
        action(history).map_err(|error| error.to_string())
    }

    pub fn search(&self, text: &str, hide_home_network: bool) -> Result<HistoryPage, String> {
        self.with_history(|history| history.search(text, hide_home_network))
    }

    pub fn settings(&self) -> Result<Settings, String> {
        self.with_history(|history| history.settings())
    }

    pub fn save_settings(&self, settings: Settings) -> Result<(), String> {
        self.with_history(|history| history.save_settings(settings))
    }

    pub fn delete_everything(&self) -> Result<(), String> {
        self.with_history(History::delete_everything)
    }

    pub fn alerts(&self) -> Result<Alerts, String> {
        self.with_history(|history| history.alerts())
    }

    /// `None` dismisses all of them.
    pub fn dismiss_alerts(&self, id: Option<i64>) -> Result<(), String> {
        self.with_history(|history| history.dismiss(id, now_ms()))
    }

    pub fn mute_app(&self, app_id: i64, muted: bool) -> Result<(), String> {
        self.with_history(|history| history.set_muted(app_id, muted))
    }

    /// False when it was said before, or when we can't remember.
    pub fn first_time(&self, name: &str) -> bool {
        self.with_history(|history| history.first_time(name))
            .unwrap_or(false)
    }
}

/// If a thread crashed while holding the lock, the data is still usable: the database undoes
/// unfinished changes by itself.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_ms() -> i64 {
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    since_1970.as_millis() as i64
}

#[cfg(test)]
mod tests {
    use mukhbir_core::{ProcessInfo, Signature, Snapshot, TcpConnection, TcpState};
    use mukhbir_platform::fake::{FakeCapture, FakeSignatures};

    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn capture() -> FakeCapture {
        let demo = ProcessInfo {
            name: "demo.exe".into(),
            ..Default::default()
        };
        FakeCapture {
            snapshot: Snapshot {
                connections: vec![TcpConnection {
                    pid: 42,
                    local: "192.0.2.10:50000".parse().unwrap(),
                    remote: "203.0.113.5:443".parse().unwrap(),
                    state: TcpState::Established,
                }],
                processes: [(42, demo)].into(),
                ..Default::default()
            },
            broken: false,
        }
    }

    fn monitor() -> (tempfile::TempDir, Monitor) {
        let folder = tempfile::tempdir().unwrap();
        let (monitor, _) = Monitor::new(folder.path().join("history.db"));
        (folder, monitor)
    }

    fn check(monitor: &Monitor, capture: &mut FakeCapture, now: i64) {
        monitor.check(capture, &Locations::default(), now);
    }

    #[test]
    fn shows_and_saves_what_is_open() {
        let (_folder, monitor) = monitor();
        assert!(monitor.live().unwrap().is_none());
        check(&monitor, &mut capture(), NOW);

        let view = monitor.live().unwrap().unwrap();
        assert_eq!(view.connections[0].title, "demo.exe");
        assert_eq!(view.history_problem, None);
        assert!(!view.has_locations);
        assert_eq!(monitor.search("demo", false).unwrap().rows.len(), 1);
    }

    #[test]
    fn a_failed_look_is_reported_and_ends_nothing() {
        let (_folder, monitor) = monitor();
        let mut capture = capture();
        check(&monitor, &mut capture, NOW);
        capture.broken = true;
        check(&monitor, &mut capture, NOW + 1000);
        assert!(monitor.live().is_err());
        assert_eq!(monitor.search("", false).unwrap().rows[0].ended, None);

        capture.broken = false;
        check(&monitor, &mut capture, NOW + 2000);
        let rows = monitor.search("", false).unwrap().rows;
        assert_eq!((rows.len(), rows[0].started), (1, Some(NOW)));
    }

    #[test]
    fn the_live_list_works_without_a_history() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("history.db");
        std::fs::write(&file, "this is not a database, but someone may want it").unwrap();
        let (monitor, _) = Monitor::new(file);
        check(&monitor, &mut capture(), NOW);

        let view = monitor.live().unwrap().unwrap();
        assert_eq!(view.connections.len(), 1);
        assert!(view.history_problem.is_some());
        assert!(monitor.search("", false).is_err());
        assert!(monitor.delete_everything().is_err());
        assert!(monitor.settings().is_err());
    }

    #[test]
    fn old_news_is_not_shown_as_current() {
        let (_folder, monitor) = monitor();
        check(&monitor, &mut capture(), NOW);
        let long_ago = Instant::now().checked_sub(TOO_OLD * 2).unwrap();
        lock(&monitor.latest).as_mut().unwrap().at = long_ago;
        assert!(monitor.live().is_err());
    }

    #[test]
    fn deleting_everything_starts_again_with_what_is_open() {
        let (_folder, monitor) = monitor();
        let mut capture = capture();
        check(&monitor, &mut capture, NOW);
        monitor.delete_everything().unwrap();
        assert_eq!(monitor.search("", false).unwrap().rows, []);
        check(&monitor, &mut capture, NOW + 1000);
        assert_eq!(
            monitor.search("", false).unwrap().rows[0].started,
            Some(NOW + 1000)
        );
    }

    #[test]
    fn a_replaced_program_gives_an_alert_and_a_notification() {
        let folder = tempfile::tempdir().unwrap();
        let (monitor, requests) = Monitor::new(folder.path().join("history.db"));
        let path = r"C:\Demo\demo.exe";
        let running = |started| {
            let mut capture = capture();
            let process = capture.snapshot.processes.get_mut(&42).unwrap();
            process.path = Some(path.into());
            process.started = Some(started);
            capture
        };
        let read = |signature: Signature| {
            let files = FakeSignatures([(path.to_string(), signature)].into());
            while let Ok(request) = requests.try_recv() {
                monitor.check_signature(&request, &files).unwrap();
            }
        };
        let now = now_ms();
        check(&monitor, &mut running(1), now);
        read(Signature::Signed {
            publisher: "Demo Ltd".into(),
        });
        check(&monitor, &mut running(2), now);
        read(Signature::Unsigned);

        let notices = monitor.check(&mut running(2), &Locations::default(), now + 6000);
        assert_eq!(notices[0].title, "demo.exe is no longer signed");
        assert_eq!(monitor.live().unwrap().unwrap().alert_count, 1);
        monitor.dismiss_alerts(None).unwrap();
        assert_eq!(monitor.alerts().unwrap().alerts, []);
    }
}
