//! Windows: connections from IP Helper, and app details from the process and service lists.
//! None of it needs admin rights. What Windows hides from us is marked as hidden.

mod details;
mod processes;
mod scripts;
mod services;
mod table;
mod tcp_table;
mod udp_table;

use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use mukhbir_core::{ProcessInfo, Script, Snapshot};

use crate::{Capture, CaptureError};

#[derive(Default)]
pub struct WindowsCapture {
    /// A script can't change while its process runs, so each command line is read only once.
    /// The start time is part of the key, because Windows reuses process IDs.
    scripts: HashMap<(u32, i64), Script>,
}

impl Capture for WindowsCapture {
    fn snapshot(&mut self) -> Result<Snapshot, CaptureError> {
        let connections = tcp_table::connections()?;
        let listeners = udp_table::listeners()?;
        let read_at = now_ms();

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
            let is_host = mukhbir_core::ScriptHost::from_name(name).is_some();
            return Some(ProcessInfo {
                name: name.to_string(),
                services,
                script: if is_host {
                    Script::NeedsAdmin
                } else {
                    Script::NotAHost
                },
                ..Default::default()
            });
        };
        if is_reused(details.started, read_at) {
            return None;
        }
        // Taken from the path when we can, so that both always describe the same process.
        let name = match details
            .path
            .as_deref()
            .and_then(|path| path.rsplit('\\').next())
        {
            Some(file) => file.to_string(),
            None => name.to_string(),
        };
        let script = self
            .scripts
            .entry((pid, details.started))
            .or_insert_with(|| scripts::identify(&name, pid, details.started))
            .clone();
        Some(ProcessInfo {
            name,
            path: details.path,
            started: Some(details.started),
            services,
            script,
        })
    }
}

/// Windows reuses process IDs. A process that started after we read the connections can't be
/// the one that owned them, so its name would be wrong.
fn is_reused(started: i64, connections_read_at: i64) -> bool {
    started > connections_read_at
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
}
