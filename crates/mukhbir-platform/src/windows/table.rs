//! What the TCP and UDP tables have in common: a row count, then that many rows.

use std::ffi::c_void;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV6};

use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};

use crate::CaptureError;

const MAX_ATTEMPTS: usize = 5;
pub const WORD: usize = size_of::<u32>();

/// Row types made only of `u32`s and bytes.
///
/// # Safety
/// Every bit pattern must be a valid value, and the alignment must be at most 4.
pub unsafe trait PlainRow {}

/// Reads a whole table. `fill` gets a buffer and its size in bytes, which it may change to the
/// size it needs. It returns a Windows error code.
///
/// Connections can open between asking for the size and reading, so we try a few times.
pub fn read(fill: impl Fn(*mut c_void, &mut u32) -> u32) -> Result<Vec<u32>, CaptureError> {
    // `u32` rather than `u8`, because the rows must start at a multiple of 4.
    let mut buffer: Vec<u32> = vec![0; 4096];
    for _ in 0..MAX_ATTEMPTS {
        let mut size = u32::try_from(buffer.len() * WORD).map_err(|_| CaptureError::Malformed)?;
        let code = fill(buffer.as_mut_ptr().cast(), &mut size);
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

/// `first_row` is where the rows start, counted in `u32`s.
pub fn rows<Row: PlainRow>(table: &[u32], first_row: usize) -> Result<&[Row], CaptureError> {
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

pub fn ipv4_address(raw: u32, raw_port: u32) -> SocketAddr {
    // Addresses are stored in network order, so the bytes are already the right way round.
    SocketAddr::from((Ipv4Addr::from(raw.to_ne_bytes()), port(raw_port)))
}

pub fn ipv6_address(raw: [u8; 16], raw_port: u32, scope: u32) -> SocketAddr {
    // The scope says which network a link-local address belongs to. We only use it to tell
    // connections apart, so its byte order is not converted. Convert it before showing it.
    SocketAddr::V6(SocketAddrV6::new(raw.into(), port(raw_port), 0, scope))
}

/// Ports use the low 16 bits, in network byte order. The high bits can be junk.
fn port(raw: u32) -> u16 {
    u16::from_be(raw as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST_ROW: usize = 1;

    #[repr(C)]
    struct SixWords([u32; 6]);
    // SAFETY: it contains only `u32`s.
    unsafe impl PlainRow for SixWords {}

    #[test]
    fn reads_ports_in_network_order_and_ignores_junk() {
        let stored = u32::from(443_u16.to_be());
        assert_eq!(port(stored), 443);
        assert_eq!(port(stored | 0xABCD_0000), 443);
    }

    #[test]
    fn accepts_an_empty_table() {
        assert!(rows::<SixWords>(&[0], FIRST_ROW).unwrap().is_empty());
    }

    #[test]
    fn rejects_a_table_that_claims_more_rows_than_it_has() {
        let mut table = vec![7_u32; 1 + 6];
        table[0] = 1;
        assert_eq!(rows::<SixWords>(&table, FIRST_ROW).unwrap()[0].0, [7; 6]);
        for claimed in [2, u32::MAX] {
            table[0] = claimed;
            let result = rows::<SixWords>(&table, FIRST_ROW);
            assert!(matches!(result, Err(CaptureError::Malformed)));
        }
    }

    #[test]
    fn grows_the_buffer_until_the_table_fits() {
        let table = read(|_, size| {
            let fits = *size >= 100_000;
            *size = 100_000;
            if fits {
                NO_ERROR.0
            } else {
                ERROR_INSUFFICIENT_BUFFER.0
            }
        });
        assert!(table.unwrap().len() * WORD >= 100_000);
        let never_fits = read(|_, _| ERROR_INSUFFICIENT_BUFFER.0);
        assert!(matches!(never_fits, Err(CaptureError::Busy)));
    }
}
