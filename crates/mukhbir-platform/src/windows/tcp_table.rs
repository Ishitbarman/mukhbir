//! Reads the table Windows keeps of every TCP connection and the process that owns it.
//! <https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedtcptable>

use std::mem::{offset_of, size_of};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV6};

use mukhbir_core::{TcpConnection, TcpState};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

use crate::CaptureError;

const MAX_ATTEMPTS: usize = 5;
const WORD: usize = size_of::<u32>();

pub fn ipv4() -> Result<Vec<TcpConnection>, CaptureError> {
    let table = read_table(u32::from(AF_INET.0))?;
    let first_row = offset_of!(MIB_TCPTABLE_OWNER_PID, table) / WORD;
    let rows = rows(&table, first_row)?;
    Ok(rows.iter().map(from_ipv4_row).collect())
}

pub fn ipv6() -> Result<Vec<TcpConnection>, CaptureError> {
    let table = read_table(u32::from(AF_INET6.0))?;
    let first_row = offset_of!(MIB_TCP6TABLE_OWNER_PID, table) / WORD;
    let rows = rows(&table, first_row)?;
    Ok(rows.iter().map(from_ipv6_row).collect())
}

/// Row types made only of `u32`s and bytes.
///
/// # Safety
/// Every bit pattern must be a valid value, and the alignment must be at most 4.
unsafe trait PlainRow {}
// SAFETY: it contains only `u32` fields.
unsafe impl PlainRow for MIB_TCPROW_OWNER_PID {}
// SAFETY: it contains only `u32` fields and byte arrays.
unsafe impl PlainRow for MIB_TCP6ROW_OWNER_PID {}

/// Windows tells us how much space it needs, but connections can open before we ask
/// again. So we try a few times.
fn read_table(family: u32) -> Result<Vec<u32>, CaptureError> {
    // `u32` rather than `u8`, because the rows must start at a multiple of 4.
    let mut buffer: Vec<u32> = vec![0; 4096];
    for _ in 0..MAX_ATTEMPTS {
        let mut size = u32::try_from(buffer.len() * WORD).map_err(|_| CaptureError::Malformed)?;
        // SAFETY: `buffer` is writable and `size` is its exact length in bytes.
        let code = unsafe {
            GetExtendedTcpTable(
                Some(buffer.as_mut_ptr().cast()),
                &mut size,
                false,
                family,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if code == NO_ERROR.0 {
            return Ok(buffer);
        }
        if code != ERROR_INSUFFICIENT_BUFFER.0 {
            return Err(CaptureError::System {
                what: "connections",
                code,
            });
        }
        // Some spare room, for connections that open in the meantime.
        buffer = vec![0; (size as usize).div_ceil(WORD) + 1024];
    }
    Err(CaptureError::Busy)
}

/// The table is a row count, followed by that many rows.
fn rows<Row: PlainRow>(table: &[u32], first_row: usize) -> Result<&[Row], CaptureError> {
    let count = *table.first().ok_or(CaptureError::Malformed)? as usize;
    let words = table.get(first_row..).ok_or(CaptureError::Malformed)?;
    let needed = count.checked_mul(size_of::<Row>());
    if needed.is_none_or(|needed| needed > size_of_val(words)) {
        return Err(CaptureError::Malformed);
    }
    // SAFETY: `count` rows fit inside `words` (checked above). `words` is aligned to 4,
    // and `PlainRow` promises that this is enough and that any content is valid.
    Ok(unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), count) })
}

fn from_ipv4_row(row: &MIB_TCPROW_OWNER_PID) -> TcpConnection {
    // Addresses are stored in network order, so the bytes are already the right way round.
    let address = |raw: u32| Ipv4Addr::from(raw.to_ne_bytes());
    TcpConnection {
        pid: row.dwOwningPid,
        local: SocketAddr::from((address(row.dwLocalAddr), port(row.dwLocalPort))),
        remote: SocketAddr::from((address(row.dwRemoteAddr), port(row.dwRemotePort))),
        state: state(row.dwState),
    }
}

fn from_ipv6_row(row: &MIB_TCP6ROW_OWNER_PID) -> TcpConnection {
    // The scope says which network a link-local address belongs to. We only use it to tell
    // connections apart, so its byte order is not converted. Convert it before showing it.
    let address = |ip: [u8; 16], raw_port, scope| {
        SocketAddr::V6(SocketAddrV6::new(ip.into(), port(raw_port), 0, scope))
    };
    TcpConnection {
        pid: row.dwOwningPid,
        local: address(row.ucLocalAddr, row.dwLocalPort, row.dwLocalScopeId),
        remote: address(row.ucRemoteAddr, row.dwRemotePort, row.dwRemoteScopeId),
        state: state(row.dwState),
    }
}

/// Ports use the low 16 bits, in network byte order. The high bits can be junk.
fn port(raw: u32) -> u16 {
    u16::from_be(raw as u16)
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

    const FIRST_ROW: usize = 1;

    #[test]
    fn reads_ports_in_network_order_and_ignores_junk() {
        let stored = u32::from(443_u16.to_be());
        assert_eq!(port(stored), 443);
        assert_eq!(port(stored | 0xABCD_0000), 443);
    }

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
    fn accepts_an_empty_table() {
        let rows = rows::<MIB_TCPROW_OWNER_PID>(&[0], FIRST_ROW).unwrap();
        assert!(rows.is_empty());
    }

    #[test]
    fn rejects_a_table_that_claims_more_rows_than_it_has() {
        // One IPv4 row is six words long.
        let mut table = vec![0_u32; 1 + 6];
        table[0] = 1;
        assert!(rows::<MIB_TCPROW_OWNER_PID>(&table, FIRST_ROW).is_ok());
        for claimed in [2, u32::MAX] {
            table[0] = claimed;
            let result = rows::<MIB_TCPROW_OWNER_PID>(&table, FIRST_ROW);
            assert!(matches!(result, Err(CaptureError::Malformed)));
        }
    }

    #[test]
    fn unknown_states_do_not_crash() {
        assert_eq!(state(100), TcpState::Unknown);
    }
}
