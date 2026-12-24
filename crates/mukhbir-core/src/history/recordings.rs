//! Keeps the reports of Install Watch, and remembers which servers are no longer new.

use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;

use super::{DAY_MS, History, HistoryError, KEEP_DAYS};
use crate::recording::{Known, Linked, Report};

const SOURCE: &str = "etw";

/// One line in the list of recordings.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedRecording {
    pub id: i64,
    pub started: i64,
    pub stopped: i64,
}

impl History {
    /// Makes the report and saves it, together with every server in it. So the next recording
    /// won't call them new.
    pub fn save_recording(&mut self, linked: &Linked) -> Result<(i64, Report), HistoryError> {
        let transaction = self.database.transaction()?;
        let report = linked.report(&known_before(&transaction, linked)?);
        let (started, stopped) = (report.started, report.stopped);
        for (domain, ip, asn) in linked.places() {
            see(&transaction, "ip", &ip.to_string(), stopped)?;
            if let Some(domain) = domain {
                see(&transaction, "domain", domain, stopped)?;
            }
            // Without a name, only the network is remembered.
            if let Some(asn) = asn {
                transaction
                    .prepare_cached("INSERT OR IGNORE INTO domain_networks VALUES (?1, ?2, ?3)")?
                    .execute(params![domain.unwrap_or_default(), asn, stopped])?;
            }
        }
        let text = serde_json::to_string(&report).expect("a report always converts to JSON");
        transaction.execute(
            "INSERT INTO recordings (started, stopped, report) VALUES (?1, ?2, ?3)",
            params![started, stopped, text],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.commit()?;
        Ok((id, report))
    }

    /// The newest first.
    pub fn recordings(&self) -> Result<Vec<SavedRecording>, HistoryError> {
        let mut query = self
            .database
            .prepare_cached("SELECT id, started, stopped FROM recordings ORDER BY id DESC")?;
        let rows = query.query_map([], |row| {
            Ok(SavedRecording {
                id: row.get(0)?,
                started: row.get(1)?,
                stopped: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// `None` if it's gone, or if another version of Mukhbir saved it in a way we can't read.
    pub fn recording(&self, id: i64) -> Result<Option<Report>, HistoryError> {
        let text: Option<String> = self
            .database
            .prepare_cached("SELECT report FROM recordings WHERE id = ?1")?
            .query_row([id], |row| row.get(0))
            .optional()?;
        Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
    }
}

pub(super) fn clean_up(transaction: &Transaction, now: i64) -> Result<usize, HistoryError> {
    let oldest = now - KEEP_DAYS * DAY_MS;
    Ok(transaction.execute("DELETE FROM recordings WHERE stopped < ?1", [oldest])?)
}

/// What was known before the recording began. Mukhbir also watches during a recording, so a
/// server can already be in the history because of this very install.
fn known_before(transaction: &Transaction, linked: &Linked) -> Result<Known, HistoryError> {
    let before = linked.started();
    let mut known = Known::default();
    let mut first_seen = transaction.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM first_seen WHERE kind = ?1 AND key = ?2 AND first_seen < ?3)",
    )?;
    let mut domain_on = transaction.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM domain_networks
         WHERE domain = ?1 AND asn = ?2 AND first_seen < ?3)",
    )?;
    let mut network = transaction.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM connections WHERE asn = ?1 AND started < ?2)
             OR EXISTS (SELECT 1 FROM domain_networks WHERE asn = ?1 AND first_seen < ?2)",
    )?;
    for (domain, ip, asn) in linked.places() {
        if first_seen.query_row(params!["ip", ip.to_string(), before], |row| row.get(0))? {
            known.ips.insert(ip);
        }
        if let Some(asn) = asn
            && network.query_row(params![asn, before], |row| row.get(0))?
        {
            known.networks.insert(asn);
        }
        let Some(domain) = domain else { continue };
        if first_seen.query_row(params!["domain", domain, before], |row| row.get(0))? {
            known.domains.insert(domain.to_string());
        }
        if let Some(asn) = asn
            && domain_on.query_row(params![domain, asn, before], |row| row.get(0))?
        {
            known.domain_networks.insert((domain.to_string(), asn));
        }
    }
    Ok(known)
}

fn see(transaction: &Transaction, kind: &str, key: &str, now: i64) -> Result<(), HistoryError> {
    transaction
        .prepare_cached(
            "INSERT INTO first_seen (kind, key, first_seen, source, baseline)
             VALUES (?1, ?2, ?3, ?4, 0) ON CONFLICT (kind, key) DO NOTHING",
        )?
        .execute(params![kind, key, now, SOURCE])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use mukhbir_ipc::{Event, EventKind, Running};
    use tempfile::TempDir;

    use super::*;
    use crate::{Location, Locations, Observed, ProcessInfo, Recording, TcpConnection, TcpState};

    const NOW: i64 = 1_800_000_000_000;

    fn new_history() -> (TempDir, History) {
        let folder = tempfile::tempdir().unwrap();
        let history = History::open(&folder.path().join("history.db")).unwrap();
        (folder, history)
    }

    /// The terminal looks up a name, and connects to it.
    fn recorded(started: i64, name: Option<&str>, ip: &str) -> Linked {
        let ip = ip.parse().unwrap();
        let mut events = vec![Event {
            time: 1,
            kind: EventKind::Started {
                process: Running {
                    pid: 10,
                    created: 1,
                    parent: 5,
                    program: r"C:\Demo\demo.exe".into(),
                },
                creator: 5,
            },
        }];
        events.extend(name.map(|name| Event {
            time: 2,
            kind: EventKind::Resolved {
                pid: 10,
                name: name.into(),
                answers: vec![ip],
            },
        }));
        events.push(Event {
            time: 3,
            kind: EventKind::Connected {
                pid: 10,
                to: (ip, 443).into(),
            },
        });
        let recording = Recording {
            started,
            stopped: started + 1000,
            events,
            roots: vec![(10, 1)],
            ..Default::default()
        };
        recording.link(&Locations::default())
    }

    /// The live list sees the same address.
    fn polled(ip: &str) -> Observed {
        Observed {
            connection: TcpConnection {
                pid: 10,
                local: "192.0.2.10:50000".parse().unwrap(),
                remote: format!("{ip}:443").parse().unwrap(),
                state: TcpState::Established,
            },
            process: Some(ProcessInfo::default()),
            location: Location::default(),
            domain: None,
            is_incoming: false,
        }
    }

    fn is_new(history: &mut History, linked: &Linked) -> bool {
        history.save_recording(linked).unwrap().1.servers[0].is_new
    }

    #[test]
    fn a_second_recording_does_not_call_it_new() {
        let (_folder, mut history) = new_history();
        let name = Some("example.com");
        assert!(is_new(&mut history, &recorded(NOW, name, "192.0.2.1")));
        // The same site can answer from another address.
        assert!(!is_new(
            &mut history,
            &recorded(NOW + 5000, name, "192.0.2.2")
        ));
        assert!(is_new(
            &mut history,
            &recorded(NOW + 9000, Some("other.example"), "192.0.2.1")
        ));
        assert!(!is_new(
            &mut history,
            &recorded(NOW + 12000, None, "192.0.2.1")
        ));
    }

    #[test]
    fn a_network_is_remembered_without_a_name() {
        let (_folder, mut history) = new_history();
        let mut save = |started, ip| {
            let mut linked = recorded(started, None, ip);
            linked.set_network(1);
            let (_, report) = history.save_recording(&linked).unwrap();
            assert!(report.servers[0].is_new);
            report.servers[0].note.clone()
        };
        assert_eq!(save(NOW, "192.0.2.1"), None);
        assert!(save(NOW + 5000, "192.0.2.2").unwrap().contains("network"));
    }

    #[test]
    fn the_live_list_cannot_make_a_server_known_during_the_recording() {
        let (_folder, mut history) = new_history();
        history.record(&[polled("192.0.2.1")], NOW + 500).unwrap();
        assert!(is_new(&mut history, &recorded(NOW, None, "192.0.2.1")));
    }

    #[test]
    fn the_live_list_makes_a_server_known_before_the_recording() {
        let (_folder, mut history) = new_history();
        history.record(&[polled("192.0.2.1")], NOW - 500).unwrap();
        assert!(!is_new(&mut history, &recorded(NOW, None, "192.0.2.1")));
    }

    #[test]
    fn a_saved_report_reads_back_the_same() {
        let (_folder, mut history) = new_history();
        let linked = recorded(NOW, Some("example.com"), "192.0.2.1");
        let (id, report) = history.save_recording(&linked).unwrap();
        assert_eq!(history.recording(id).unwrap(), Some(report));
        assert_eq!(history.recordings().unwrap()[0].started, NOW);
        assert_eq!(history.recording(id + 1).unwrap(), None);
    }

    #[test]
    fn old_reports_are_deleted_but_their_servers_stay_known() {
        let (_folder, mut history) = new_history();
        let name = Some("example.com");
        history
            .save_recording(&recorded(NOW, name, "192.0.2.1"))
            .unwrap();
        let later = NOW + 91 * DAY_MS;
        history.record(&[], later).unwrap();
        assert!(history.recordings().unwrap().is_empty());
        assert!(!is_new(&mut history, &recorded(later, name, "192.0.2.1")));
    }

    #[test]
    fn expired_reports_are_deleted_without_saving_a_connection() {
        let (_folder, mut history) = new_history();
        let name = Some("example.com");
        history
            .save_recording(&recorded(NOW, name, "192.0.2.1"))
            .unwrap();
        let later = NOW + 91 * DAY_MS;
        history.expire(later).unwrap();
        assert!(history.recordings().unwrap().is_empty());
        assert!(!is_new(&mut history, &recorded(later, name, "192.0.2.1")));
    }

    #[test]
    fn delete_everything_also_deletes_recordings() {
        let (_folder, mut history) = new_history();
        let name = Some("example.com");
        history
            .save_recording(&recorded(NOW, name, "192.0.2.1"))
            .unwrap();
        history.delete_everything().unwrap();
        assert!(history.recordings().unwrap().is_empty());
        assert!(is_new(
            &mut history,
            &recorded(NOW + 5000, name, "192.0.2.1")
        ));
        let left: i64 = history
            .database
            .query_row(
                "SELECT count(*) FROM domain_networks WHERE first_seen < ?1",
                [NOW + 5000],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
    }
}
