//! Windows: connections from IP Helper, and app details from the process and service lists.
//! None of it needs admin rights. What Windows hides from us is marked as hidden.

mod details;
mod firewall;
mod processes;
mod record;
mod scripts;
mod services;
mod signature;
mod table;
mod tcp_table;
mod udp_table;

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use mukhbir_core::{ProcessInfo, Script, Signature, Snapshot};

use crate::{Capture, CaptureError, Signatures};

pub use firewall::WindowsFirewall;
pub use record::{WindowsRecorder, ran_self_test};

pub struct WindowsSignatures;

impl Signatures for WindowsSignatures {
    fn read(&self, path: &str) -> Signature {
        signature::read(path)
    }
}

#[derive(Default)]
pub struct WindowsCapture {
    /// A script can't change while its process runs, so each command line is read only once.
    /// The start time is part of the key, because Windows reuses process IDs.
    scripts: HashMap<(u32, i64), Script>,
}

impl Capture for WindowsCapture {
    fn snapshot(&mut self) -> Result<Snapshot, CaptureError> {
        // Taken first, so that a process that starts while we read counts as too new.
        let read_at = now_ms();
        let connections = tcp_table::connections()?;
        let listeners = udp_table::listeners()?;

        let owners: HashSet<u32> = connections
            .iter()
            .filter(|connection| connection.leaves_this_computer())
            .map(|connection| connection.pid)
            .chain(listeners.iter().map(|listener| listener.pid))
            .collect();
        let names = processes::names()?;
        let mut services = services::by_process();
        let mut processes = HashMap::new();
        for pid in owners {
            let Some(name) = names.get(&pid) else {
                continue; // It has already ended.
            };
            let services = services.remove(&pid).unwrap_or_default();
            if let Some(info) = self.describe(pid, name, services, read_at) {
                processes.insert(pid, info);
            }
        }
        // Forget processes that are gone.
        self.scripts.retain(|(pid, started), _| {
            processes
                .get(pid)
                .is_some_and(|info| info.started == Some(*started))
        });
        Ok(Snapshot {
            connections,
            listeners,
            processes,
        })
    }
}

impl WindowsCapture {
    fn describe(
        &mut self,
        pid: u32,
        name: &str,
        services: Vec<String>,
        read_at: i64,
    ) -> Option<ProcessInfo> {
        let Some(details) = details::read(pid) else {
            let path = details::path_without_access(pid);
            let name = file_name(path.as_deref(), name);
            let is_host = mukhbir_core::ScriptHost::from_name(&name).is_some();
            return Some(ProcessInfo {
                name,
                path,
                services,
                script: if is_host {
                    Script::NeedsAdmin
                } else {
                    Script::NotAHost
                },
                ..Default::default()
            });
        };
        if is_reused(details.started, read_at, now_ms()) {
            return None;
        }
        let name = file_name(details.path.as_deref(), name);
        let known = (pid, details.started);
        let script = match self.scripts.get(&known) {
            Some(script) => script.clone(),
            None => match scripts::identify(&name, pid, details.started) {
                Some(script) => self.scripts.entry(known).or_insert(script).clone(),
                // Not remembered, so we try again next time.
                None => Script::NeedsAdmin,
            },
        };
        Some(ProcessInfo {
            name,
            path: details.path,
            started: Some(details.started),
            services,
            script,
        })
    }
}

/// Taken from the path when we can, so that both always describe the same process.
fn file_name(path: Option<&str>, name: &str) -> String {
    let file = path.and_then(|path| path.rsplit('\\').next());
    file.unwrap_or(name).to_string()
}

/// Windows reuses process IDs. A process that started after we read the connections can't be
/// the one that owned them, so its name would be wrong.
fn is_reused(started: i64, connections_read_at: i64, now: i64) -> bool {
    // A start time in the future only means that someone set the clock back.
    connections_read_at < started && started <= now
}

fn now_ms() -> i64 {
    let since_1970 = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    since_1970.as_millis() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_started_later_never_lends_its_name() {
        let own_pid = std::process::id();
        let mut capture = WindowsCapture::default();
        let mut describe = |read_at| capture.describe(own_pid, "old.exe", vec![], read_at);
        assert!(describe(now_ms()).is_some());
        // As if the connections were read long before this process existed.
        assert_eq!(describe(1000), None);
    }

    #[test]
    fn the_name_always_belongs_to_the_path() {
        assert_eq!(file_name(Some(r"C:\Demo\new.exe"), "old.exe"), "new.exe");
        assert_eq!(file_name(None, "old.exe"), "old.exe");
    }

    #[test]
    fn setting_the_clock_back_does_not_hide_running_apps() {
        assert!(!is_reused(9000, 1000, 1001));
        assert!(is_reused(1001, 1000, 1001));
        assert!(!is_reused(999, 1000, 1001));
    }
}
