//! Programs that Mukhbir never blocks. To add one, add it here and in the test below.

/// Windows stops working properly without these. The names are in small letters.
const NEEDED_BY_WINDOWS: &[&str] = &[
    "csrss.exe",
    "dllhost.exe",
    "dwm.exe",
    "explorer.exe",
    "lsass.exe",
    "mousocoreworker.exe", // Windows Update
    "runtimebroker.exe",
    "services.exe",
    "sihost.exe",
    "smss.exe",
    "svchost.exe", // Runs dozens of Windows services, such as DNS and Windows Update
    "taskhostw.exe",
    "wininit.exe",
    "winlogon.exe",
];

/// Only the real ones count, which are inside the Windows folder. A program that borrows such a
/// name somewhere else is suspicious, so it can be blocked.
pub(crate) fn is_needed_by_windows(program: &str, windows_folder: &str) -> bool {
    let program = program.to_lowercase();
    let folder = windows_folder.to_lowercase();
    let Some((inside, name)) = program.rsplit_once('\\') else {
        return false;
    };
    let is_inside = inside == folder
        || inside
            .strip_prefix(&folder)
            .is_some_and(|rest| rest.starts_with('\\'));
    is_inside && NEEDED_BY_WINDOWS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refuses(program: &str) -> bool {
        is_needed_by_windows(program, r"C:\Windows")
    }

    #[test]
    fn refuses_what_windows_needs() {
        for name in [
            "csrss.exe",
            "dllhost.exe",
            "dwm.exe",
            "lsass.exe",
            "mousocoreworker.exe",
            "runtimebroker.exe",
            "services.exe",
            "sihost.exe",
            "smss.exe",
            "svchost.exe",
            "taskhostw.exe",
            "wininit.exe",
            "winlogon.exe",
        ] {
            assert!(refuses(&format!(r"C:\Windows\System32\{name}")), "{name}");
        }
        assert!(refuses(r"C:\Windows\explorer.exe"));
        assert!(refuses(r"c:\WINDOWS\system32\SvcHost.exe"));
    }

    #[test]
    fn allows_everything_else() {
        assert!(!refuses(r"C:\Windows\System32\curl.exe"));
        assert!(!refuses(r"C:\Demo\svchost.exe"));
        assert!(!refuses(r"C:\Windows Fake\svchost.exe"));
    }
}
