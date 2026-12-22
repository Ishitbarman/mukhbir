//! Reads the table Windows keeps of every TCP connection and the process that owns it.
//! <https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedtcptable>

use std::mem::offset_of;

use mukhbir_core::{TcpConnection, TcpState};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

use super::table::{self, PlainRow, WORD, ipv4_address, ipv6_address};
use crate::CaptureError;

// SAFETY: it contains only `u32` fields.
unsafe impl PlainRow for MIB_TCPROW_OWNER_PID {}
// SAFETY: it contains only `u32` fields and byte arrays.
unsafe impl PlainRow for MIB_TCP6ROW_OWNER_PID {}

pub fn connections() -> Result<Vec<TcpConnection>, CaptureError> {
    let ipv4 = read(u32::from(AF_INET.0))?;
    let ipv6 = read(u32::from(AF_INET6.0))?;
    let ipv4 = table::rows(&ipv4, offset_of!(MIB_TCPTABLE_OWNER_PID, table) / WORD)?;
    let ipv6 = table::rows(&ipv6, offset_of!(MIB_TCP6TABLE_OWNER_PID, table) / WORD)?;
    let ipv4 = ipv4.iter().map(from_ipv4_row);
    Ok(ipv4.chain(ipv6.iter().map(from_ipv6_row)).collect())
}

fn read(family: u32) -> Result<Vec<u32>, CaptureError> {
    table::read(|buffer, size| {
        // SAFETY: `table::read` passes a writable buffer and its exact length in bytes.
        unsafe {
            GetExtendedTcpTable(
                Some(buffer),
                size,
                false,
                family,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        }
    })
}

fn from_ipv4_row(row: &MIB_TCPROW_OWNER_PID) -> TcpConnection {
    TcpConnection {
        pid: row.dwOwningPid,
        local: ipv4_address(row.dwLocalAddr, row.dwLocalPort),
        remote: ipv4_address(row.dwRemoteAddr, row.dwRemotePort),
        state: state(row.dwState),
    }
}

fn from_ipv6_row(row: &MIB_TCP6ROW_OWNER_PID) -> TcpConnection {
    TcpConnection {
        pid: row.dwOwningPid,
        local: ipv6_address(row.ucLocalAddr, row.dwLocalPort, row.dwLocalScopeId),
        remote: ipv6_address(row.ucRemoteAddr, row.dwRemotePort, row.dwRemoteScopeId),
        state: state(row.dwState),
    }
}

fn state(raw: u32) -> TcpState {
    match raw {
        1 | 12 => TcpState::Closed,
        2 => TcpState::Listen,
        3 => TcpState::SynSent,
        4 => TcpState::SynReceived,
        5 => TcpState::Established,
        6 => TcpState::FinWait1,
        7 => TcpState::FinWait2,
        8 => TcpState::CloseWait,
        9 => TcpState::Closing,
        10 => TcpState::LastAck,
        11 => TcpState::TimeWait,
        _ => TcpState::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_ipv4_row() {
        let row = MIB_TCPROW_OWNER_PID {
            dwState: 5,
            dwLocalAddr: u32::from_ne_bytes([192, 0, 2, 10]),
            dwLocalPort: u32::from(50000_u16.to_be()),
            dwRemoteAddr: u32::from_ne_bytes([203, 0, 113, 5]),
            dwRemotePort: u32::from(443_u16.to_be()),
            dwOwningPid: 42,
        };
        let expected = TcpConnection {
            pid: 42,
            local: "192.0.2.10:50000".parse().unwrap(),
            remote: "203.0.113.5:443".parse().unwrap(),
            state: TcpState::Established,
        };
        assert_eq!(from_ipv4_row(&row), expected);
    }

    #[test]
    fn keeps_the_same_ipv6_address_on_two_networks_apart() {
        let row = |scope| MIB_TCP6ROW_OWNER_PID {
            ucRemoteAddr: std::net::Ipv6Addr::new(0xfe80, 0, 0, 0, 0, 0, 0, 1).octets(),
            dwRemoteScopeId: scope,
            ..Default::default()
        };
        assert_ne!(from_ipv6_row(&row(3)), from_ipv6_row(&row(4)));
    }

    #[test]
    fn unknown_states_do_not_crash() {
        assert_eq!(state(100), TcpState::Unknown);
    }
}
