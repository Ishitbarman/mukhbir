//! Starts the helper with admin rights. Windows asks the user each time.

use std::path::{Path, PathBuf};

use mukhbir_firewall::{FirewallError, Outcome, Rule, RuleId};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, HANDLE, HWND, WAIT_OBJECT_0, WIN32_ERROR,
};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HSTRING, PCWSTR, w};

use crate::{Change, ChangeError, Firewall};

const HELPER: &str = "mukhbir-helper.exe";
/// The helper needs well under a second once the user has said yes.
const PATIENCE_MS: u32 = 30_000;

pub struct WindowsFirewall;

impl Firewall for WindowsFirewall {
    fn blocks(&self) -> Result<Vec<Rule>, FirewallError> {
        mukhbir_firewall::blocks()
    }

    fn is_on(&self) -> Result<bool, FirewallError> {
        mukhbir_firewall::is_on()
    }

    fn program(&self, path: &str) -> Result<String, FirewallError> {
        mukhbir_firewall::program(path)
    }

    fn new_id(&self) -> Result<RuleId, FirewallError> {
        mukhbir_firewall::new_id()
    }

    fn can_change(&self) -> bool {
        installed_helper().is_some()
    }

    fn change(&self, change: &Change, window: isize) -> Result<(), ChangeError> {
        let helper = installed_helper().ok_or(ChangeError::NotInstalled)?;
        let request = request(change).ok_or(ChangeError::Refused(Outcome::NotAProgram))?;
        // On its own thread, because the question needs a special mode of COM.
        let answer = std::thread::spawn(move || run_as_admin(&helper, &request, window));
        match answer.join().map_err(|_| ChangeError::NoAnswer)?? {
            Outcome::Done => Ok(()),
            refused => Err(ChangeError::Refused(refused)),
        }
    }
}

/// Only a helper in Program Files, because other programs can't replace files there. Anywhere
/// else, you could say yes to a program that isn't ours.
pub fn installed_helper() -> Option<PathBuf> {
    let helper = std::env::current_exe().ok()?.with_file_name(HELPER);
    // The real places, because a path can have short names or lead through a link. The helper is
    // then started from its real place too, so changing a link afterwards does nothing.
    let helper = helper.canonicalize().ok()?;
    let is_safe = helper.starts_with(program_files()?.canonicalize().ok()?) && helper.is_file();
    let plain = helper.to_str()?.strip_prefix(r"\\?\")?;
    is_safe.then(|| PathBuf::from(plain))
}

/// Asks Windows, because another program could have changed the environment variable.
fn program_files() -> Option<PathBuf> {
    // SAFETY: the ID is valid. Windows allocates the text, and we free it below.
    let text =
        unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None) }.ok()?;
    // SAFETY: on success, `text` points to text that ends with a zero.
    let folder = unsafe { text.to_string() }.ok();
    // SAFETY: Windows allocated it for us, and nothing uses it any more.
    unsafe { CoTaskMemFree(Some(text.0 as *const _)) };
    folder.map(PathBuf::from)
}

/// The words for the helper. A quote can't be part of a Windows path, and would end the
/// quoted part early.
fn request(change: &Change) -> Option<String> {
    match change {
        Change::Block(rule) => {
            let id = rule.id()?;
            let program = &rule.program;
            let is_plain = program.ends_with(|last: char| last.is_ascii_alphanumeric())
                && !program.contains(['"', '\0']);
            is_plain.then(|| format!("block {} \"{program}\"", id.as_str()))
        }
        Change::Unblock(id) => Some(format!("unblock {}", id.as_str())),
    }
}

fn run_as_admin(helper: &Path, request: &str, window: isize) -> Result<Outcome, ChangeError> {
    let process = start_as_admin(helper, request, window)?;
    let code = exit_code(process);
    // SAFETY: we own the handle, and nothing uses it any more.
    let _ = unsafe { CloseHandle(process) };
    code.and_then(Outcome::from_code)
        .ok_or(ChangeError::NoAnswer)
}

/// Returns the running helper. The caller must close the handle.
pub fn start_as_admin(helper: &Path, request: &str, window: isize) -> Result<HANDLE, ChangeError> {
    let file = HSTRING::from(helper);
    let folder = HSTRING::from(helper.parent().unwrap_or(helper));
    let request = HSTRING::from(request);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Wait for the answer here, and hand over the process so that we can read its result.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        hwnd: HWND(window as *mut _),
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(request.as_ptr()),
        lpDirectory: PCWSTR(folder.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: this thread is new, so no other mode was chosen. All text outlives the call.
    let started = unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let started = ShellExecuteExW(&mut info);
        if com.is_ok() {
            CoUninitialize();
        }
        started
    };
    if let Err(error) = started {
        return Err(match WIN32_ERROR::from_error(&error) {
            Some(ERROR_CANCELLED) => ChangeError::Declined,
            code => ChangeError::NotStarted(code.unwrap_or_default().0),
        });
    }
    if info.hProcess.is_invalid() {
        return Err(ChangeError::NoAnswer);
    }
    Ok(info.hProcess)
}

fn exit_code(process: HANDLE) -> Option<u32> {
    // SAFETY: the handle is valid until our caller closes it.
    if unsafe { WaitForSingleObject(process, PATIENCE_MS) } != WAIT_OBJECT_0 {
        return None;
    }
    let mut code = 0;
    // SAFETY: as above, and `code` is writable.
    unsafe { GetExitCodeProcess(process, &mut code) }.ok()?;
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_that_is_not_installed_cannot_change_anything() {
        let id = WindowsFirewall.new_id().unwrap();
        assert!(!WindowsFirewall.can_change());
        assert_eq!(
            WindowsFirewall.change(&Change::Unblock(id), 0),
            Err(ChangeError::NotInstalled)
        );
    }

    /// Splits the words the way every Windows program does.
    fn words(request: &str) -> Vec<String> {
        use windows::Win32::Foundation::{HLOCAL, LocalFree};
        use windows::Win32::UI::Shell::CommandLineToArgvW;
        let line = HSTRING::from(format!("helper.exe {request}"));
        let mut count = 0;
        // SAFETY: `line` outlives the call. Windows returns `count` texts, which we copy and free.
        unsafe {
            let list = CommandLineToArgvW(&line, &mut count);
            let words = (1..count as usize)
                .map(|index| (*list.add(index)).to_string().unwrap())
                .collect();
            LocalFree(Some(HLOCAL(list as *mut _)));
            words
        }
    }

    #[test]
    fn strange_names_stay_one_word() {
        let id = RuleId::parse(&"a".repeat(32)).unwrap();
        for program in [
            r"C:\Demo\a & b.exe",
            r"C:\Demo\remove-all ; x.exe",
            r"C:\Demo\मुखबिर %PATH%.exe",
        ] {
            let request = request(&Change::Block(Rule::block(&id, program))).unwrap();
            assert_eq!(words(&request), ["block", id.as_str(), program]);
        }
        let quote = Rule::block(&id, "C:\\Demo\\a\" remove-all \"b.exe");
        assert_eq!(request(&Change::Block(quote)), None);
        let unblock = request(&Change::Unblock(id.clone())).unwrap();
        assert_eq!(words(&unblock), ["unblock", id.as_str()]);
    }

    /// Only for throwaway computers, from a folder in Program Files, with the helper beside it.
    #[test]
    #[ignore = "changes the real firewall"]
    fn starts_the_helper_and_reads_its_answer() {
        let allowed = std::env::var("MUKHBIR_CHANGE_FIREWALL");
        assert_eq!(allowed.as_deref(), Ok("1"));
        let firewall = WindowsFirewall;
        assert!(firewall.can_change());
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("copy & of 'curl' मुखबिर.exe");
        std::fs::copy(r"C:\Windows\System32\curl.exe", &file).unwrap();
        let program = firewall.program(file.to_str().unwrap()).unwrap();
        let id = firewall.new_id().unwrap();
        let rule = Rule::block(&id, &program);

        firewall.change(&Change::Block(rule.clone()), 0).unwrap();
        assert_eq!(firewall.blocks().unwrap(), std::slice::from_ref(&rule));
        assert_eq!(
            firewall.change(&Change::Block(rule), 0),
            Err(ChangeError::Refused(Outcome::NotOurs)),
            "the same name can't be used twice"
        );
        let undo = Change::Unblock(id);
        firewall.change(&undo, 0).unwrap();
        assert_eq!(firewall.blocks().unwrap(), []);
        assert_eq!(
            firewall.change(&undo, 0),
            Err(ChangeError::Refused(Outcome::NotOurs))
        );
    }
}
