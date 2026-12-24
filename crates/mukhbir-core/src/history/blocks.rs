//! Follows the firewall rules that Mukhbir added, and notices when one doesn't work.

use rusqlite::{OptionalExtension, params};

use super::{Ends, History, HistoryError};
use crate::identity::{path_key, same_file};
use crate::{Observed, TcpState};

/// Connections from around the time of the block don't prove anything. They may be older than
/// they look, because Mukhbir looks only once a second.
const SETTLE_MS: i64 = 5000;

/// A rule that Windows Firewall has right now.
#[derive(Clone, Debug)]
pub struct ActiveBlock {
    pub id: String,
    pub program: String,
}

/// What we know about one block, besides the rule itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockFacts {
    pub id: String,
    /// In milliseconds since 1970, like all times here.
    pub since: Option<i64>,
    /// When it went online anyway, if we have saved that.
    pub failed: Option<i64>,
    /// It's online now, over a connection from after the block.
    pub is_online: bool,
    /// It's online now, but only over a connection from before the block.
    pub has_old_connection: bool,
    /// The same app is online from another folder, which the rule doesn't cover.
    pub also_runs_from: Option<String>,
}

impl History {
    /// Call this only with the real list from Windows. Rules that are missing count as removed.
    pub fn check_blocks(
        &self,
        active: &[ActiveBlock],
        observed: &[Observed],
        now: i64,
    ) -> Result<Vec<BlockFacts>, HistoryError> {
        let logged: Vec<String> = self
            .database
            .prepare_cached("SELECT id FROM firewall_rules WHERE removed IS NULL")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        for id in logged {
            if !active.iter().any(|block| block.id == id) {
                self.database.execute(
                    "UPDATE firewall_rules SET removed = ?1 WHERE id = ?2",
                    params![now, id],
                )?;
            }
        }
        active
            .iter()
            .map(|block| self.check_block(block, observed, now))
            .collect()
    }

    fn check_block(
        &self,
        block: &ActiveBlock,
        observed: &[Observed],
        now: i64,
    ) -> Result<BlockFacts, HistoryError> {
        let saved = self
            .database
            .prepare_cached(
                "SELECT created, failed FROM firewall_rules WHERE id = ?1 AND removed IS NULL",
            )?
            .query_row([&block.id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        let (since, failed) = match saved {
            Some(saved) => saved,
            None => {
                self.database.execute(
                    "INSERT INTO firewall_rules (id, program, created) VALUES (?1, ?2, ?3)
                     ON CONFLICT (id) DO UPDATE SET
                         program = excluded.program, created = excluded.created,
                         removed = NULL, failed = NULL",
                    params![block.id, block.program, now],
                )?;
                (now, None)
            }
        };
        let mut facts = BlockFacts {
            id: block.id.clone(),
            since: Some(since),
            failed,
            ..Default::default()
        };
        let key = path_key(&block.program);
        for item in observed {
            let Some(path) = item.process.as_ref().and_then(|info| info.path.as_ref()) else {
                continue;
            };
            if !same_file(path, &block.program) {
                if path_key(path) == key {
                    facts.also_runs_from = Some(path.clone());
                }
                continue;
            }
            let row = self.open.get(&Ends::of(&item.connection));
            if item.is_incoming || row.is_some_and(|row| row.is_incoming) {
                continue;
            }
            // Other states can be left over from attempts that the firewall stopped.
            if item.connection.state != TcpState::Established {
                continue;
            }
            match self.started(item)? {
                Some(started) if started > since + SETTLE_MS => facts.is_online = true,
                _ => facts.has_old_connection = true,
            }
        }
        Ok(facts)
    }

    fn started(&self, item: &Observed) -> Result<Option<i64>, HistoryError> {
        let Some(row) = self.open.get(&Ends::of(&item.connection)) else {
            return Ok(None);
        };
        Ok(self
            .database
            .prepare_cached("SELECT started FROM connections WHERE id = ?1")?
            .query_row([row.id], |row| row.get(0))
            .optional()?)
    }

    /// Remembers that a blocked app went online. Returns true the first time.
    pub fn block_failed(&self, id: &str, now: i64) -> Result<bool, HistoryError> {
        let changed = self.database.execute(
            "UPDATE firewall_rules SET failed = ?1 WHERE id = ?2 AND failed IS NULL",
            params![now, id],
        )?;
        Ok(changed > 0)
    }

    /// The program behind a row in the live list or the history. It's the real path. The one in
    /// the row was made safe to show, so it could name another file.
    pub fn program_of(&self, row_id: &str) -> Result<Option<String>, HistoryError> {
        if let Ok(id) = row_id.parse::<i64>() {
            return Ok(self
                .database
                .query_row(
                    "SELECT app_path FROM connections WHERE id = ?1",
                    [id],
                    |row| row.get(0),
                )
                .optional()?
                .flatten());
        }
        let parts: Vec<_> = row_id.split('|').collect();
        let [pid, local, remote] = parts[..] else {
            return Ok(None);
        };
        let (Ok(pid), Ok(remote)) = (pid.parse::<u32>(), remote.parse::<std::net::SocketAddr>())
        else {
            return Ok(None);
        };
        // Also finds it when it has just closed.
        Ok(self
            .database
            .query_row(
                "SELECT app_path FROM connections
                 WHERE pid = ?1 AND local_address = ?2 AND remote_ip = ?3 AND remote_port = ?4
                 ORDER BY id DESC LIMIT 1",
                params![
                    pid,
                    local,
                    remote.ip().to_canonical().to_string(),
                    remote.port()
                ],
                |row| row.get(0),
            )
            .optional()?
            .flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Location, ProcessInfo, TcpConnection};

    const NOW: i64 = 1_800_000_000_000;
    const PROGRAM: &str = r"C:\Demo\app-1.0\demo.exe";

    fn new_history() -> (tempfile::TempDir, History) {
        let folder = tempfile::tempdir().unwrap();
        let history = History::open(&folder.path().join("history.db")).unwrap();
        (folder, history)
    }

    fn online(path: &str, port: u16) -> Observed {
        Observed {
            connection: TcpConnection {
                pid: 42,
                local: format!("192.0.2.10:{port}").parse().unwrap(),
                remote: "203.0.113.5:443".parse().unwrap(),
                state: TcpState::Established,
            },
            process: Some(ProcessInfo {
                name: "demo.exe".into(),
                path: Some(path.into()),
                started: Some(1000),
                ..Default::default()
            }),
            location: Location::default(),
            domain: None,
            is_incoming: false,
        }
    }

    fn active() -> [ActiveBlock; 1] {
        [ActiveBlock {
            id: "one".into(),
            program: PROGRAM.into(),
        }]
    }

    fn look(history: &mut History, observed: &[Observed], now: i64) -> BlockFacts {
        history.record(observed, now).unwrap();
        history
            .check_blocks(&active(), observed, now)
            .unwrap()
            .remove(0)
    }

    #[test]
    fn a_new_connection_means_the_block_does_not_work() {
        let (_folder, mut history) = new_history();
        assert!(!look(&mut history, &[], NOW).is_online);
        let facts = look(&mut history, &[online(PROGRAM, 1)], NOW + 60_000);
        assert!(facts.is_online);
        assert_eq!((facts.since, facts.failed), (Some(NOW), None));

        assert!(history.block_failed("one", NOW + 60_000).unwrap());
        assert!(!history.block_failed("one", NOW + 61_000).unwrap());
        let facts = look(&mut history, &[], NOW + 70_000);
        assert_eq!(facts.failed, Some(NOW + 60_000));
    }

    #[test]
    fn an_older_connection_does_not() {
        let (_folder, mut history) = new_history();
        history.record(&[online(PROGRAM, 1)], NOW - 1000).unwrap();
        for now in [NOW, NOW + 60_000] {
            let facts = look(&mut history, &[online(PROGRAM, 1)], now);
            assert!(!facts.is_online && facts.has_old_connection);
        }
    }

    #[test]
    fn a_stopped_attempt_does_not() {
        let (_folder, mut history) = new_history();
        look(&mut history, &[], NOW);
        let mut attempt = online(PROGRAM, 1);
        attempt.connection.state = TcpState::SynSent;
        let facts = look(&mut history, &[attempt], NOW + 60_000);
        assert!(!facts.is_online && !facts.has_old_connection);
    }

    #[test]
    fn a_visitor_does_not_mean_that_the_block_failed() {
        let (_folder, mut history) = new_history();
        look(&mut history, &[], NOW);
        let mut visitor = online(PROGRAM, 1);
        visitor.is_incoming = true;
        let facts = look(&mut history, &[visitor], NOW + 60_000);
        assert!(!facts.is_online && !facts.has_old_connection);
        // The app has stopped listening, but it's still the same visitor.
        let facts = look(&mut history, &[online(PROGRAM, 1)], NOW + 61_000);
        assert!(!facts.is_online && !facts.has_old_connection);
    }

    #[test]
    fn a_rule_that_comes_back_starts_again() {
        let (_folder, mut history) = new_history();
        look(&mut history, &[], NOW);
        history.block_failed("one", NOW).unwrap();
        history.check_blocks(&[], &[], NOW + 1).unwrap();
        for now in [NOW + 2, NOW + 3] {
            let facts = look(&mut history, &[], now);
            assert_eq!((facts.since, facts.failed), (Some(NOW + 2), None));
        }
    }

    #[test]
    fn notices_a_new_version_folder() {
        let (_folder, mut history) = new_history();
        let newer = r"C:\Demo\app-2.0\demo.exe";
        let facts = look(&mut history, &[online(newer, 1)], NOW);
        assert_eq!(facts.also_runs_from.as_deref(), Some(newer));
        assert!(!facts.is_online);
        let same = online(&PROGRAM.to_uppercase(), 1);
        assert_eq!(look(&mut history, &[same], NOW).also_runs_from, None);
    }

    #[test]
    fn delete_everything_forgets_the_log_but_not_the_block() {
        let (_folder, mut history) = new_history();
        look(&mut history, &[online(PROGRAM, 1)], NOW);
        history.block_failed("one", NOW).unwrap();
        history.delete_everything().unwrap();
        let facts = look(&mut history, &[online(PROGRAM, 1)], NOW + 60_000);
        assert_eq!((facts.since, facts.failed), (Some(NOW + 60_000), None));
        assert!(!facts.is_online);
    }

    #[test]
    fn a_missing_rule_counts_as_removed() {
        let (_folder, mut history) = new_history();
        look(&mut history, &[], NOW);
        assert_eq!(history.check_blocks(&[], &[], NOW + 1).unwrap(), []);
        let removed: i64 = history
            .database
            .query_row("SELECT removed FROM firewall_rules", [], |row| row.get(0))
            .unwrap();
        assert_eq!(removed, NOW + 1);
    }

    #[test]
    fn finds_the_real_program_behind_a_row() {
        let (_folder, mut history) = new_history();
        // The window shows this one as `demo[U+202E].exe`, which is another file.
        let path = "C:\\Demo\\demo\u{202E}.exe";
        let item = online(path, 1);
        let live = item.to_row().id;
        history.record(&[item], NOW).unwrap();
        assert_eq!(history.program_of(&live).unwrap().as_deref(), Some(path));
        history.record(&[], NOW + 1000).unwrap();
        assert_eq!(history.program_of(&live).unwrap().as_deref(), Some(path));
        let saved = history.search("", false).unwrap().rows.remove(0).id;
        assert_eq!(history.program_of(&saved).unwrap().as_deref(), Some(path));
        for unknown in ["", "99", "x|y|z", "1|2", path] {
            assert_eq!(history.program_of(unknown).unwrap(), None);
        }
    }
}
