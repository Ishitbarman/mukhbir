//! Program names for every process, including system ones we can't open without admin.
//! <https://learn.microsoft.com/en-us/windows/win32/toolhelp/taking-a-snapshot-and-viewing-processes>

use std::collections::HashMap;

use windows::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::core::{Error, Owned};

use crate::CaptureError;

pub fn names() -> Result<HashMap<u32, String>, CaptureError> {
    // SAFETY: the call takes no pointers. `Owned` closes the new handle when we're done.
    let snapshot = unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(to_capture_error)?;
        Owned::new(handle)
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut names = HashMap::new();
    // SAFETY: the handle is open, and `entry` is writable with `dwSize` set as required.
    let mut next = unsafe { Process32FirstW(*snapshot, &mut entry) };
    while next.is_ok() {
        names.insert(entry.th32ProcessID, text(&entry.szExeFile));
        // SAFETY: same as above.
        next = unsafe { Process32NextW(*snapshot, &mut entry) };
    }
    match next {
        // This "error" is how Windows says that we've reached the end.
        Err(error) if error.code() != ERROR_NO_MORE_FILES.to_hresult() => {
            Err(to_capture_error(error))
        }
        _ => Ok(names),
    }
}

fn to_capture_error(error: Error) -> CaptureError {
    CaptureError::System {
        what: "processes",
        // The low 16 bits hold the ordinary Windows error number.
        code: error.code().0 as u32 & 0xFFFF,
    }
}

/// Windows ends the name with a zero and leaves junk after it.
fn text(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_the_first_zero() {
        let buffer: Vec<u16> = "demo.exe\0junk".encode_utf16().collect();
        assert_eq!(text(&buffer), "demo.exe");
    }

    #[test]
    fn survives_a_missing_zero_and_broken_text() {
        assert_eq!(text(&[0x64, 0xD800]), "d\u{FFFD}");
    }
}
