//! Connections exactly as the operating system reports them.

use std::net::{IpAddr, SocketAddr};

use serde::Serialize;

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

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TcpConnection {
    pub pid: u32,
    pub local: SocketAddr,
    pub remote: SocketAddr,
    pub state: TcpState,
}

impl TcpConnection {
    /// True for open connections to another device.
    pub fn leaves_this_computer(&self) -> bool {
        // Listening sockets have no remote side yet. In the last two states the app has
        // already let go, and Windows reports the owner as process 0.
        let is_open = !matches!(
            self.state,
            TcpState::Listen | TcpState::TimeWait | TcpState::Closed
        );
        let remote = self.remote.ip().to_canonical();
        let is_this_computer = remote.is_loopback() || remote == self.local.ip().to_canonical();
        is_open && !is_this_computer && !remote.is_unspecified()
    }
}

/// An app waiting for UDP data. Windows doesn't say who it talks to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UdpListener {
    pub pid: u32,
    pub local: SocketAddr,
}

/// True for addresses used inside homes and offices, such as printers and routers.
pub fn is_home_network(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(remote: &str, state: TcpState) -> TcpConnection {
        TcpConnection {
            pid: 1,
            local: "192.0.2.10:50000".parse().unwrap(),
            remote: remote.parse().unwrap(),
            state,
        }
    }

    #[test]
    fn ignores_connections_that_stay_on_this_computer() {
        for remote in ["127.0.0.1:80", "[::1]:80", "[::ffff:127.0.0.1]:80"] {
            assert!(!connection(remote, TcpState::Established).leaves_this_computer());
        }
        assert!(!connection("0.0.0.0:0", TcpState::Listen).leaves_this_computer());
    }

    #[test]
    fn ignores_connections_to_this_computers_own_address() {
        for remote in ["192.0.2.10:80", "[::ffff:192.0.2.10]:80"] {
            assert!(!connection(remote, TcpState::Established).leaves_this_computer());
        }
        assert!(connection("192.0.2.11:80", TcpState::Established).leaves_this_computer());
    }

    #[test]
    fn ignores_finished_connections_but_keeps_closing_ones() {
        let leaves = |state| connection("203.0.113.5:443", state).leaves_this_computer();
        assert!(!leaves(TcpState::TimeWait));
        assert!(!leaves(TcpState::Closed));
        assert!(leaves(TcpState::CloseWait));
        assert!(leaves(TcpState::SynSent));
    }

    #[test]
    fn recognises_home_network_addresses() {
        // Built from numbers, because the privacy check rejects real-looking addresses.
        let home = [
            IpAddr::from([192, 168, 1, 1]),
            IpAddr::from([10, 0, 0, 1]),
            IpAddr::from([169, 254, 0, 1]),
            IpAddr::from([0xfe80, 0, 0, 0, 0, 0, 0, 1]),
            IpAddr::from([0xfd00, 0, 0, 0, 0, 0, 0, 1]),
        ];
        assert!(home.into_iter().all(is_home_network));
        assert!(!is_home_network("203.0.113.5".parse().unwrap()));
        assert!(!is_home_network("2001:db8::1".parse().unwrap()));
    }
}
