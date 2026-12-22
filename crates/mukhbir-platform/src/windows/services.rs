//! Which Windows services run inside which process.
//! <https://learn.microsoft.com/en-us/windows/win32/api/winsvc/nf-winsvc-enumservicesstatusexw>

use std::collections::HashMap;

use windows::Win32::Foundation::ERROR_MORE_DATA;
use windows::Win32::System::Services::{
    ENUM_SERVICE_STATUS_PROCESSW, EnumServicesStatusExW, OpenSCManagerW, SC_ENUM_PROCESS_INFO,
    SC_MANAGER_ENUMERATE_SERVICE, SERVICE_ACTIVE, SERVICE_WIN32,
};
use windows::core::{Owned, PCWSTR};

/// The most Windows accepts in one call.
const BUFFER_BYTES: usize = 256 * 1024;
/// Far more calls than any computer needs. It stops an endless loop if Windows misbehaves.
const MAX_CALLS: usize = 64;

/// The readable names of running services, by process ID. Empty when Windows won't say,
/// because service names are a nice extra and the list works without them.
pub fn by_process() -> HashMap<u32, Vec<String>> {
    let mut services = read().unwrap_or_default();
    for names in services.values_mut() {
        names.sort();
    }
    services
}

fn read() -> windows::core::Result<HashMap<u32, Vec<String>>> {
    // SAFETY: both names may be null, meaning this computer and its normal database. `Owned`
    // closes the new handle when we're done.
    let manager = unsafe {
        let access = SC_MANAGER_ENUMERATE_SERVICE;
        Owned::new(OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), access)?)
    };
    let mut services: HashMap<u32, Vec<String>> = HashMap::new();
    // `u64` rather than `u8`, because the entries hold pointers and must be aligned to 8.
    let mut buffer = vec![0_u64; BUFFER_BYTES / size_of::<u64>()];
    let mut position = 0;
    for _ in 0..MAX_CALLS {
        let (mut needed, mut count) = (0, 0);
        // SAFETY: the slice covers exactly the bytes of `buffer`, and any byte is a valid `u8`.
        let bytes = unsafe {
            std::slice::from_raw_parts_mut(buffer.as_mut_ptr().cast::<u8>(), BUFFER_BYTES)
        };
        // SAFETY: the handle is open, and everything we pass is writable.
        let result = unsafe {
            EnumServicesStatusExW(
                *manager,
                SC_ENUM_PROCESS_INFO,
                SERVICE_WIN32,
                SERVICE_ACTIVE,
                Some(bytes),
                &mut needed,
                &mut count,
                Some(&mut position),
                PCWSTR::null(),
            )
        };
        let has_more = match result {
            Ok(()) => false,
            Err(error) if error.code() == ERROR_MORE_DATA.to_hresult() => true,
            Err(error) => return Err(error),
        };
        let entry_size = size_of::<ENUM_SERVICE_STATUS_PROCESSW>();
        let count = (count as usize).min(BUFFER_BYTES / entry_size);
        // SAFETY: Windows wrote `count` entries at the start of `buffer`, which is aligned.
        let entries = unsafe {
            std::slice::from_raw_parts(
                buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>(),
                count,
            )
        };
        for entry in entries {
            // SAFETY: Windows points this at zero-terminated text inside `buffer`.
            let name = unsafe { entry.lpDisplayName.to_string() };
            let pid = entry.ServiceStatusProcess.dwProcessId;
            if let (Ok(name), true) = (name, pid != 0) {
                services.entry(pid).or_default().push(name);
            }
        }
        if !has_more {
            break;
        }
    }
    Ok(services)
}
