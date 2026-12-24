//! Install Watch, as the window sees it: one recording at a time, and the reports of old ones.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use mukhbir_core::{Linked, Locations, Report, SavedRecording};
use mukhbir_platform::{LiveRecording, Recorder};
use serde::Serialize;

use crate::monitor::{Monitor, lock, now_ms};

enum State {
    Idle,
    /// Windows is asking, or our own test is running.
    Starting,
    Recording {
        live: LiveRecording,
        since: i64,
    },
    Finishing,
    /// It couldn't be saved, for example because the disk is full. `stop` tries again.
    Unsaved(Box<Linked>),
}

/// What the window shows.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: &'static str,
    pub since: Option<i64>,
    /// The recording stopped by itself, so something went wrong.
    pub has_ended: bool,
    /// Why this copy can't record, or `None` when it can.
    pub problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finished {
    pub id: i64,
    pub report: Report,
}

pub struct Recordings {
    recorder: Box<dyn Recorder>,
    monitor: Arc<Monitor>,
    locations: Arc<Locations>,
    state: Mutex<State>,
}

impl Recordings {
    pub fn new(
        recorder: Box<dyn Recorder>,
        monitor: Arc<Monitor>,
        locations: Arc<Locations>,
    ) -> Self {
        Self {
            recorder,
            monitor,
            locations,
            state: Mutex::new(State::Idle),
        }
    }

    pub fn status(&self) -> Status {
        let (state, since, has_ended) = match &*lock(&self.state) {
            State::Idle => ("idle", None, false),
            State::Starting => ("starting", None, false),
            State::Recording { live, since } => ("recording", Some(*since), live.has_ended()),
            State::Finishing => ("finishing", None, false),
            State::Unsaved(_) => ("unsaved", None, false),
        };
        Status {
            state,
            since,
            has_ended,
            problem: self
                .recorder
                .can_record()
                .err()
                .map(|error| error.to_string()),
        }
    }

    /// `also_row` is a connection of an app that should be recorded too. The window never sends
    /// a path.
    pub fn start(&self, also_row: Option<&str>, window: isize) -> Result<(), String> {
        // Without the history, nobody could say what is new.
        self.monitor.recordings()?;
        let also = also_row.map(|row| self.monitor.program(row)).transpose()?;
        {
            let mut state = lock(&self.state);
            // The window says that starting again throws an unsaved recording away.
            if !matches!(*state, State::Idle | State::Unsaved(_)) {
                return Err("Mukhbir is already recording".into());
            }
            *state = State::Starting;
        }
        // Not locked, because Windows can wait for your answer as long as you like.
        let started = self.recorder.start(also.as_deref(), window);
        let mut state = lock(&self.state);
        match started {
            Ok(live) => {
                *state = State::Recording {
                    live,
                    since: now_ms(),
                };
                Ok(())
            }
            Err(error) => {
                *state = State::Idle;
                Err(error.to_string())
            }
        }
    }

    /// Takes a few seconds, because some events come late.
    pub fn stop(&self) -> Result<Finished, String> {
        let before = {
            let mut state = lock(&self.state);
            if !matches!(*state, State::Recording { .. } | State::Unsaved(_)) {
                return Err("Mukhbir isn't recording".into());
            }
            std::mem::replace(&mut *state, State::Finishing)
        };
        let linked = match before {
            State::Recording { live, .. } => live
                .stop()
                .map(|recording| Box::new(recording.link(&self.locations)))
                .map_err(|error| error.to_string()),
            State::Unsaved(linked) => Ok(linked),
            _ => Err("Mukhbir isn't recording".into()),
        };
        let (state, result) = match linked {
            Err(error) => (State::Idle, Err(error)),
            Ok(linked) => match self.monitor.save_recording(&linked) {
                Ok((id, report)) => (State::Idle, Ok(Finished { id, report })),
                Err(error) => (State::Unsaved(linked), Err(error)),
            },
        };
        *lock(&self.state) = state;
        result
    }

    /// What was recorded before would come back when the recording is saved.
    pub fn delete_everything(&self) -> Result<(), String> {
        let mut state = lock(&self.state);
        if !matches!(*state, State::Idle | State::Unsaved(_)) {
            return Err("stop the recording first".into());
        }
        self.monitor.delete_everything()?;
        *state = State::Idle;
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<SavedRecording>, String> {
        self.monitor.recordings()
    }

    pub fn report(&self, id: i64) -> Result<Report, String> {
        let report = self.monitor.recording(id)?;
        report.ok_or("that report is gone, or a newer Mukhbir saved it".into())
    }

    /// Exactly what `export` would save.
    pub fn text(&self, id: i64) -> Result<String, String> {
        let home = std::env::home_dir();
        Ok(self
            .report(id)?
            .text(home.as_deref().and_then(Path::to_str)))
    }

    /// Saves the report as a new file, and says where. It never replaces a file.
    pub fn export(&self, id: i64, folder: &Path) -> Result<PathBuf, String> {
        let text = self.text(id)?;
        for number in 1..100 {
            let extra = if number == 1 {
                String::new()
            } else {
                format!(" ({number})")
            };
            let path = folder.join(format!("Mukhbir report {id}{extra}.txt"));
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path);
            let mut file = match file {
                Ok(file) => file,
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.to_string()),
            };
            let written = file.write_all(text.as_bytes());
            drop(file);
            if let Err(error) = written {
                // Half a report would look like a whole one.
                let _ = std::fs::remove_file(&path);
                return Err(error.to_string());
            }
            return Ok(path);
        }
        Err("there are too many copies of it already".into())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};

    use mukhbir_ipc::{Event, EventKind, Losses, Message, Running};
    use mukhbir_platform::fake::FakeFirewall;
    use mukhbir_platform::{Computer, Line, RecordError, SelfTest, begin};

    use super::*;

    const TERMINAL: (u32, i64) = (10, 100);

    /// Its helper says everything at once.
    #[derive(Default)]
    struct FakeRecorder {
        declines: bool,
        senders: Mutex<Vec<Sender<Message>>>,
    }

    struct FakeComputer;

    impl Computer for FakeComputer {
        fn self_test(&self) -> Result<SelfTest, RecordError> {
            let address = "127.0.0.1:5000".parse().unwrap();
            Ok(SelfTest {
                process: (70, 90),
                address,
            })
        }
        fn open_terminal(&self) -> Result<(u32, i64), RecordError> {
            Ok(TERMINAL)
        }
        fn details(&self, _: &[Running]) -> Vec<((u32, i64), mukhbir_core::ProcessInfo)> {
            vec![]
        }
        fn now_ms(&self) -> i64 {
            1_800_000_000_000
        }
    }

    impl Recorder for FakeRecorder {
        fn can_record(&self) -> Result<(), RecordError> {
            Ok(())
        }
        fn start(&self, also: Option<&str>, _: isize) -> Result<LiveRecording, RecordError> {
            if self.declines {
                return Err(RecordError::Declined);
            }
            let event = |time, kind| Message::Event(Event { time, kind });
            let process = |pid, created| Running {
                pid,
                created,
                parent: 5,
                program: r"C:\Demo\demo.exe".into(),
            };
            let started = |(pid, created)| EventKind::Started {
                process: process(pid, created),
                creator: 5,
            };
            let connected = |pid, to: &str| EventKind::Connected {
                pid,
                to: to.parse().unwrap(),
            };
            let (sender, messages) = channel();
            for message in [
                Message::Listening,
                event(90, started((70, 90))),
                event(91, connected(70, "127.0.0.1:5000")),
                Message::Running(vec![]),
                event(100, started(TERMINAL)),
                event(101, connected(10, "192.0.2.1:443")),
                Message::Finished(Losses::default()),
            ] {
                sender.send(message).unwrap();
            }
            lock(&self.senders).push(sender);
            begin(
                Line {
                    messages,
                    order: Box::new(|_| true),
                },
                FakeComputer,
                also,
            )
        }
    }

    fn recordings(recorder: FakeRecorder) -> (tempfile::TempDir, Recordings) {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("history.db");
        let (monitor, _) = Monitor::new(file, Box::new(FakeFirewall::default()));
        (
            folder,
            Recordings::new(Box::new(recorder), Arc::new(monitor), Default::default()),
        )
    }

    #[test]
    fn records_saves_and_exports() {
        let (folder, recordings) = recordings(FakeRecorder::default());
        assert_eq!(recordings.status().state, "idle");
        recordings.start(None, 0).unwrap();
        assert_eq!(recordings.status().state, "recording");
        assert!(recordings.start(None, 0).unwrap_err().contains("already"));
        assert!(recordings.delete_everything().is_err());

        let finished = recordings.stop().unwrap();
        assert!(finished.report.servers[0].is_new && finished.report.incomplete.is_empty());
        assert_eq!(recordings.status().state, "idle");
        assert_eq!(recordings.report(finished.id).unwrap(), finished.report);
        assert_eq!(recordings.list().unwrap().len(), 1);

        let first = recordings.export(finished.id, folder.path()).unwrap();
        let second = recordings.export(finished.id, folder.path()).unwrap();
        assert_ne!(first, second, "it never replaces a file");
        let text = std::fs::read_to_string(first).unwrap();
        assert_eq!(text, recordings.text(finished.id).unwrap());

        recordings.delete_everything().unwrap();
        assert!(recordings.report(finished.id).is_err());
    }

    /// Saving fails until the monitor has said "there is space".
    fn with_a_full_disk() -> (tempfile::TempDir, Recordings) {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("history.db");
        drop(mukhbir_core::History::open(&file).unwrap());
        let trigger = "CREATE TRIGGER full BEFORE INSERT ON recordings
                       WHEN NOT EXISTS (SELECT 1 FROM settings WHERE key = 'there is space')
                       BEGIN SELECT RAISE(ABORT, 'the disk is full'); END";
        let database = rusqlite::Connection::open(&file).unwrap();
        database.execute_batch(trigger).unwrap();
        drop(database);
        let (monitor, _) = Monitor::new(file, Box::new(FakeFirewall::default()));
        let recorder = Box::new(FakeRecorder::default());
        let recordings = Recordings::new(recorder, Arc::new(monitor), Default::default());
        recordings.start(None, 0).unwrap();
        assert!(recordings.stop().unwrap_err().contains("disk is full"));
        assert_eq!(recordings.status().state, "unsaved");
        (folder, recordings)
    }

    #[test]
    fn a_recording_that_could_not_be_saved_is_kept() {
        let (_folder, recordings) = with_a_full_disk();
        assert!(recordings.stop().is_err(), "it stays until it's saved");
        assert!(recordings.monitor.first_time("there is space"));
        assert_eq!(recordings.stop().unwrap().report.servers.len(), 1);
        assert_eq!(recordings.status().state, "idle");
    }

    #[test]
    fn an_unsaved_recording_can_be_deleted() {
        let (_folder, recordings) = with_a_full_disk();
        recordings.delete_everything().unwrap();
        assert_eq!(recordings.status().state, "idle");
    }

    #[test]
    fn saying_no_leaves_nothing_running() {
        let recorder = FakeRecorder {
            declines: true,
            ..Default::default()
        };
        let (_folder, recordings) = recordings(recorder);
        let problem = recordings.start(None, 0).unwrap_err();
        assert_eq!(problem, "you said no, so nothing was recorded");
        assert_eq!(recordings.status().state, "idle");
        assert!(recordings.stop().is_err());
        assert_eq!(recordings.status().state, "idle");
    }

    #[test]
    fn an_app_we_do_not_know_cannot_be_added() {
        let (_folder, recordings) = recordings(FakeRecorder::default());
        assert!(recordings.start(Some(r"C:\Demo\demo.exe"), 0).is_err());
        assert_eq!(recordings.status().state, "idle");
    }
}
