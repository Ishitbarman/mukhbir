//! Reads the connections once a second on its own thread, and saves them to the history.
//!
//! It doesn't wait for the window to ask. Windows slows down a minimised window, and that
//! would leave gaps in the history.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mukhbir_core::{
    ConnectionRow, History, HistoryPage, ListenerRow, Locations, Settings, connection_rows,
    listener_rows, observe,
};
use mukhbir_platform::Capture;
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
}

struct Latest {
    view: Result<LiveView, String>,
    at: Instant,
}

/// Shared between the recording thread and the window.
pub struct Monitor {
    latest: Mutex<Option<Latest>>,
    history: Mutex<Result<History, String>>,
}

impl Monitor {
    pub fn new(history_file: PathBuf) -> Self {
        let history = History::open(&history_file).map_err(|error| error.to_string());
        Self {
            latest: Mutex::new(None),
            history: Mutex::new(history),
        }
    }

    /// Runs until the app closes.
    pub fn run(&self, mut capture: Box<dyn Capture>, locations: &Locations) {
        loop {
            self.check(capture.as_mut(), locations, now_ms());
            std::thread::sleep(EVERY);
        }
    }

    fn check(&self, capture: &mut dyn Capture, locations: &Locations, now: i64) {
        // Held for the whole look. Otherwise "Delete everything" could finish in the middle, and
        // we would then save a connection from before it.
        let mut history = lock(&self.history);
        // Taken first, so that a slow look counts as old news.
        let at = Instant::now();
        let view = match capture.snapshot() {
            Ok(snapshot) => {
                let observed = observe(&snapshot, locations);
                let saved = match &mut *history {
                    Ok(history) => history
                        .record(&observed, now)
                        .map_err(|error| error.to_string()),
                    Err(problem) => Err(problem.clone()),
                };
                Ok(LiveView {
                    connections: connection_rows(&observed),
                    listeners: listener_rows(&snapshot),
                    has_locations: locations.is_complete(),
                    history_problem: saved.err(),
                })
            }
            // Nothing is saved here. A failed look doesn't mean that connections have ended.
            Err(error) => Err(error.to_string()),
        };
        *lock(&self.latest) = Some(Latest { view, at });
    }

    /// `None` until the first look has finished.
    pub fn live(&self) -> Result<Option<LiveView>, String> {
        match &*lock(&self.latest) {
            None => Ok(None),
            Some(latest) if latest.at.elapsed() > TOO_OLD => {
                Err("Mukhbir has stopped getting updates".into())
            }
            Some(latest) => latest.view.clone().map(Some),
        }
    }

    pub fn search(&self, text: &str, hide_home_network: bool) -> Result<HistoryPage, String> {
        let history = lock(&self.history);
        let history = history.as_ref().map_err(Clone::clone)?;
        history
            .search(text, hide_home_network)
            .map_err(|error| error.to_string())
    }

    pub fn settings(&self) -> Result<Settings, String> {
        let history = lock(&self.history);
        let history = history.as_ref().map_err(Clone::clone)?;
        history.settings().map_err(|error| error.to_string())
    }

    pub fn save_settings(&self, settings: Settings) -> Result<(), String> {
        let history = lock(&self.history);
        let history = history.as_ref().map_err(Clone::clone)?;
        history
            .save_settings(settings)
            .map_err(|error| error.to_string())
    }

    pub fn delete_everything(&self) -> Result<(), String> {
        let mut history = lock(&self.history);
        let history = history.as_mut().map_err(|problem| problem.clone())?;
        history
            .delete_everything()
            .map_err(|error| error.to_string())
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
    use mukhbir_core::{ProcessInfo, Snapshot, TcpConnection, TcpState};
    use mukhbir_platform::fake::FakeCapture;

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
        let monitor = Monitor::new(folder.path().join("history.db"));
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
        let monitor = Monitor::new(file);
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
}
