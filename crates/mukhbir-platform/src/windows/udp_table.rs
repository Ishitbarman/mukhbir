//! Reads which processes are waiting for UDP data. Windows doesn't list who they talk to.
//! <https://learn.microsoft.com/en-us/windows/win32/api/iphlpapi/nf-iphlpapi-getextendedudptable>

use std::mem::offset_of;

use mukhbir_core::UdpListener;
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedUdpTable, MIB_UDP6ROW_OWNER_PID, MIB_UDP6TABLE_OWNER_PID, MIB_UDPROW_OWNER_PID,
    MIB_UDPTABLE_OWNER_PID, UDP_TABLE_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

use super::table::{self, PlainRow, WORD, ipv4_address, ipv6_address};
use crate::CaptureError;

// SAFETY: it contains only `u32` fields.
unsafe impl PlainRow for MIB_UDPROW_OWNER_PID {}
// SAFETY: it contains only `u32` fields and a byte array.
unsafe impl PlainRow for MIB_UDP6ROW_OWNER_PID {}

pub fn listeners() -> Result<Vec<UdpListener>, CaptureError> {
    let ipv4 = read(u32::from(AF_INET.0))?;
    let ipv6 = read(u32::from(AF_INET6.0))?;
    let ipv4 = table::rows(&ipv4, offset_of!(MIB_UDPTABLE_OWNER_PID, table) / WORD)?;
    let ipv6 = table::rows(&ipv6, offset_of!(MIB_UDP6TABLE_OWNER_PID, table) / WORD)?;
    let ipv4 = ipv4.iter().map(|row: &MIB_UDPROW_OWNER_PID| UdpListener {
        pid: row.dwOwningPid,
        local: ipv4_address(row.dwLocalAddr, row.dwLocalPort),
    });
    let ipv6 = ipv6.iter().map(|row: &MIB_UDP6ROW_OWNER_PID| UdpListener {
        pid: row.dwOwningPid,
        local: ipv6_address(row.ucLocalAddr, row.dwLocalPort, row.dwLocalScopeId),
    });
    Ok(ipv4.chain(ipv6).collect())
}

fn read(family: u32) -> Result<Vec<u32>, CaptureError> {
    table::read(|buffer, size| {
        // SAFETY: `table::read` passes a writable buffer and its exact length in bytes.
        unsafe { GetExtendedUdpTable(Some(buffer), size, false, family, UDP_TABLE_OWNER_PID, 0) }
    })
}
