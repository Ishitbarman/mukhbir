//! Decides what deserves an alert, and when Windows should show it.
//!
//! An alert is saved together with the "first seen" record that caused it. If Mukhbir stops
//! halfway, both are saved or neither is, so nothing becomes known without an alert.

use std::collections::{BTreeMap, HashSet};

use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;

use super::{DAY_MS, History, HistoryError, KEEP_DAYS};
use crate::identity::app_key;
use crate::signature::{Change, change};
use crate::wording::{Facts, Kind, alert, several_apps, several_scripts};
use crate::{Observed, Signature, safe_label, safe_path};

/// Waits this long for more of the same, so that five new apps make one notification.
const GATHER_MS: i64 = 5 * 1000;
/// After a notification about new apps, the next one waits at least this long.
const APP_PAUSE_MS: i64 = 60 * 1000;
/// The same for the scripts of one program.
const SCRIPT_PAUSE_MS: i64 = 3 * 60 * 1000;
const HOUR_MS: i64 = 60 * 60 * 1000;
const MOST_ALERTS: usize = 500;
const MOST_CHECKED: usize = 10_000;

/// Set once alerts have begun. "Delete everything" removes it, which starts a new baseline.
pub(super) const BEGAN: &str = "alertsBegan";

/// Text for one Windows notification.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notice {
    pub title: String,
    pub text: String,
}

/// A program file whose signature should be read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SignatureRequest {
    app_key: String,
    pub path: String,
    /// Answers from before "Delete everything" must not come back.
    round: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertRow {
    pub id: i64,
    pub kind: &'static str,
    pub title: String,
    pub text: String,
    pub app_id: Option<i64>,
    pub path: Option<String>,
    pub muted: bool,
    pub created: i64,
}

/// An app that no longer causes a "new app" alert.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownApp {
    pub id: i64,
    pub name: String,
    /// `None` when Windows hides it. Such an app never counts as known.
    pub path: Option<String>,
    pub signature: String,
    pub publisher: Option<String>,
    /// The newest attempt to read the file failed.
    pub check_failed: bool,
    pub scripts: Vec<String>,
    pub muted: bool,
    pub baseline: bool,
    pub first_seen: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Alerts {
    /// The newest first, without dismissed ones.
    pub alerts: Vec<AlertRow>,
    pub known: Vec<KnownApp>,
}

/// One look at the connections.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub now: i64,
    /// What is online at the first look counts as known.
    pub baseline: bool,
}

#[derive(Default)]
struct NewAlert<'a> {
    app_key: &'a str,
    script_key: Option<&'a str>,
    old_publisher: Option<&'a str>,
    new_publisher: Option<&'a str>,
    /// Shows it in Mukhbir only.
    quiet: bool,
}

fn add(
    transaction: &Transaction,
    kind: Kind,
    alert: NewAlert,
    now: i64,
) -> Result<(), HistoryError> {
    transaction
        .prepare_cached(
            "INSERT INTO alerts (kind, app_key, script_key, old_publisher, new_publisher, created, quiet)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )?
        .execute(params![
            kind.name(),
            alert.app_key,
            alert.script_key,
            alert.old_publisher,
            alert.new_publisher,
            now,
            alert.quiet,
        ])?;
    Ok(())
}

/// Called when an app is saved for the first time.
pub(super) fn new_app(
    transaction: &Transaction,
    key: &str,
    look: Look,
) -> Result<(), HistoryError> {
    // A bare name proves nothing, because any program can use it.
    if look.baseline || !key.starts_with("path:") {
        return Ok(());
    }
    let alert = NewAlert {
        app_key: key,
        ..Default::default()
    };
    add(transaction, Kind::NewApp, alert, look.now)
}

/// Called when a script is saved for the first time.
pub(super) fn new_script(
    transaction: &Transaction,
    app_key: &str,
    script_key: &str,
    app_is_new: bool,
    look: Look,
) -> Result<(), HistoryError> {
    if look.baseline {
        return Ok(());
    }
    let alert = NewAlert {
        app_key,
        script_key: Some(script_key),
        // One notification is enough for a new program and its script.
        quiet: app_is_new || is_muted(transaction, app_key)?,
        ..Default::default()
    };
    add(transaction, Kind::NewScript, alert, look.now)
}

/// Called for each new connection of a program that runs code we can't name. Such code can't be
/// told apart, so it never becomes known. Instead, each program gets one alert an hour.
pub(super) fn unidentified_script(
    transaction: &Transaction,
    app_key: &str,
    connection_id: i64,
    process: (u32, i64),
    app_is_new: bool,
    look: Look,
) -> Result<(), HistoryError> {
    let (pid, started) = process;
    if look.baseline || started == 0 {
        return Ok(());
    }
    let is_known_process: bool = transaction
        .prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM connections WHERE pid = ?1 AND process_started = ?2
                AND script_status = 'notIdentified' AND id <> ?3)",
        )?
        .query_row(params![pid, started, connection_id], |row| row.get(0))?;
    if is_known_process {
        return Ok(());
    }
    let counted = transaction
        .prepare_cached(
            "UPDATE alerts SET count = count + 1
             WHERE kind = ?1 AND app_key = ?2 AND abs(?3 - created) < ?4",
        )?
        .execute(params![
            Kind::UnidentifiedScript.name(),
            app_key,
            look.now,
            HOUR_MS
        ])?;
    if counted > 0 {
        return Ok(());
    }
    let alert = NewAlert {
        app_key,
        quiet: app_is_new || is_muted(transaction, app_key)?,
        ..Default::default()
    };
    add(transaction, Kind::UnidentifiedScript, alert, look.now)
}

fn is_muted(transaction: &Transaction, app_key: &str) -> Result<bool, HistoryError> {
    Ok(transaction
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM muted WHERE app_key = ?1)")?
        .query_row([app_key], |row| row.get(0))?)
}

pub(super) fn clean_up(transaction: &Transaction, now: i64) -> Result<usize, HistoryError> {
    Ok(transaction.execute(
        "DELETE FROM alerts WHERE dismissed IS NOT NULL AND created < ?1",
        [now - KEEP_DAYS * DAY_MS],
    )?)
}

/// An alert that is waiting for its notification.
struct Waiting {
    id: i64,
    kind: Kind,
    app_key: String,
    created: i64,
    facts: Facts,
}

const FACTS: &str = "
    SELECT l.id, l.kind, l.app_key, l.created, l.count, l.old_publisher, l.new_publisher,
           a.id AS app_id, a.name AS app_name, a.path AS app_path,
           s.path AS script_path, s.package, g.state, g.last_publisher,
           EXISTS (SELECT 1 FROM muted m WHERE m.app_key = l.app_key) AS muted
    FROM alerts l
    LEFT JOIN apps a ON a.key = l.app_key
    LEFT JOIN scripts s ON s.key = l.script_key
    LEFT JOIN signatures g ON g.app_key = l.app_key";

fn facts(row: &rusqlite::Row) -> rusqlite::Result<Facts> {
    let text = |column: &str| -> rusqlite::Result<String> {
        let text: Option<String> = row.get(column)?;
        Ok(safe_label(text.as_deref().unwrap_or("unknown")))
    };
    let script: Option<String> = row.get("script_path")?;
    let new_publisher: Option<String> = row.get("new_publisher")?;
    Ok(Facts {
        app: text("app_name")?,
        script: script_name(script.as_deref(), row.get("package")?),
        signature: text("state")?,
        publisher: match new_publisher {
            Some(name) => safe_label(&name),
            None => text("last_publisher")?,
        },
        old_publisher: text("old_publisher")?,
        count: row.get("count")?,
    })
}

fn script_name(path: Option<&str>, package: Option<String>) -> String {
    let file = path.and_then(|path| path.rsplit(['\\', '/']).next());
    safe_label(package.as_deref().or(file).unwrap_or("unknown"))
}

impl History {
    /// The program files whose signature we need. Asks again whenever a program starts, because
    /// its file can have been replaced since.
    pub fn signatures_to_check(
        &mut self,
        observed: &[Observed],
    ) -> Result<Vec<SignatureRequest>, HistoryError> {
        let mut requests = Vec::new();
        if !std::mem::replace(&mut self.asked_for_known, true) {
            let mut query = self.database.prepare(
                "SELECT key, path FROM apps WHERE path IS NOT NULL
                 AND key NOT IN (SELECT app_key FROM signatures WHERE state <> 'notChecked')",
            )?;
            for row in query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
                let (app_key, path) = row?;
                requests.push(self.request(app_key, path));
            }
        }
        let mut running = HashSet::new();
        for item in observed {
            let Some(process) = &item.process else {
                continue;
            };
            let Some(path) = &process.path else {
                continue;
            };
            let started = process.started.unwrap_or(0);
            let id = (item.connection.pid, started, path.clone());
            let is_new = !self.checked.contains(&id) && running.insert(id);
            // Ten copies that start together need only one check.
            if is_new && !requests.iter().any(|request| request.path == *path) {
                requests.push(self.request(app_key(process), path.clone()));
            }
        }
        // Without a start time, a later process with the same ID would look the same.
        let still_here = |(pid, started, path): &(u32, i64, String)| {
            *started != 0
                || observed.iter().any(|item| {
                    let process = item.process.as_ref();
                    item.connection.pid == *pid
                        && process.is_some_and(|process| process.path.as_ref() == Some(path))
                })
        };
        self.checked.retain(still_here);
        if self.checked.len() > MOST_CHECKED {
            self.checked.clear(); // Only costs reading some files once more.
        }
        self.checked.extend(running);
        Ok(requests)
    }

    fn request(&self, app_key: String, path: String) -> SignatureRequest {
        SignatureRequest {
            app_key,
            path,
            round: self.round,
        }
    }

    /// Saves who signed an app, and adds an alert when that has changed.
    pub fn save_signature(
        &mut self,
        request: &SignatureRequest,
        signature: &Signature,
        now: i64,
    ) -> Result<(), HistoryError> {
        if request.round != self.round {
            return Ok(());
        }
        let transaction = self.database.transaction()?;
        let key = &request.app_key;
        let old: Option<(String, Option<String>)> = transaction
            .query_row(
                "SELECT state, last_publisher FROM signatures WHERE app_key = ?1",
                [key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match &old {
            Some(_) if *signature == Signature::NotChecked => {
                transaction.execute(
                    "UPDATE signatures SET last_failed = 1, checked = ?1 WHERE app_key = ?2",
                    params![now, key],
                )?;
            }
            _ => {
                transaction.execute(
                    "INSERT INTO signatures (app_key, state, last_publisher, last_failed, checked)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT (app_key) DO UPDATE SET
                        state = excluded.state,
                        last_publisher = coalesce(excluded.last_publisher, last_publisher),
                        last_failed = excluded.last_failed, checked = excluded.checked",
                    params![
                        key,
                        signature.state(),
                        signature.publisher(),
                        *signature == Signature::NotChecked,
                        now
                    ],
                )?;
            }
        }
        // The first good answer is where we start from, so it's saved without an alert.
        if let Some((state, last_publisher)) = old.filter(|(state, _)| state != "notChecked")
            && let Some(change) = change(&state, last_publisher.as_deref(), signature)
        {
            let kind = match change {
                Change::PublisherChanged => Kind::PublisherChanged,
                Change::SignatureLost => Kind::SignatureLost,
                Change::SignatureInvalid => Kind::SignatureInvalid,
                Change::NowSigned => Kind::NowSigned,
            };
            let alert = NewAlert {
                app_key: key,
                old_publisher: last_publisher.as_deref(),
                new_publisher: signature.publisher(),
                ..Default::default()
            };
            add(&transaction, kind, alert, now)?;
        }
        transaction.commit()?;
        Ok(())
    }

    /// The notifications that Windows should show now. Each alert is returned only once, even
    /// after a restart.
    pub fn take_notices(&mut self, now: i64) -> Result<Vec<Notice>, HistoryError> {
        let waiting = self.waiting()?;
        if waiting.is_empty() {
            return Ok(Vec::new());
        }
        let mut groups: BTreeMap<String, Vec<Waiting>> = BTreeMap::new();
        for alert in waiting {
            let group = match alert.kind {
                Kind::NewApp => "apps".to_string(),
                Kind::NewScript | Kind::UnidentifiedScript => format!("scripts {}", alert.app_key),
                // Never combined, because each of these could be serious.
                _ => format!("signature {}", alert.id),
            };
            groups.entry(group).or_default().push(alert);
        }
        let transaction = self.database.transaction()?;
        let mut notices = Vec::new();
        for alerts in groups.into_values() {
            let first = &alerts[0];
            // `abs`, so that setting the clock back can't hold alerts up for long.
            if (now - first.created).abs() < GATHER_MS {
                continue;
            }
            let (kinds, app_key, pause) = match first.kind {
                Kind::NewApp => ([Kind::NewApp; 2], None, APP_PAUSE_MS),
                Kind::NewScript | Kind::UnidentifiedScript => (
                    [Kind::NewScript, Kind::UnidentifiedScript],
                    Some(&first.app_key),
                    SCRIPT_PAUSE_MS,
                ),
                _ => ([first.kind; 2], None, 0),
            };
            let last: Option<i64> = transaction.query_row(
                "SELECT max(notified) FROM alerts
                 WHERE kind IN (?1, ?2) AND (?3 IS NULL OR app_key = ?3)",
                params![kinds[0].name(), kinds[1].name(), app_key],
                |row| row.get(0),
            )?;
            if last.is_some_and(|last| (now - last).abs() < pause) {
                continue;
            }
            for alert in &alerts {
                transaction.execute(
                    "UPDATE alerts SET notified = ?1 WHERE id = ?2",
                    params![now, alert.id],
                )?;
            }
            let (title, text) = describe(&alerts);
            notices.push(Notice { title, text });
        }
        transaction.commit()?;
        Ok(notices)
    }

    fn waiting(&self) -> Result<Vec<Waiting>, HistoryError> {
        let mut query = self.database.prepare_cached(&format!(
            "{FACTS} WHERE l.notified IS NULL AND NOT l.quiet AND l.dismissed IS NULL ORDER BY l.created, l.id"
        ))?;
        let rows = query.query_map([], |row| {
            let kind: String = row.get("kind")?;
            Ok(Kind::from_name(&kind).map(|kind| {
                (
                    kind,
                    row.get("id"),
                    row.get("app_key"),
                    row.get("created"),
                    facts(row),
                )
            }))
        })?;
        let mut waiting = Vec::new();
        for row in rows {
            if let Some((kind, id, app_key, created, facts)) = row? {
                waiting.push(Waiting {
                    id: id?,
                    kind,
                    app_key: app_key?,
                    created: created?,
                    facts: facts?,
                });
            }
        }
        Ok(waiting)
    }

    pub fn alerts(&self) -> Result<Alerts, HistoryError> {
        let mut query = self.database.prepare_cached(&format!(
            "{FACTS} WHERE l.dismissed IS NULL ORDER BY l.created DESC, l.id DESC LIMIT ?1"
        ))?;
        let rows = query.query_map([MOST_ALERTS as i64], |row| {
            let kind: String = row.get("kind")?;
            let Some(kind) = Kind::from_name(&kind) else {
                return Ok(None);
            };
            let (title, text) = alert(kind, &facts(row)?);
            // A script alert is about the script, so that is the file to look at.
            let path: Option<String> = row.get("script_path")?;
            let path = path.map_or_else(|| row.get("app_path"), |path| Ok(Some(path)))?;
            Ok(Some(AlertRow {
                id: row.get("id")?,
                kind: kind.name(),
                title,
                text,
                app_id: row.get("app_id")?,
                path: path.as_deref().map(safe_path),
                muted: row.get("muted")?,
                created: row.get("created")?,
            }))
        })?;
        let alerts = rows
            .filter_map(Result::transpose)
            .collect::<Result<_, _>>()?;
        Ok(Alerts {
            alerts,
            known: self.known_apps()?,
        })
    }

    fn known_apps(&self) -> Result<Vec<KnownApp>, HistoryError> {
        let mut scripts: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        let mut query = self
            .database
            .prepare_cached("SELECT app_id, path, package FROM scripts ORDER BY path")?;
        let rows = query.query_map([], |row| {
            let path: String = row.get(1)?;
            Ok((row.get(0)?, script_name(Some(&path), row.get(2)?), path))
        })?;
        for row in rows {
            let (app, name, path) = row?;
            let script = format!("{name} ({})", safe_path(&path));
            scripts.entry(app).or_default().push(script);
        }
        let mut query = self.database.prepare_cached(
            "SELECT a.id, a.name, a.path, g.state, g.last_publisher, g.last_failed, f.baseline,
                    f.first_seen, EXISTS (SELECT 1 FROM muted m WHERE m.app_key = a.key) AS muted
             FROM apps a
             LEFT JOIN signatures g ON g.app_key = a.key
             LEFT JOIN first_seen f ON f.kind = 'app' AND f.key = a.key
             ORDER BY a.name COLLATE NOCASE, a.id",
        )?;
        let rows = query.query_map([], |row| {
            let id = row.get("id")?;
            let [name, path, state, publisher] = ["name", "path", "state", "last_publisher"]
                .map(|column| row.get::<_, Option<String>>(column));
            let state = state?.unwrap_or_else(|| Signature::NotChecked.state().into());
            Ok(KnownApp {
                id,
                name: safe_label(name?.as_deref().unwrap_or_default()),
                path: path?.as_deref().map(safe_path),
                publisher: publisher?
                    .filter(|_| state == "signed")
                    .as_deref()
                    .map(safe_label),
                signature: state,
                check_failed: row.get::<_, Option<bool>>("last_failed")?.unwrap_or(false),
                scripts: scripts.remove(&id).unwrap_or_default(),
                muted: row.get("muted")?,
                baseline: row.get::<_, Option<bool>>("baseline")?.unwrap_or(false),
                first_seen: row.get("first_seen")?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// How many alerts are waiting to be dismissed.
    pub fn alert_count(&self) -> Result<i64, HistoryError> {
        Ok(self
            .database
            .prepare_cached("SELECT count(*) FROM alerts WHERE dismissed IS NULL")?
            .query_row([], |row| row.get(0))?)
    }

    /// Dismisses one alert, or with `None` all alerts up to `now`.
    pub fn dismiss(&self, id: Option<i64>, now: i64) -> Result<(), HistoryError> {
        self.database.execute(
            "UPDATE alerts SET dismissed = ?1 WHERE dismissed IS NULL AND (?2 IS NULL OR id = ?2)",
            params![now, id],
        )?;
        Ok(())
    }

    /// Stops or allows notifications about an app's scripts. Changes in who made the app are
    /// always shown.
    pub fn set_muted(&self, app_id: i64, muted: bool) -> Result<(), HistoryError> {
        let change = if muted {
            "INSERT OR IGNORE INTO muted (app_key) SELECT key FROM apps WHERE id = ?1"
        } else {
            "DELETE FROM muted WHERE app_key = (SELECT key FROM apps WHERE id = ?1)"
        };
        self.database.execute(change, [app_id])?;
        if muted {
            // Also those that are still waiting for their notification.
            self.database.execute(
                "UPDATE alerts SET quiet = 1 WHERE kind IN (?1, ?2) AND notified IS NULL
                 AND app_key = (SELECT key FROM apps WHERE id = ?3)",
                params![
                    Kind::NewScript.name(),
                    Kind::UnidentifiedScript.name(),
                    app_id
                ],
            )?;
        }
        Ok(())
    }

    /// True the first time it's called with this name.
    pub fn first_time(&self, name: &str) -> Result<bool, HistoryError> {
        let added = self.database.execute(
            "INSERT INTO settings (key, value) VALUES (?1, 'true') ON CONFLICT DO NOTHING",
            [name],
        )?;
        Ok(added > 0)
    }
}

fn describe(alerts: &[Waiting]) -> (String, String) {
    let first = &alerts[0];
    if alerts.len() == 1 {
        return alert(first.kind, &first.facts);
    }
    let names = |name: fn(&Waiting) -> String| alerts.iter().map(name).collect::<Vec<_>>();
    if first.kind == Kind::NewApp {
        return several_apps(&names(|alert| alert.facts.app.clone()));
    }
    let names = names(|alert| match alert.kind {
        Kind::UnidentifiedScript => "one that can't be identified".into(),
        _ => alert.facts.script.clone(),
    });
    several_scripts(&first.facts.app, &names)
}

#[cfg(test)]
mod tests;
