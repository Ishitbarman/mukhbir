//! The history of connections, in a database file that never leaves this computer.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::Serialize;

use crate::identity::{app_key, script_key};
use crate::view::described;
use crate::{ConnectionRow, Location, Observed, ProcessInfo, Script};

/// Connections are deleted this many days after they end.
pub const KEEP_DAYS: i64 = 90;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How often "still open" is saved. Saving it every second would wear the disk for nothing.
const SAVE_EVERY_MS: i64 = 30 * 1000;
const PAGE_SIZE: usize = 200;
const VERSION: i64 = 1;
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

/// What makes a connection the same one as a second ago. The state isn't part of it. The
/// process start time is, because Windows reuses process IDs.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Identity {
    pid: u32,
    process_started: i64,
    local: String,
    remote_ip: String,
    remote_port: u16,
}

impl Identity {
    fn of(observed: &Observed) -> Self {
        let connection = &observed.connection;
        let started = observed.process.as_ref().and_then(|info| info.started);
        Self {
            pid: connection.pid,
            process_started: started.unwrap_or(0),
            local: connection.local.to_string(),
            remote_ip: connection.remote.ip().to_canonical().to_string(),
            remote_port: connection.remote.port(),
        }
    }
}

#[derive(Clone, Copy)]
struct OpenRow {
    id: i64,
    last_seen: i64,
}

pub struct History {
    database: Connection,
    /// The connections that were open the last time we looked.
    open: HashMap<Identity, OpenRow>,
    last_saved: i64,
    next_cleanup: i64,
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
        })
    }

    /// Saves what is open right now. Connections that were open before and are missing from
    /// `observed` have ended. Don't call this when reading the connections failed.
    pub fn record(&mut self, observed: &[Observed], now: i64) -> Result<(), HistoryError> {
        let current: HashMap<Identity, &Observed> = observed
            .iter()
            .map(|item| (Identity::of(item), item))
            .collect();
        let save_open = now - self.last_saved >= SAVE_EVERY_MS;
        let clean_up = now >= self.next_cleanup;

        let transaction = self
            .database
            .transaction_with_behavior(TransactionBehavior::Deferred)?;
        // Changes are made on a copy, so a failed save leaves nothing half done.
        let mut open = self.open.clone();
        open.retain(|identity, _| current.contains_key(identity));
        for (identity, row) in &self.open {
            if !current.contains_key(identity) {
                // It ended some time after we last saw it. The laptop may have slept since.
                transaction
                    .prepare_cached(
                        "UPDATE connections SET last_seen = ?1, ended = ?1 WHERE id = ?2",
                    )?
                    .execute(params![row.last_seen, row.id])?;
            }
        }
        for (identity, item) in current {
            let id = match open.get(&identity) {
                Some(row) => row.id,
                None => insert(&transaction, &identity, item, now)?,
            };
            open.insert(identity, OpenRow { id, last_seen: now });
        }
        if save_open {
            transaction.execute(
                "UPDATE connections SET last_seen = ?1 WHERE ended IS NULL",
                [now],
            )?;
        }
        if clean_up {
            transaction.execute(
                "DELETE FROM connections WHERE ended < ?1",
                [now - KEEP_DAYS * DAY_MS],
            )?;
        }
        transaction.commit()?;

        self.open = open;
        if save_open {
            self.last_saved = now;
        }
        if clean_up {
            self.next_cleanup = now + DAY_MS;
        }
        Ok(())
    }

    /// The newest connections whose details contain `text`.
    pub fn search(&self, text: &str) -> Result<HistoryPage, HistoryError> {
        // `%` and `_` are wildcards in SQL, but the user means them literally.
        let escaped = text
            .trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let mut query = self.database.prepare_cached(
            "SELECT c.*, a.name AS app_name, a.path AS app_path,
                    s.path AS script_path, s.package AS script_package
             FROM connections c
             LEFT JOIN apps a ON a.id = c.app_id
             LEFT JOIN scripts s ON s.id = c.script_id
             WHERE concat_ws(char(10), a.name, a.path, s.path, s.package, c.services, c.pid,
                             c.remote_ip, c.remote_port, c.domain, c.country, c.owner)
                   LIKE ?1 ESCAPE '\\'
             ORDER BY c.started DESC, c.id DESC
             LIMIT ?2",
        )?;
        let mut rows = query
            .query_map(
                params![format!("%{escaped}%"), PAGE_SIZE as i64 + 1],
                to_row,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        let more = rows.len() > PAGE_SIZE;
        rows.truncate(PAGE_SIZE);
        Ok(HistoryPage { rows, more })
    }

    /// Deletes everything, including the permanent "first seen" list. Connections that are
    /// still open are recorded again, as new ones.
    pub fn delete_everything(&mut self) -> Result<(), HistoryError> {
        let transaction = self.database.transaction()?;
        transaction.execute_batch(
            "DELETE FROM connections; DELETE FROM scripts; DELETE FROM apps; DELETE FROM first_seen;",
        )?;
        transaction.commit()?;
        self.open.clear();
        // Shrink the file, then empty the write-ahead log, which can still hold the old rows.
        self.database.execute_batch("VACUUM;")?;
        self.database
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }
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
    transaction.pragma_update(None, "user_version", VERSION)?;
    transaction.commit()?;
    Ok(())
}

/// Connections that were open when Mukhbir last closed. Some may still be.
fn still_open(database: &Connection) -> Result<HashMap<Identity, OpenRow>, HistoryError> {
    let mut query = database.prepare(
        "SELECT pid, process_started, local_address, remote_ip, remote_port, id, last_seen
         FROM connections WHERE ended IS NULL",
    )?;
    let rows = query.query_map([], |row| {
        let identity = Identity {
            pid: row.get(0)?,
            process_started: row.get(1)?,
            local: row.get(2)?,
            remote_ip: row.get(3)?,
            remote_port: row.get(4)?,
        };
        let open = OpenRow {
            id: row.get(5)?,
            last_seen: row.get(6)?,
        };
        Ok((identity, open))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn insert(
    transaction: &Transaction,
    identity: &Identity,
    observed: &Observed,
    now: i64,
) -> Result<i64, HistoryError> {
    let mut app_id = None;
    let mut script_id = None;
    let mut services = "[]".to_string();
    let mut script_status = Script::NotAHost.status();
    if let Some(process) = &observed.process {
        let app: i64 = save_app(transaction, process, now)?;
        app_id = Some(app);
        script_id = save_script(transaction, process, app, now)?;
        services = serde_json::to_string(&process.services).expect("text always converts to JSON");
        script_status = process.script.status();
    }
    see(transaction, "ip", &identity.remote_ip, now)?;
    if let Some((domain, _)) = &observed.domain {
        see(transaction, "domain", &domain.to_lowercase(), now)?;
    }
    let location = &observed.location;
    transaction
        .prepare_cached(
            "INSERT INTO connections (
                app_id, script_id, script_status, services, pid, process_started, protocol,
                local_address, remote_ip, remote_port, domain, domain_source, country_code,
                country, owner, asn, started, last_seen, source
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?17, ?18)",
        )?
        .execute(params![
            app_id,
            script_id,
            script_status,
            services,
            identity.pid,
            identity.process_started,
            PROTOCOL,
            identity.local,
            identity.remote_ip,
            identity.remote_port,
            observed.domain.as_ref().map(|(name, _)| name),
            observed.domain.as_ref().map(|(_, source)| source),
            location.country_code,
            location.country,
            location.owner,
            location.asn,
            now,
            SOURCE,
        ])?;
    Ok(transaction.last_insert_rowid())
}

fn save_app(
    transaction: &Transaction,
    process: &ProcessInfo,
    now: i64,
) -> Result<i64, HistoryError> {
    let key = app_key(process);
    see(transaction, "app", &key, now)?;
    // An update can move the app to a new version folder, so keep the latest path.
    Ok(transaction
        .prepare_cached(
            "INSERT INTO apps (key, name, path) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET name = excluded.name, path = excluded.path
             RETURNING id",
        )?
        .query_row(params![key, process.name, process.path], |row| row.get(0))?)
}

fn save_script(
    transaction: &Transaction,
    process: &ProcessInfo,
    app_id: i64,
    now: i64,
) -> Result<Option<i64>, HistoryError> {
    let (Some(key), Script::Identified { path, package }) = (script_key(process), &process.script)
    else {
        return Ok(None);
    };
    see(transaction, "script", &key, now)?;
    Ok(transaction
        .prepare_cached(
            "INSERT INTO scripts (key, app_id, path, package) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (key) DO UPDATE SET path = excluded.path
             RETURNING id",
        )?
        .query_row(params![key, app_id, path, package], |row| row.get(0))
        .optional()?)
}

/// Remembers the first time only.
fn see(transaction: &Transaction, kind: &str, key: &str, now: i64) -> Result<(), HistoryError> {
    transaction
        .prepare_cached(
            "INSERT INTO first_seen (kind, key, first_seen, source) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (kind, key) DO NOTHING",
        )?
        .execute(params![kind, key, now, SOURCE])?;
    Ok(())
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
