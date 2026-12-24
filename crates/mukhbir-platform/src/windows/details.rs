//! The path and start time of one process, using the most limited access Windows offers.

use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS};
use windows::Win32::Foundation::{FILETIME, HANDLE, UNICODE_STRING};
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::core::{HSTRING, Owned, PWSTR};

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
    steps_to_unix_ms(steps(time))
}

/// Windows counts in steps of 100 nanoseconds, split over two 32-bit halves.
pub fn steps(time: FILETIME) -> i64 {
    i64::from(time.dwHighDateTime) << 32 | i64::from(time.dwLowDateTime)
}

pub fn steps_to_unix_ms(steps: i64) -> i64 {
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

/// Asks Windows itself instead of the process, because any program can refuse to be looked at.
/// Without this, it could go online without an alert.
///
/// It's the path from when the program started, even if its file was renamed since.
///
/// Microsoft doesn't document this question, so it may stop working. We then have only a name.
pub fn path_without_access(pid: u32) -> Option<String> {
    /// `SYSTEM_PROCESS_ID_INFORMATION` in Windows.
    #[repr(C)]
    struct Question {
        pid: usize,
        path: UNICODE_STRING,
    }
    const PROCESS_ID_INFORMATION: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(88);

    // The length is counted in bytes and has 16 bits, so this is the most it can say.
    let mut buffer = vec![0_u16; usize::from(u16::MAX / 2)];
    let mut question = Question {
        pid: pid as usize,
        path: UNICODE_STRING {
            Length: 0,
            MaximumLength: (buffer.len() * 2) as u16,
            Buffer: PWSTR(buffer.as_mut_ptr()),
        },
    };
    let mut length = 0;
    // SAFETY: `question` has the layout Windows expects, and its buffer is as long as it says.
    unsafe {
        NtQuerySystemInformation(
            PROCESS_ID_INFORMATION,
            (&raw mut question).cast(),
            size_of::<Question>() as u32,
            &mut length,
        )
    }
    .ok()
    .ok()?;
    let path = buffer.get(..usize::from(question.path.Length) / 2)?;
    with_drive_letter(&String::from_utf16_lossy(path), device)
}

/// Turns `\Device\HarddiskVolume3\demo.exe` into `C:\demo.exe`.
fn with_drive_letter(path: &str, device: impl Fn(&str) -> Option<String>) -> Option<String> {
    ('A'..='Z').find_map(|letter| {
        let drive = format!("{letter}:");
        let rest = path.strip_prefix(&device(&drive)?)?;
        // `HarddiskVolume1` is also the start of `HarddiskVolume10`.
        rest.starts_with('\\').then(|| format!("{drive}{rest}"))
    })
}

/// What Windows calls a drive internally.
fn device(drive: &str) -> Option<String> {
    let mut buffer = [0_u16; 512];
    // SAFETY: the name ends with a zero, and `buffer` is writable.
    let length = unsafe { QueryDosDeviceW(&HSTRING::from(drive), Some(&mut buffer)) };
    // The answer is a list, and its first entry is the one in use.
    let first = buffer
        .get(..length as usize)?
        .split(|unit| *unit == 0)
        .next()?;
    (!first.is_empty()).then(|| String::from_utf16_lossy(first))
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

    #[test]
    fn finds_the_same_path_without_access_to_the_process() {
        let pid = std::process::id();
        let path = read(pid).unwrap().path;
        assert!(path.is_some());
        assert_eq!(path_without_access(pid), path);
        assert_eq!(path_without_access(u32::MAX - 4), None);
    }

    #[test]
    fn does_not_confuse_drives_with_similar_names() {
        let device = |drive: &str| match drive {
            "C:" => Some(r"\Device\HarddiskVolume1".to_string()),
            "D:" => Some(r"\Device\HarddiskVolume10".to_string()),
            _ => None,
        };
        let path = |path| with_drive_letter(path, device);
        assert_eq!(
            path(r"\Device\HarddiskVolume10\demo.exe").as_deref(),
            Some(r"D:\demo.exe")
        );
        assert_eq!(path(r"\Device\Other\demo.exe"), None);
    }

    /// A swapped app could rename itself and put the real one back. The usual question sees that.
    /// The other one doesn't, which is one of the limits in PLAN.md.
    #[test]
    fn a_renamed_program_is_found_under_its_new_name() {
        let folder = tempfile::tempdir().unwrap();
        let [old, new] = ["old.exe", "new.exe"].map(|name| folder.path().join(name));
        std::fs::copy(r"C:\Windows\System32\PING.EXE", &old).unwrap();
        let mut child = std::process::Command::new(&old)
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        std::fs::rename(&old, &new).unwrap();
        let paths = [
            read(child.id()).unwrap().path,
            path_without_access(child.id()),
        ];
        child.kill().unwrap();
        child.wait().unwrap();
        let names = paths.map(|path| path.unwrap().rsplit('\\').next().unwrap().to_string());
        assert_eq!(names, ["new.exe", "old.exe"]);
    }
}
