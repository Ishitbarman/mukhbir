//! The history of connections, in a database file that never leaves this computer.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::Serialize;

use self::alerts::Look;
use crate::identity::{app_key, script_key};
use crate::view::described;
use crate::{ConnectionRow, Location, Observed, ProcessInfo, Script, Settings, TcpConnection};

mod alerts;
mod blocks;
mod recordings;

pub use alerts::{AlertRow, Alerts, KnownApp, Notice, SignatureRequest};
pub use blocks::{ActiveBlock, BlockFacts};
pub use recordings::SavedRecording;

/// Connections are deleted this many days after they end.
pub const KEEP_DAYS: i64 = 90;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How often "still open" is saved. Saving it every second would wear the disk for nothing.
const SAVE_EVERY_MS: i64 = 30 * 1000;
const PAGE_SIZE: usize = 200;
const VERSION: i64 = 6;
const PROTOCOL: &str = "tcp";
const SOURCE: &str = "poll";

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error("the history was saved by a newer version of Mukhbir")]
    NewerVersion,
    #[error("Mukhbir is already open in another window")]
    InUse,
    #[error("the history file could not be used ({0})")]
    Database(rusqlite::Error),
    #[error("the history folder could not be created ({0})")]
    Folder(std::io::Error),
}

impl From<rusqlite::Error> for HistoryError {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
                Self::InUse
            }
            _ => Self::Database(error),
        }
    }
}

/// The process and the two ends of a connection. No two open connections share these.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Ends {
    pid: u32,
    local: String,
    remote_ip: String,
    remote_port: u16,
}

impl Ends {
    fn of(connection: &TcpConnection) -> Self {
        Self {
            pid: connection.pid,
            local: connection.local.to_string(),
            remote_ip: connection.remote.ip().to_canonical().to_string(),
            remote_port: connection.remote.port(),
        }
    }
}

/// A connection that was open the last time we looked.
#[derive(Clone, Copy)]
struct OpenRow {
    id: i64,
    last_seen: i64,
    process: Known,
    /// Open at the first look. Its app counts as known, even if we learn its name later.
    baseline: bool,
    /// Stays true when the app stops listening while the connection is still open.
    is_incoming: bool,
}

/// How much we know about the process behind a connection.
#[derive(Clone, Copy)]
struct Known {
    /// 0 when unknown.
    started: i64,
    /// One each for the process, its start time and its script. More is better.
    details: u8,
}

impl Known {
    fn of(process: Option<&ProcessInfo>) -> Self {
        let started = process.and_then(|info| info.started).unwrap_or(0);
        let script_status = process.map(|info| info.script.status());
        Self::new(started, script_status)
    }

    /// `script_status` is `None` when there is no process.
    fn new(started: i64, script_status: Option<&str>) -> Self {
        let details = match script_status {
            None => 0,
            Some(status) => 1 + u8::from(started != 0) + u8::from(status != "needsAdmin"),
        };
        Self { started, details }
    }

    /// Windows reuses process IDs, so two different start times mean two processes. An unknown
    /// one proves nothing: a connection can outlive its process for a moment.
    fn may_be_same_process(self, other: Self) -> bool {
        self.started == other.started || self.started == 0 || other.started == 0
    }
}

pub struct History {
    database: Connection,
    /// The connections that were open the last time we looked.
    open: HashMap<Ends, OpenRow>,
    last_saved: i64,
    next_cleanup: i64,
    /// The programs whose signature we have already asked for: process ID, start time and path.
    checked: HashSet<(u32, i64, String)>,
    asked_for_known: bool,
    /// Goes up with every "Delete everything".
    round: u32,
}

#[derive(Debug, Serialize)]
pub struct HistoryPage {
    pub rows: Vec<ConnectionRow>,
    /// True when older matches were left out.
    pub more: bool,
}

impl History {
    /// Opens the history, or creates it. A file that can't be opened is never deleted.
    pub fn open(file: &Path) -> Result<Self, HistoryError> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(HistoryError::Folder)?;
        }
        let mut database = Connection::open(file)?;
        database.busy_timeout(Duration::from_millis(500))?;
        // Two copies of Mukhbir would record everything twice, so only one can use the file.
        database.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        database.pragma_update(None, "journal_mode", "WAL")?;
        database.pragma_update(None, "foreign_keys", true)?;
        // Overwrites deleted data with zeros, so it can't be recovered from the file.
        database.pragma_update(None, "secure_delete", true)?;
        upgrade(&mut database)?;
        let open = still_open(&database)?;
        Ok(Self {
            database,
            open,
            last_saved: 0,
            next_cleanup: 0,
            checked: HashSet::new(),
            asked_for_known: false,
            round: 0,
        })
    }

    /// Saves what is open right now. Connections that were open before and are missing from
    /// `observed` have ended. Don't call this when reading the connections failed.
    pub fn record(&mut self, observed: &[Observed], now: i64) -> Result<(), HistoryError> {
        let current: HashMap<Ends, &Observed> = observed
            .iter()
            .map(|item| (Ends::of(&item.connection), item))
            .collect();
        let save_open = now - self.last_saved >= SAVE_EVERY_MS;
        let clean_up = now >= self.next_cleanup;
        let mut deleted = 0;

        let transaction = self
            .database
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        let baseline = transaction
            .prepare_cached(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            )?
            .execute(params![alerts::BEGAN, now.to_string()])?
            > 0;
        // Changes are made on a new list, so a failed save leaves nothing half done.
        let mut open = HashMap::new();
        for (ends, row) in &self.open {
            let is_same = |item: &&Observed| {
                Known::of(item.process.as_ref()).may_be_same_process(row.process)
            };
            if current.get(ends).is_some_and(is_same) {
                open.insert(ends.clone(), *row);
            } else {
                // It ended some time after we last saw it. The laptop may have slept since.
                end(&transaction, *row)?;
            }
        }
        for (ends, item) in current {
            let known = Known::of(item.process.as_ref());
            let mut row = match open.get(&ends) {
                Some(row) => *row,
                None => OpenRow {
                    id: insert(&transaction, &ends, item, Look { now, baseline })?,
                    last_seen: now,
                    process: Known::of(None),
                    baseline,
                    is_incoming: false,
                },
            };
            let look = Look {
                now,
                baseline: row.baseline,
            };
            if let Some(process) = &item.process
                && known.details > row.process.details
            {
                save_process(&transaction, row.id, item.connection.pid, process, look)?;
                row.process = known;
            }
            row.last_seen = now;
            row.is_incoming |= item.is_incoming;
            open.insert(ends, row);
        }
        if save_open {
            transaction.execute(
                "UPDATE connections SET last_seen = ?1 WHERE ended IS NULL",
                [now],
            )?;
        }
        if clean_up {
            deleted = delete_old(&transaction, now)?;
        }
        transaction.commit()?;

        self.open = open;
        if save_open {
            self.last_saved = now;
        }
        if clean_up {
            self.next_cleanup = now + DAY_MS;
        }
        if deleted > 0 {
            self.empty_log()?;
        }
        Ok(())
    }

    /// Deletes what has been kept long enough. Unlike `record`, this doesn't need a successful
    /// look at what is open.
    pub fn expire(&mut self, now: i64) -> Result<(), HistoryError> {
        if now < self.next_cleanup {
            return Ok(());
        }
        let transaction = self.database.transaction()?;
        let deleted = delete_old(&transaction, now)?;
        transaction.commit()?;
        self.next_cleanup = now + DAY_MS;
        if deleted > 0 {
            self.empty_log()?;
        }
        Ok(())
    }

    /// The newest connections whose details contain `text`.
    pub fn search(&self, text: &str, hide_home_network: bool) -> Result<HistoryPage, HistoryError> {
        // `%` and `_` are wildcards in SQL, but the user means them literally.
        let escaped = text
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let mut query = self.database.prepare_cached(
            "SELECT c.*, a.name AS app_name, s.package AS script_package
             FROM connections c
             LEFT JOIN apps a ON a.id = c.app_id
             LEFT JOIN scripts s ON s.id = c.script_id
             WHERE concat_ws(char(10), a.name, c.app_path, c.script_path, s.package, c.services, c.pid,
                             c.remote_ip, c.remote_port, c.domain, c.country, c.owner)
                   LIKE ?1 ESCAPE '\\'
             ORDER BY c.started DESC, c.id DESC",
        )?;
        let mut page = HistoryPage {
            rows: Vec::new(),
            more: false,
        };
        // Rows are read one by one, so hidden ones don't use up the page.
        for row in query.query_map([format!("%{escaped}%")], to_row)? {
            let row = row?;
            if hide_home_network && row.home_network {
                continue;
            }
            if page.rows.len() == PAGE_SIZE {
                page.more = true;
                break;
            }
            page.rows.push(row);
        }
        Ok(page)
    }

    pub fn settings(&self) -> Result<Settings, HistoryError> {
        let saved: Option<String> = self
            .database
            .query_row(
                "SELECT value FROM settings WHERE key = 'window'",
                [],
                |row| row.get(0),
            )
            .optional()?;
        // Settings that can't be read are only choices, so starting again is fine.
        let settings = saved.and_then(|text| serde_json::from_str::<Settings>(&text).ok());
        Ok(settings.unwrap_or_default().checked())
    }

    pub fn save_settings(&self, settings: Settings) -> Result<(), HistoryError> {
        let text = serde_json::to_string(&settings.checked()).expect("choices convert to JSON");
        self.database.execute(
            "INSERT INTO settings (key, value) VALUES ('window', ?1)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            [text],
        )?;
        Ok(())
    }

    /// Deletes everything, including settings and the permanent "first seen" list. Connections
    /// that are still open are recorded again, as new ones.
    pub fn delete_everything(&mut self) -> Result<(), HistoryError> {
        let transaction = self.database.transaction()?;
        transaction.execute_batch(
            "DELETE FROM connections; DELETE FROM scripts; DELETE FROM apps; DELETE FROM first_seen;
             DELETE FROM settings; DELETE FROM alerts; DELETE FROM signatures; DELETE FROM muted;
             DELETE FROM firewall_rules; DELETE FROM recordings; DELETE FROM domain_networks;",
        )?;
        transaction.commit()?;
        self.open.clear();
        self.checked.clear();
        self.round += 1;
        // Shrinks the file.
        self.database.execute_batch("VACUUM;")?;
        self.empty_log()
    }

    /// SQLite saves changes to a log first, and deleted rows can still be in it.
    fn empty_log(&self) -> Result<(), HistoryError> {
        self.database
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }
}

fn delete_old(transaction: &Transaction, now: i64) -> Result<usize, HistoryError> {
    let mut deleted = transaction.execute(
        "DELETE FROM connections WHERE ended < ?1",
        [now - KEEP_DAYS * DAY_MS],
    )?;
    deleted += alerts::clean_up(transaction, now)?;
    deleted += recordings::clean_up(transaction, now)?;
    Ok(deleted)
}

fn upgrade(database: &mut Connection) -> Result<(), HistoryError> {
    let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > VERSION {
        return Err(HistoryError::NewerVersion);
    }
    if version < 1 {
        transaction.execute_batch(include_str!("history.sql"))?;
    }
    if version < 2 {
        transaction.execute_batch(include_str!("history_2.sql"))?;
    }
    if version < 3 {
        transaction.execute_batch(include_str!("history_3.sql"))?;
    }
    if version < 4 {
        transaction.execute_batch(include_str!("history_4.sql"))?;
    }
    if version < 5 {
        transaction.execute_batch(include_str!("history_5.sql"))?;
    }
    if version < 6 {
        transaction.execute_batch(include_str!("history_6.sql"))?;
    }
    transaction.pragma_update(None, "user_version", VERSION)?;
    transaction.commit()?;
    Ok(())
}

/// Connections that were open when Mukhbir last closed. Some may still be.
fn still_open(database: &Connection) -> Result<HashMap<Ends, OpenRow>, HistoryError> {
    let mut query = database.prepare(
        "SELECT pid, local_address, remote_ip, remote_port, id, last_seen, process_started,
                iif(app_id IS NULL, NULL, script_status),
                started <= (SELECT CAST(value AS INTEGER) FROM settings WHERE key = ?1)
         FROM connections WHERE ended IS NULL ORDER BY id",
    )?;
    let rows = query.query_map([alerts::BEGAN], |row| {
        let ends = Ends {
            pid: row.get(0)?,
            local: row.get(1)?,
            remote_ip: row.get(2)?,
            remote_port: row.get(3)?,
        };
        let script_status: Option<String> = row.get(7)?;
        let open = OpenRow {
            id: row.get(4)?,
            last_seen: row.get(5)?,
            process: Known::new(row.get(6)?, script_status.as_deref()),
            // NULL before alerts have begun. The next look is then the first one.
            baseline: row.get::<_, Option<bool>>(8)?.unwrap_or(true),
            is_incoming: false,
        };
        Ok((ends, open))
    })?;
    let mut open = HashMap::new();
    for row in rows.collect::<Result<Vec<_>, _>>()? {
        // Early test versions could save one connection twice. Keep the newest one open.
        if let Some(older) = open.insert(row.0, row.1) {
            end(database, older)?;
        }
    }
    Ok(open)
}

fn end(database: &Connection, row: OpenRow) -> Result<(), HistoryError> {
    database
        .prepare_cached("UPDATE connections SET last_seen = ?1, ended = ?1 WHERE id = ?2")?
        .execute(params![row.last_seen, row.id])?;
    Ok(())
}

/// Saves a new connection, without its process. `save_process` adds that.
fn insert(
    transaction: &Transaction,
    ends: &Ends,
    observed: &Observed,
    look: Look,
) -> Result<i64, HistoryError> {
    see(transaction, "ip", &ends.remote_ip, look)?;
    if let Some((domain, _)) = &observed.domain {
        see(transaction, "domain", &domain.to_lowercase(), look)?;
    }
    let location = &observed.location;
    transaction
        .prepare_cached(
            "INSERT INTO connections (
                script_status, services, process_started, pid, protocol, local_address, remote_ip,
                remote_port, domain, domain_source, country_code, country, owner, asn, started,
                last_seen, source
             ) VALUES (
                'notAHost', '[]', 0, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, ?13
             )",
        )?
        .execute(params![
            ends.pid,
            PROTOCOL,
            ends.local,
            ends.remote_ip,
            ends.remote_port,
            observed.domain.as_ref().map(|(name, _)| name),
            observed.domain.as_ref().map(|(_, source)| source),
            location.country_code,
            location.country,
            location.owner,
            location.asn,
            look.now,
            SOURCE,
        ])?;
    Ok(transaction.last_insert_rowid())
}

/// Adds what we know about the process. Some of it can arrive after the connection.
fn save_process(
    transaction: &Transaction,
    connection_id: i64,
    pid: u32,
    process: &ProcessInfo,
    look: Look,
) -> Result<(), HistoryError> {
    let (app_id, app_is_new) = save_app(transaction, process, look)?;
    let script_id = save_script(transaction, process, app_id, app_is_new, look)?;
    if process.script == Script::NotIdentified {
        let id = (pid, process.started.unwrap_or(0));
        let key = app_key(process);
        alerts::unidentified_script(transaction, &key, connection_id, id, app_is_new, look)?;
    }
    let script_path = match &process.script {
        Script::Identified { path, .. } => Some(path),
        _ => None,
    };
    let services = serde_json::to_string(&process.services).expect("text always converts to JSON");
    transaction
        .prepare_cached(
            "UPDATE connections SET app_id = ?1, app_path = ?2, script_id = ?3, script_path = ?4,
                script_status = ?5, services = ?6, process_started = ?7
             WHERE id = ?8",
        )?
        .execute(params![
            app_id,
            process.path,
            script_id,
            script_path,
            process.script.status(),
            services,
            process.started.unwrap_or(0),
            connection_id,
        ])?;
    Ok(())
}

fn save_app(
    transaction: &Transaction,
    process: &ProcessInfo,
    look: Look,
) -> Result<(i64, bool), HistoryError> {
    let key = app_key(process);
    let is_new = see(transaction, "app", &key, look)?;
    if is_new {
        alerts::new_app(transaction, &key, look)?;
    }
    // An update can move the app to a new version folder, so keep the latest path.
    let id = transaction
        .prepare_cached(
            "INSERT INTO apps (key, name, path) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET name = excluded.name, path = excluded.path
             RETURNING id",
        )?
        .query_row(params![key, process.name, process.path], |row| row.get(0))?;
    Ok((id, is_new))
}

fn save_script(
    transaction: &Transaction,
    process: &ProcessInfo,
    app_id: i64,
    app_is_new: bool,
    look: Look,
) -> Result<Option<i64>, HistoryError> {
    let (Some(key), Script::Identified { path, package }) = (script_key(process), &process.script)
    else {
        return Ok(None);
    };
    if see(transaction, "script", &key, look)? {
        alerts::new_script(transaction, &app_key(process), &key, app_is_new, look)?;
    }
    Ok(transaction
        .prepare_cached(
            "INSERT INTO scripts (key, app_id, path, package) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (key) DO UPDATE SET path = excluded.path
             RETURNING id",
        )?
        .query_row(params![key, app_id, path, package], |row| row.get(0))
        .optional()?)
}

/// Remembers the first time only. Returns true if this is it.
fn see(transaction: &Transaction, kind: &str, key: &str, look: Look) -> Result<bool, HistoryError> {
    let added = transaction
        .prepare_cached(
            "INSERT INTO first_seen (kind, key, first_seen, source, baseline)
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (kind, key) DO NOTHING",
        )?
        .execute(params![kind, key, look.now, SOURCE, look.baseline])?;
    Ok(added > 0)
}

fn to_row(row: &Row) -> rusqlite::Result<ConnectionRow> {
    let name: Option<String> = row.get("app_name")?;
    let services: String = row.get("services")?;
    let status: String = row.get("script_status")?;
    let script = match status.as_str() {
        "identified" => Script::Identified {
            path: row.get("script_path")?,
            package: row.get("script_package")?,
        },
        "notIdentified" => Script::NotIdentified,
        "needsAdmin" => Script::NeedsAdmin,
        _ => Script::NotAHost,
    };
    let path = row.get("app_path")?;
    let process = name.map(|name| ProcessInfo {
        name,
        path,
        started: None,
        services: serde_json::from_str(&services).unwrap_or_default(),
        script,
    });
    let location = Location {
        country_code: row.get("country_code")?,
        country: row.get("country")?,
        owner: row.get("owner")?,
        asn: row.get("asn")?,
    };
    let domain: Option<String> = row.get("domain")?;
    let source: Option<String> = row.get("domain_source")?;
    let remote_ip: String = row.get("remote_ip")?;
    Ok(ConnectionRow {
        id: row.get::<_, i64>("id")?.to_string(),
        pid: row.get("pid")?,
        home_network: remote_ip
            .parse()
            .is_ok_and(crate::connection::is_home_network),
        remote_ip,
        remote_port: row.get("remote_port")?,
        started: row.get("started")?,
        ended: row.get("ended")?,
        ..described(process.as_ref(), &location, domain.zip(source).as_ref())
    })
}

#[cfg(test)]
mod tests;
