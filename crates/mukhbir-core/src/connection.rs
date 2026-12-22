//! What a connection is, and how raw connections become the list on screen.

use std::collections::HashMap;
use std::net::SocketAddr;

use serde::Serialize;

use crate::safe_label;

/// The stage a TCP connection is in, from first contact to closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TcpState {
    Listen,
    SynSent,
    SynReceived,
    Established,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
    Closed,
    Unknown,
}

/// One connection exactly as the operating system reported it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TcpConnection {
    pub pid: u32,
    pub local: SocketAddr,
    pub remote: SocketAddr,
    pub state: TcpState,
}

/// One row of the list on screen.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionRow {
    /// Stays the same for as long as the connection is open.
    pub id: String,
    /// `None` when the process ended before we could look up its name.
    pub app_name: Option<String>,
    pub pid: u32,
    pub remote_ip: String,
    pub remote_port: u16,
    pub state: TcpState,
}

/// Turns raw connections into a sorted list of the ones that leave this computer.
pub fn build_list(
    connections: &[TcpConnection],
    names: &HashMap<u32, String>,
) -> Vec<ConnectionRow> {
    let mut rows: Vec<_> = connections
        .iter()
        .filter(|connection| leaves_this_computer(connection))
        .map(|connection| to_row(connection, names))
        .collect();
    // Unnamed apps go last. The ID is the final tie-breaker, so rows don't jump around.
    rows.sort_by_cached_key(|row| {
        let name = row.app_name.as_ref().map(|name| name.to_lowercase());
        (name.is_none(), name, row.pid, row.id.clone())
    });
    rows
}

fn leaves_this_computer(connection: &TcpConnection) -> bool {
    // Listening sockets have no remote side yet. In the last two states the app has
    // already let go, and Windows reports the owner as process 0.
    let is_open = !matches!(
        connection.state,
        TcpState::Listen | TcpState::TimeWait | TcpState::Closed
    );
    let remote = connection.remote.ip().to_canonical();
    let is_this_computer = remote.is_loopback() || remote == connection.local.ip().to_canonical();
    is_open && !is_this_computer && !remote.is_unspecified()
}

fn to_row(connection: &TcpConnection, names: &HashMap<u32, String>) -> ConnectionRow {
    let TcpConnection {
        pid,
        local,
        remote,
        state,
    } = connection;
    ConnectionRow {
        id: format!("{pid}|{local}|{remote}"),
        app_name: names.get(pid).map(|name| safe_label(name)),
        pid: *pid,
        // Shows ::ffff:192.0.2.1 as plain 192.0.2.1.
        remote_ip: remote.ip().to_canonical().to_string(),
        remote_port: remote.port(),
        state: *state,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(pid: u32, remote: &str, state: TcpState) -> TcpConnection {
        TcpConnection {
            pid,
            local: "192.0.2.10:50000".parse().unwrap(),
            remote: remote.parse().unwrap(),
            state,
        }
    }

    fn names(pairs: &[(u32, &str)]) -> HashMap<u32, String> {
        pairs
            .iter()
            .map(|(pid, name)| (*pid, name.to_string()))
            .collect()
    }

    #[test]
    fn shows_app_name_pid_ip_and_port() {
        let list = build_list(
            &[connection(7, "203.0.113.5:443", TcpState::Established)],
            &names(&[(7, "demo.exe")]),
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].app_name.as_deref(), Some("demo.exe"));
        assert_eq!(list[0].pid, 7);
        assert_eq!(list[0].remote_ip, "203.0.113.5");
        assert_eq!(list[0].remote_port, 443);
    }

    #[test]
    fn hides_connections_that_stay_on_this_computer() {
        let list = build_list(
            &[
                connection(1, "127.0.0.1:80", TcpState::Established),
                connection(1, "[::1]:80", TcpState::Established),
                connection(1, "[::ffff:127.0.0.1]:80", TcpState::Established),
                connection(1, "0.0.0.0:0", TcpState::Listen),
            ],
            &HashMap::new(),
        );
        assert_eq!(list, []);
    }

    #[test]
    fn hides_connections_to_this_computers_own_address() {
        let own_address = connection(1, "192.0.2.10:80", TcpState::Established);
        let mapped = connection(1, "[::ffff:192.0.2.10]:80", TcpState::Established);
        let neighbour = connection(1, "192.0.2.11:80", TcpState::Established);
        let list = build_list(&[own_address, mapped, neighbour], &HashMap::new());
        let addresses: Vec<_> = list.iter().map(|row| row.remote_ip.as_str()).collect();
        assert_eq!(addresses, ["192.0.2.11"]);
    }

    #[test]
    fn hides_finished_connections_but_keeps_closing_ones() {
        let list = build_list(
            &[
                connection(0, "203.0.113.5:1", TcpState::TimeWait),
                connection(0, "203.0.113.5:2", TcpState::Closed),
                connection(1, "203.0.113.5:3", TcpState::CloseWait),
                connection(1, "203.0.113.5:4", TcpState::SynSent),
            ],
            &HashMap::new(),
        );
        let ports: Vec<_> = list.iter().map(|row| row.remote_port).collect();
        assert_eq!(ports, [3, 4]);
    }

    #[test]
    fn keeps_a_connection_whose_process_has_gone() {
        let list = build_list(
            &[connection(9, "203.0.113.5:443", TcpState::Established)],
            &HashMap::new(),
        );
        assert_eq!(list[0].app_name, None);
    }

    #[test]
    fn sorts_by_name_ignoring_case_with_unnamed_last() {
        let open = |pid| connection(pid, "203.0.113.5:443", TcpState::Established);
        let list = build_list(
            &[open(1), open(2), open(3), open(4)],
            &names(&[(2, "Zed.exe"), (3, "alpha.exe"), (4, "Beta.exe")]),
        );
        let pids: Vec<_> = list.iter().map(|row| row.pid).collect();
        assert_eq!(pids, [3, 4, 2, 1]);
    }

    #[test]
    fn shows_mapped_ipv4_addresses_normally() {
        let list = build_list(
            &[connection(
                1,
                "[::ffff:192.0.2.1]:443",
                TcpState::Established,
            )],
            &HashMap::new(),
        );
        assert_eq!(list[0].remote_ip, "192.0.2.1");
    }

    #[test]
    fn gives_every_connection_its_own_id() {
        let first = connection(1, "203.0.113.5:443", TcpState::Established);
        let mut second = first.clone();
        second.local = "192.0.2.10:50001".parse().unwrap();
        let list = build_list(&[first, second], &HashMap::new());
        assert_ne!(list[0].id, list[1].id);
    }

    #[test]
    fn cleans_hostile_app_names() {
        let list = build_list(
            &[connection(1, "203.0.113.5:443", TcpState::Established)],
            &names(&[(1, "txt.\u{202E}exe.evil")]),
        );
        assert!(!list[0].app_name.as_ref().unwrap().contains('\u{202E}'));
    }
}
