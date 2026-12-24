//! Turns what the operating system reported into the rows on screen.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use serde::Serialize;

use crate::connection::is_home_network;
use crate::{
    Location, Locations, ProcessInfo, Script, Snapshot, TcpConnection, TcpState, safe_label,
    safe_path,
};

/// One open connection with everything we know about it.
#[derive(Clone, Debug)]
pub struct Observed {
    pub connection: TcpConnection,
    /// `None` when the process ended before we could look at it.
    pub process: Option<ProcessInfo>,
    pub location: Location,
    /// The website name and how we know it, such as `dns`. Always `None` until Mukhbir can
    /// record DNS events. It belongs to this one connection, because many websites can share
    /// an address.
    pub domain: Option<(String, String)>,
    /// Another device started it. A block of outgoing connections doesn't cover it.
    pub is_incoming: bool,
}

/// One connection in the live list or the history. Every text in it is safe to show.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionRow {
    /// Stays the same for as long as the connection is open.
    pub id: String,
    /// The most helpful short name, such as "node: vite".
    pub title: String,
    pub app_name: Option<String>,
    pub app_path: Option<String>,
    pub pid: u32,
    pub services: Vec<String>,
    pub script_status: &'static str,
    pub script_path: Option<String>,
    pub script_package: Option<String>,
    pub remote_ip: String,
    pub remote_port: u16,
    pub home_network: bool,
    pub country_code: Option<String>,
    pub country: Option<String>,
    pub owner: Option<String>,
    pub asn: Option<u32>,
    pub domain: Option<String>,
    pub domain_source: Option<String>,
    /// Only in the live list.
    pub state: Option<TcpState>,
    /// Only in the history, in milliseconds since 1970.
    pub started: Option<i64>,
    pub ended: Option<i64>,
}

/// An app that is waiting for UDP data.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenerRow {
    pub id: String,
    pub title: String,
    pub app_path: Option<String>,
    pub pid: u32,
    pub port: u16,
}

impl Script {
    pub(crate) fn status(&self) -> &'static str {
        match self {
            Script::NotAHost => "notAHost",
            Script::Identified { .. } => "identified",
            Script::NotIdentified => "notIdentified",
            Script::NeedsAdmin => "needsAdmin",
        }
    }
}

/// Adds the process and location to every connection that leaves this computer.
pub fn observe(snapshot: &Snapshot, locations: &Locations) -> Vec<Observed> {
    // The process doesn't matter, because a server can hand its connections to another one.
    let listening: HashSet<(IpAddr, u16)> = snapshot
        .connections
        .iter()
        .filter(|connection| connection.state == TcpState::Listen)
        .map(|connection| address(connection.local))
        .collect();
    let is_incoming = |local: SocketAddr| {
        let (ip, port) = address(local);
        // An app that listens on "all addresses" is listed with an empty one. The IPv6 one often
        // covers IPv4 too, and Windows doesn't say when it doesn't.
        listening.contains(&(ip, port))
            || listening.contains(&(Ipv6Addr::UNSPECIFIED.into(), port))
            || (ip.is_ipv4() && listening.contains(&(Ipv4Addr::UNSPECIFIED.into(), port)))
    };
    snapshot
        .connections
        .iter()
        .filter(|connection| connection.leaves_this_computer())
        .map(|connection| Observed {
            connection: connection.clone(),
            process: snapshot.processes.get(&connection.pid).cloned(),
            location: locations.find(connection.remote.ip()),
            domain: None,
            is_incoming: is_incoming(connection.local),
        })
        .collect()
}

fn address(end: SocketAddr) -> (IpAddr, u16) {
    (end.ip().to_canonical(), end.port())
}

pub fn connection_rows(observed: &[Observed]) -> Vec<ConnectionRow> {
    let mut rows: Vec<_> = observed.iter().map(Observed::to_row).collect();
    // Unnamed apps go last. The ID is the final tie-breaker, so rows don't jump around.
    rows.sort_by_cached_key(|row| {
        let no_name = row.app_name.is_none();
        (no_name, row.title.to_lowercase(), row.pid, row.id.clone())
    });
    rows
}

impl Observed {
    pub(crate) fn to_row(&self) -> ConnectionRow {
        let TcpConnection {
            pid,
            local,
            remote,
            state,
        } = &self.connection;
        ConnectionRow {
            id: format!("{pid}|{local}|{remote}"),
            pid: *pid,
            // Shows ::ffff:192.0.2.1 as plain 192.0.2.1.
            remote_ip: remote.ip().to_canonical().to_string(),
            remote_port: remote.port(),
            home_network: is_home_network(remote.ip()),
            state: Some(*state),
            ..described(self.process.as_ref(), &self.location, self.domain.as_ref())
        }
    }
}

/// The parts of a row that the live list and the history share.
pub(crate) fn described(
    process: Option<&ProcessInfo>,
    location: &Location,
    domain: Option<&(String, String)>,
) -> ConnectionRow {
    let label = |text: &Option<String>| text.as_deref().map(safe_label);
    let mut row = ConnectionRow {
        title: title(process),
        script_status: Script::NotAHost.status(),
        country_code: label(&location.country_code),
        country: label(&location.country),
        owner: label(&location.owner),
        asn: location.asn,
        domain: domain.map(|(name, _)| safe_label(name)),
        domain_source: domain.map(|(_, source)| safe_label(source)),
        ..Default::default()
    };
    if let Some(process) = process {
        row.app_name = Some(safe_label(&process.name));
        row.app_path = process.path.as_deref().map(safe_path);
        row.services = process
            .services
            .iter()
            .map(|name| safe_label(name))
            .collect();
        row.script_status = process.script.status();
        if let Script::Identified { path, package } = &process.script {
            row.script_path = Some(safe_path(path));
            row.script_package = label(package);
        }
    }
    row
}

fn title(process: Option<&ProcessInfo>) -> String {
    let Some(process) = process else {
        return "Process has ended".into();
    };
    let name = process.name.as_str();
    let without_exe = name.strip_suffix(".exe").unwrap_or(name);
    let title = match &process.script {
        Script::Identified { path, package } => {
            let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
            format!("{without_exe}: {}", package.as_deref().unwrap_or(file))
        }
        Script::NotIdentified => format!("{without_exe}: script not identified"),
        Script::NeedsAdmin => format!("{without_exe}: script needs admin to see"),
        // Dozens of these run at once, and only the service tells them apart.
        Script::NotAHost
            if name.eq_ignore_ascii_case("svchost.exe") && !process.services.is_empty() =>
        {
            format!("{} (svchost)", process.services.join(", "))
        }
        Script::NotAHost => name.to_string(),
    };
    safe_label(&title)
}

pub fn listener_rows(snapshot: &Snapshot) -> Vec<ListenerRow> {
    let mut rows: Vec<_> = snapshot
        .listeners
        .iter()
        .filter(|listener| !listener.local.ip().to_canonical().is_loopback())
        .map(|listener| {
            let process = snapshot.processes.get(&listener.pid);
            ListenerRow {
                id: format!("{}|{}", listener.pid, listener.local.port()),
                title: title(process),
                app_path: process.and_then(|info| info.path.as_deref()).map(safe_path),
                pid: listener.pid,
                port: listener.local.port(),
            }
        })
        .collect();
    rows.sort_by_cached_key(|row| (row.title.to_lowercase(), row.pid, row.port));
    // An app often opens the same port once for IPv4, once for IPv6 and once per network.
    rows.dedup_by(|a, b| a.id == b.id);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::UdpListener;

    fn process(name: &str) -> ProcessInfo {
        ProcessInfo {
            name: name.into(),
            ..Default::default()
        }
    }

    fn connection(pid: u32, remote: &str) -> TcpConnection {
        TcpConnection {
            pid,
            local: "192.0.2.10:50000".parse().unwrap(),
            remote: remote.parse().unwrap(),
            state: TcpState::Established,
        }
    }

    fn rows(connections: &[TcpConnection], processes: &[(u32, ProcessInfo)]) -> Vec<ConnectionRow> {
        let snapshot = Snapshot {
            connections: connections.to_vec(),
            processes: processes.iter().cloned().collect(),
            ..Default::default()
        };
        connection_rows(&observe(&snapshot, &Locations::default()))
    }

    #[test]
    fn shows_app_name_pid_ip_and_port() {
        let list = rows(
            &[connection(7, "203.0.113.5:443")],
            &[(7, process("demo.exe"))],
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].app_name.as_deref(), Some("demo.exe"));
        assert_eq!(list[0].title, "demo.exe");
        assert_eq!(list[0].pid, 7);
        assert_eq!(list[0].remote_ip, "203.0.113.5");
        assert_eq!(list[0].remote_port, 443);
        assert_eq!(list[0].domain, None);
    }

    #[test]
    fn a_connection_to_a_port_that_an_app_listens_on_is_incoming() {
        let mut server = connection(7, "0.0.0.0:0");
        server.state = TcpState::Listen;
        let mut visitor = connection(8, "203.0.113.5:50000");
        visitor.local.set_port(8080);
        for (listens_on, is_incoming) in [
            ("0.0.0.0:8080", true),
            ("[::]:8080", true),
            (&*visitor.local.to_string(), true),
            ("127.0.0.1:8080", false),
            ("0.0.0.0:8081", false),
        ] {
            server.local = listens_on.parse().unwrap();
            let snapshot = Snapshot {
                connections: vec![server.clone(), visitor.clone()],
                ..Default::default()
            };
            let observed = observe(&snapshot, &Locations::default());
            assert_eq!(observed[0].is_incoming, is_incoming, "{listens_on}");
        }
    }

    #[test]
    fn keeps_a_connection_whose_process_has_gone() {
        let list = rows(&[connection(9, "203.0.113.5:443")], &[]);
        assert_eq!(list[0].app_name, None);
        assert_eq!(list[0].title, "Process has ended");
    }

    #[test]
    fn sorts_by_name_ignoring_case_with_unnamed_last() {
        let open = |pid| connection(pid, "203.0.113.5:443");
        let list = rows(
            &[open(1), open(2), open(3), open(4)],
            &[
                (2, process("Zed.exe")),
                (3, process("alpha.exe")),
                (4, process("Beta.exe")),
            ],
        );
        let pids: Vec<_> = list.iter().map(|row| row.pid).collect();
        assert_eq!(pids, [3, 4, 2, 1]);
    }

    #[test]
    fn shows_mapped_ipv4_addresses_normally() {
        let list = rows(&[connection(1, "[::ffff:192.0.2.1]:443")], &[]);
        assert_eq!(list[0].remote_ip, "192.0.2.1");
    }

    #[test]
    fn gives_every_connection_its_own_id() {
        let first = connection(1, "203.0.113.5:443");
        let mut second = first.clone();
        second.local = "192.0.2.10:50001".parse().unwrap();
        let list = rows(&[first, second], &[]);
        assert_ne!(list[0].id, list[1].id);
    }

    #[test]
    fn cleans_every_name_that_a_program_can_choose() {
        let hostile = "a\u{202E}b";
        let info = ProcessInfo {
            name: hostile.into(),
            path: Some(hostile.into()),
            services: vec![hostile.into()],
            script: Script::Identified {
                path: hostile.into(),
                package: Some(hostile.into()),
            },
            started: None,
        };
        let list = rows(&[connection(1, "203.0.113.5:443")], &[(1, info)]);
        assert_eq!(list[0].script_package.as_deref(), Some("a[U+202E]b"));
        assert!(!serde_json::to_string(&list).unwrap().contains('\u{202E}'));
    }

    #[test]
    fn titles_say_what_is_really_running() {
        let with = |name: &str, script| ProcessInfo {
            script,
            ..process(name)
        };
        let script = |package: Option<&str>| Script::Identified {
            path: r"C:\work\a.js".into(),
            package: package.map(Into::into),
        };
        let mut service = process("svchost.exe");
        service.services = vec!["Example Service".into()];

        assert_eq!(
            title(Some(&with("node.exe", script(Some("vite"))))),
            "node: vite"
        );
        assert_eq!(title(Some(&with("node.exe", script(None)))), "node: a.js");
        assert_eq!(
            title(Some(&with("node.exe", Script::NotIdentified))),
            "node: script not identified"
        );
        assert_eq!(
            title(Some(&with("node.exe", Script::NeedsAdmin))),
            "node: script needs admin to see"
        );
        assert_eq!(title(Some(&service)), "Example Service (svchost)");
        assert_eq!(title(Some(&process("svchost.exe"))), "svchost.exe");
    }

    #[test]
    fn lists_each_udp_port_once_and_hides_local_ones() {
        let listener = |pid, local: &str| UdpListener {
            pid,
            local: local.parse().unwrap(),
        };
        let snapshot = Snapshot {
            listeners: vec![
                listener(1, "0.0.0.0:5353"),
                listener(1, "[::]:5353"),
                listener(1, "127.0.0.1:6000"),
                listener(2, "0.0.0.0:5353"),
            ],
            ..Default::default()
        };
        let found: Vec<_> = listener_rows(&snapshot)
            .iter()
            .map(|row| (row.pid, row.port))
            .collect();
        assert_eq!(found, [(1, 5353), (2, 5353)]);
    }
}
