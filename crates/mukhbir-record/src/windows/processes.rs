//! The processes that were already running, and real paths for the names that events use.

use mukhbir_ipc::Running;
use windows::Win32::Foundation::{ERROR_NO_MORE_FILES, FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::core::{HSTRING, Owned, PWSTR, Result};

const MAX_PATH_LENGTH: usize = 32_768;

pub fn running() -> Result<Vec<Running>> {
    // SAFETY: the call takes no pointers.
    let listed = unsafe { GetSystemTimePreciseAsFileTime() };
    // SAFETY: the call takes no pointers. `Owned` closes the new handle when we're done.
    let list = unsafe { Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = Vec::new();
    // SAFETY: the handle is open, and `entry` says how large it is.
    let mut next = unsafe { Process32FirstW(*list, &mut entry) };
    while next.is_ok() {
        let pid = entry.th32ProcessID;
        let name = until_zero(&entry.szExeFile);
        let process = open(pid);
        let made = process.as_ref().and_then(|p| created(**p));
        // One that began since then has its own event, or took the ID of one that ended. Listing
        // it as well would count it twice.
        if made.is_none_or(|made| made <= ticks(listed)) {
            found.push(Running {
                pid,
                // 0 for the few that even an admin can't look at. They never start others.
                created: made.unwrap_or(0),
                parent: entry.th32ParentProcessID,
                program: process.and_then(|p| path(*p)).unwrap_or(name),
            });
        }
        // SAFETY: as above.
        next = unsafe { Process32NextW(*list, &mut entry) };
    }
    match next {
        Err(error) if error.code() != ERROR_NO_MORE_FILES.to_hresult() => Err(error),
        _ => Ok(found),
    }
}

pub fn open(pid: u32) -> Option<Owned<HANDLE>> {
    // SAFETY: the call takes no pointers, and `Owned` closes the handle.
    unsafe {
        Some(Owned::new(
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?,
        ))
    }
}

/// In the same unit as the events.
pub fn created(process: HANDLE) -> Option<i64> {
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: the handle is open, and all four times are writable.
    unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) }.ok()?;
    Some(ticks(created))
}

fn ticks(time: FILETIME) -> i64 {
    i64::from(time.dwHighDateTime) << 32 | i64::from(time.dwLowDateTime)
}

pub fn path(process: HANDLE) -> Option<String> {
    let mut buffer = vec![0_u16; MAX_PATH_LENGTH];
    let mut length = buffer.len() as u32;
    let start = PWSTR(buffer.as_mut_ptr());
    // SAFETY: the handle is open, and `buffer` is writable for `length` characters.
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, start, &mut length) }.ok()?;
    Some(String::from_utf16_lossy(buffer.get(..length as usize)?))
}

fn until_zero(text: &[u16]) -> String {
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// What Windows calls each drive internally, such as `\Device\HarddiskVolume3` for `C:`. Read
/// once, because it's needed for every new process.
pub struct Drives(Vec<(String, String)>);

impl Drives {
    pub fn read() -> Self {
        let letters = ('A'..='Z').map(|letter| format!("{letter}:"));
        Self(
            letters
                .filter_map(|drive| Some((device(&drive)?, drive)))
                .collect(),
        )
    }

    pub fn normal_path(&self, path: &str) -> Option<String> {
        self.0.iter().find_map(|(device, drive)| {
            let rest = path.strip_prefix(device.as_str())?;
            // `HarddiskVolume1` is also the start of `HarddiskVolume10`.
            rest.starts_with('\\').then(|| format!("{drive}{rest}"))
        })
    }
}

fn device(drive: &str) -> Option<String> {
    let mut buffer = [0_u16; 512];
    // SAFETY: the name ends with a zero, and `buffer` is writable.
    let length = unsafe { QueryDosDeviceW(&HSTRING::from(drive), Some(&mut buffer)) };
    let first = until_zero(buffer.get(..length as usize)?);
    (!first.is_empty()).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_confuse_drives_with_similar_names() {
        let drives = Drives(vec![
            (r"\Device\HarddiskVolume1".into(), "C:".into()),
            (r"\Device\HarddiskVolume10".into(), "D:".into()),
        ]);
        let path = |path| drives.normal_path(path);
        let on_d = path(r"\Device\HarddiskVolume10\demo.exe");
        assert_eq!(on_d.as_deref(), Some(r"D:\demo.exe"));
        assert_eq!(path(r"\Device\Other\demo.exe"), None);
    }

    #[test]
    fn finds_itself_among_the_running_processes() {
        let us = std::process::id();
        let found = running().unwrap();
        let ours: Vec<_> = found.iter().filter(|process| process.pid == us).collect();
        assert_eq!(ours.len(), 1);
        assert!(ours[0].created > 0 && ours[0].parent != 0);
        assert_eq!(
            Some(ours[0].program.as_str()),
            std::env::current_exe().unwrap().to_str()
        );
    }
}
