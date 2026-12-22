//! The path and start time of one process, using the most limited access Windows offers.

use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::core::{Owned, PWSTR};

/// Milliseconds between 1601, where Windows starts counting, and 1970.
const WINDOWS_TO_UNIX_MS: i64 = 11_644_473_600_000;
/// The longest path Windows allows.
const MAX_PATH_LENGTH: usize = 32_768;

pub struct Details {
    pub path: Option<String>,
    /// Milliseconds since 1970.
    pub started: i64,
}

/// `None` when Windows won't let us look without admin rights, or the process has ended.
pub fn read(pid: u32) -> Option<Details> {
    // SAFETY: the call takes no pointers. `Owned` closes the new handle when we're done.
    let process =
        unsafe { Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?) };
    Some(Details {
        started: started(*process)?,
        path: path(*process),
    })
}

fn started(process: HANDLE) -> Option<i64> {
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the handle is open, and all four times are writable.
    unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) }.ok()?;
    Some(to_unix_ms(created))
}

fn to_unix_ms(time: FILETIME) -> i64 {
    // Windows counts in steps of 100 nanoseconds, split over two 32-bit halves.
    let steps = i64::from(time.dwHighDateTime) << 32 | i64::from(time.dwLowDateTime);
    steps / 10_000 - WINDOWS_TO_UNIX_MS
}

fn path(process: HANDLE) -> Option<String> {
    let mut buffer = vec![0_u16; MAX_PATH_LENGTH];
    let mut length = buffer.len() as u32;
    let start = PWSTR(buffer.as_mut_ptr());
    // SAFETY: the handle is open, and `buffer` is writable for `length` characters.
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, start, &mut length) }.ok()?;
    let path = buffer.get(..length as usize)?;
    Some(String::from_utf16_lossy(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_windows_times() {
        // 1 January 1970, in 100-nanosecond steps since 1601.
        let steps: i64 = 116_444_736_000_000_000;
        let time = |steps: i64| FILETIME {
            dwLowDateTime: steps as u32,
            dwHighDateTime: (steps >> 32) as u32,
        };
        assert_eq!(to_unix_ms(time(steps)), 0);
        assert_eq!(to_unix_ms(time(steps + 15_000)), 1);
    }

    #[test]
    fn a_process_that_does_not_exist_has_no_details() {
        // Real process IDs are multiples of four.
        assert!(read(u32::MAX - 4).is_none());
    }
}
