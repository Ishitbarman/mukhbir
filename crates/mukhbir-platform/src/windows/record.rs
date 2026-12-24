//! The Windows side of a recording: the helper, our own test, and the terminal.

use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::sync_channel;
use std::time::Duration;

use mukhbir_core::{ProcessId, ProcessInfo, Script, ScriptHost};
use mukhbir_ipc::Running;
use mukhbir_record::Pipes;
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, GetCurrentProcess, GetProcessId, GetProcessTimes, OpenProcessToken,
};
use windows::core::Owned;

use super::firewall::{installed_helper, start_as_admin};
use super::{details, now_ms, scripts, services};
use crate::recording::{Computer, Line, LiveRecording, SelfTest, begin};
use crate::{ChangeError, RecordError, Recorder};

/// The word that makes Mukhbir act as its own test program.
const SELF_TEST: &str = "--self-test";
/// The helper starts in well under a second once the user has said yes.
const PATIENCE: Duration = Duration::from_secs(10);
/// Messages may wait here while we look up a script. The helper has a much larger queue.
const WAITING: usize = 10_000;

/// Opens PowerShell with these arguments. The app uses none. Tests type their commands here.
#[derive(Default)]
pub struct WindowsRecorder {
    pub terminal_args: Vec<String>,
}

impl Recorder for WindowsRecorder {
    fn can_record(&self) -> Result<(), RecordError> {
        // The terminal would get the same rights, and so would everything you install in it.
        if is_admin() {
            return Err(RecordError::AlreadyAdmin);
        }
        installed_helper()
            .map(|_| ())
            .ok_or(RecordError::NotInstalled)
    }

    fn start(&self, also: Option<&str>, window: isize) -> Result<LiveRecording, RecordError> {
        self.can_record()?;
        self.start_unchecked(also, window)
    }
}

impl WindowsRecorder {
    /// Only for tests on throwaway computers, where everything already runs as admin.
    pub fn start_unchecked(
        &self,
        also: Option<&str>,
        window: isize,
    ) -> Result<LiveRecording, RecordError> {
        let helper = installed_helper().ok_or(RecordError::NotInstalled)?;
        let pipes = Pipes::create().map_err(|error| RecordError::Pipe(error.to_string()))?;
        let request = format!("record {}", pipes.channel.as_str());
        // On its own thread, because the question needs a special mode of COM.
        let started = std::thread::spawn(move || {
            // SAFETY: `start_as_admin` hands over a handle that nothing else owns.
            start_as_admin(&helper, &request, window)
                .map(|process| unsafe { OwnedHandle::from_raw_handle(process.0) })
        });
        let process = started.join().map_err(|_| RecordError::NoAnswer)??;
        // SAFETY: the handle is open.
        let pid = unsafe { GetProcessId(HANDLE(process.as_raw_handle())) };
        let (mut receiver, mut orders) = pipes
            .accept(pid, PATIENCE)
            .map_err(|error| RecordError::Pipe(error.to_string()))?;

        let (sender, messages) = sync_channel(WAITING);
        std::thread::spawn(move || {
            while let Ok(message) = receiver.receive() {
                if sender.send(message).is_err() {
                    break;
                }
            }
        });
        let line = Line {
            messages,
            order: Box::new(move |order| orders.send(order).is_ok()),
        };
        let terminal_args = self.terminal_args.clone();
        begin(line, WindowsComputer { terminal_args }, also)
    }
}

impl From<ChangeError> for RecordError {
    fn from(error: ChangeError) -> Self {
        match error {
            ChangeError::Declined => Self::Declined,
            ChangeError::NotInstalled => Self::NotInstalled,
            ChangeError::NotStarted(code) => Self::NotStarted(code),
            ChangeError::NoAnswer | ChangeError::Refused(_) => Self::NoAnswer,
        }
    }
}

struct WindowsComputer {
    terminal_args: Vec<String>,
}

impl Computer for WindowsComputer {
    fn self_test(&self) -> Result<SelfTest, RecordError> {
        let failed = |error: std::io::Error| RecordError::SelfTest(error.to_string());
        // Only programs on this computer can reach it, and it closes right after.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed)?;
        let address = listener.local_addr().map_err(failed)?;
        let mut child = Command::new(std::env::current_exe().map_err(failed)?)
            .args([SELF_TEST, &address.port().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        let process = id(&child)?;
        child.wait().map_err(failed)?;
        Ok(SelfTest { process, address })
    }

    fn open_terminal(&self) -> Result<ProcessId, RecordError> {
        let failed = |error: std::io::Error| RecordError::Terminal(error.to_string());
        // The full path, so that no other `powershell.exe` can take its place. Windows Terminal
        // would hand the work to a window that's already open, outside the recording.
        let program = system_folder()
            .ok_or(RecordError::Terminal("Windows' folder wasn't found".into()))?
            .join(r"WindowsPowerShell\v1.0\powershell.exe");
        let mut command = Command::new(program);
        command
            .arg("-NoLogo")
            .args(&self.terminal_args)
            .creation_flags(CREATE_NEW_CONSOLE.0);
        if let Some(home) = std::env::home_dir() {
            command.current_dir(home);
        }
        id(&command.spawn().map_err(failed)?)
    }

    fn details(&self, processes: &[Running]) -> Vec<(ProcessId, ProcessInfo)> {
        let name = |process: &Running| process.program.rsplit('\\').next().map(str::to_lowercase);
        let is_service = |process: &&Running| name(process).as_deref() == Some("svchost.exe");
        let mut services = match processes.iter().any(|process| is_service(&process)) {
            true => services::by_process(),
            false => Default::default(),
        };
        let describe = |process: &Running| {
            let name = name(process)?;
            let services = services.remove(&process.pid).unwrap_or_default();
            let script = match ScriptHost::from_name(&name) {
                Some(_) => {
                    let started = details::steps_to_unix_ms(process.created);
                    scripts::identify(&name, process.pid, started)?
                }
                None if services.is_empty() => return None,
                None => Script::NotAHost,
            };
            let info = ProcessInfo {
                name,
                services,
                script,
                ..Default::default()
            };
            Some(((process.pid, process.created), info))
        };
        processes.iter().filter_map(describe).collect()
    }

    fn now_ms(&self) -> i64 {
        now_ms()
    }
}

/// The process ID and creation time, in the same unit as the events.
fn id(child: &Child) -> Result<ProcessId, RecordError> {
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    let handle = HANDLE(child.as_raw_handle());
    // SAFETY: the handle is open as long as `child` lives, and all four times are writable.
    unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) }
        .map_err(|error| RecordError::SelfTest(error.message()))?;
    Ok((child.id(), details::steps(created)))
}

fn system_folder() -> Option<PathBuf> {
    let mut buffer = [0_u16; 260];
    // SAFETY: the buffer is writable, and Windows is told its size.
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    let path = buffer.get(..length).filter(|path| !path.is_empty())?;
    Some(String::from_utf16_lossy(path).into())
}

fn is_admin() -> bool {
    let mut token = HANDLE::default();
    let mut elevation = TOKEN_ELEVATION::default();
    let mut used = 0;
    let size = size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: both outputs are writable and as large as we say. `Owned` closes the token.
    let known = unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).and_then(|()| {
            let token = Owned::new(token);
            let result = (&raw mut elevation).cast();
            GetTokenInformation(*token, TokenElevation, Some(result), size, &mut used)
        })
    };
    // If we can't tell, don't risk it.
    known.is_err() || elevation.TokenIsElevated != 0
}

/// Mukhbir starts itself like this to prove that events arrive. Call it before anything else.
/// Returns true if this process was only for that.
pub fn ran_self_test() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(SELF_TEST) {
        return false;
    }
    if let Some(port) = args.next().and_then(|port| port.parse().ok()) {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        let _ = TcpStream::connect_timeout(&address, Duration::from_secs(5));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_that_is_not_installed_cannot_record() {
        let error = WindowsRecorder::default().start(None, 0).err().unwrap();
        // GitHub's computer runs everything as admin.
        assert!(matches!(
            error,
            RecordError::NotInstalled | RecordError::AlreadyAdmin
        ));
    }

    #[test]
    fn finds_powershell() {
        let program = system_folder()
            .unwrap()
            .join(r"WindowsPowerShell\v1.0\powershell.exe");
        assert!(program.is_file());
    }
}
