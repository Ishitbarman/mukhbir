//! Checks which file a path really leads to, and whether it may be blocked.

use std::fs::File;
use std::os::windows::io::AsRawHandle;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW};
use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;

use crate::FirewallError;
use crate::refuse::is_needed_by_windows;

/// The real place of a program, after following links. The firewall compares with that place, so
/// a rule for any other spelling could do nothing.
///
/// The helper only accepts a path that is already in this form.
pub fn program(path: &str) -> Result<String, FirewallError> {
    // `%` because Windows Firewall replaces names like %TEMP%, and the rule would then be about
    // another file. A colon after the drive would be a hidden part of a file.
    let has_drive = matches!(
        path.as_bytes(),
        [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\', ..]
    );
    if !has_drive || path[2..].contains([':', '%', '"', '|', '*', '?', '/', '\0']) {
        return Err(FirewallError::NotAProgram);
    }
    let real = File::open(path)
        .ok()
        .filter(|file| file.metadata().is_ok_and(|data| data.is_file()))
        .and_then(|file| real_path(&file))
        .ok_or(FirewallError::NotAProgram)?;
    // Without this prefix it isn't on a drive of this computer, but on a network, for example.
    let real = real
        .strip_prefix(r"\\?\")
        .filter(|path| path.as_bytes().get(1) == Some(&b':'))
        .ok_or(FirewallError::NotAProgram)?;
    if !real.to_lowercase().ends_with(".exe") || real[2..].contains([':', '%']) {
        return Err(FirewallError::NotAProgram);
    }
    let windows_folder = windows_folder().ok_or(FirewallError::NotAProgram)?;
    if is_needed_by_windows(real, &windows_folder) {
        return Err(FirewallError::NeededByWindows);
    }
    Ok(real.to_string())
}

fn real_path(file: &File) -> Option<String> {
    let mut buffer = vec![0_u16; 32_768];
    // SAFETY: the file is open and `buffer` is writable.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            HANDLE(file.as_raw_handle()),
            &mut buffer,
            FILE_NAME_NORMALIZED,
        )
    };
    let path = buffer
        .get(..length as usize)
        .filter(|path| !path.is_empty())?;
    // A name that isn't proper text can't be shown exactly, so it can't be blocked.
    String::from_utf16(path).ok()
}

/// Asks Windows, because another program could have changed the environment variable.
fn windows_folder() -> Option<String> {
    let mut buffer = [0_u16; 260];
    // SAFETY: `buffer` is writable.
    let length = unsafe { GetSystemWindowsDirectoryW(Some(&mut buffer)) };
    let folder = buffer
        .get(..length as usize)
        .filter(|path| !path.is_empty())?;
    String::from_utf16(folder).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_real_file_behind_other_spellings() {
        let real = Ok(r"C:\Windows\System32\curl.exe".to_string());
        assert_eq!(program(r"C:\Windows\System32\curl.exe"), real);
        assert_eq!(program(r"c:\WINDOWS\system32\CURL.EXE"), real);
        assert_eq!(program(r"C:\Windows\System32\..\System32\curl.exe"), real);
    }

    #[test]
    fn follows_a_linked_folder() {
        let folder = tempfile::tempdir().unwrap();
        let link = folder.path().join("link");
        // A junction, because symbolic links need admin rights. Both paths are our own.
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(r"C:\Windows\System32")
            .output()
            .unwrap();
        assert!(made.status.success());
        let through = |name| program(link.join(name).to_str().unwrap());
        assert_eq!(
            through("curl.exe"),
            program(r"C:\Windows\System32\curl.exe")
        );
        assert_eq!(through("svchost.exe"), Err(FirewallError::NeededByWindows));
        std::fs::remove_dir(&link).unwrap();
    }

    #[test]
    fn refuses_what_windows_needs() {
        let answer = program(r"C:\Windows\System32\svchost.exe");
        assert_eq!(answer, Err(FirewallError::NeededByWindows));
    }

    #[test]
    fn refuses_everything_that_is_not_a_local_program() {
        for path in [
            "",
            "curl.exe",
            r"C:curl.exe",
            r"\\server\share\demo.exe",
            r"\\?\C:\Windows\System32\curl.exe",
            r"\\.\C:\Windows\System32\curl.exe",
            r"C:\Demo\missing.exe",
            r"C:\Windows\System32",
            r"C:\Windows\win.ini",
            r"C:\Windows\System32\curl.exe:hidden.exe",
            r"%SystemRoot%\System32\curl.exe",
            r"C:\%PATH%\curl.exe",
            "C:\\Windows\\System32\\curl.exe\0.exe",
            "C:/Windows/System32/curl.exe",
        ] {
            assert_eq!(program(path), Err(FirewallError::NotAProgram), "{path}");
        }
    }

    #[test]
    fn allows_strange_but_real_names() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a & b.exe", "a;b' $(x) `y`.exe", "मुखबिर.exe", "-block.exe"] {
            let path = folder.path().join(name);
            std::fs::write(&path, "").unwrap();
            let real = program(path.to_str().unwrap()).unwrap();
            assert!(real.ends_with(name), "{real}");
            assert_eq!(
                program(&real).as_ref(),
                Ok(&real),
                "asking twice changes nothing"
            );
        }
    }
}
