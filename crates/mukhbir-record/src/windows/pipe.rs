//! Two one-way pipes between the app and the helper. Each side checks who is at the other end.
//!
//! They are separate because one Windows pipe can't be read and written at the same moment
//! without much more code.

use std::fs::File;
use std::io::{BufReader, Error, ErrorKind, Read, Result, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, Instant};

use mukhbir_ipc::Message;
use windows::Win32::Foundation::{
    ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
    LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_SHARE_NONE, GetDriveTypeW, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
    PIPE_NOWAIT, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    SetNamedPipeHandleState,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, Owned, PWSTR};

use super::processes;
use crate::{Channel, Order};

const BUFFER: u32 = 1024 * 1024;
/// Far more than a list of every process needs.
const MAX_MESSAGE: u32 = 16 * 1024 * 1024;

/// The app's ends, before the helper has arrived.
pub struct Pipes {
    pub channel: Channel,
    messages: File,
    orders: File,
}

fn names(channel: &Channel) -> [HSTRING; 2] {
    // The dot means this computer.
    let name = |what| HSTRING::from(format!(r"\\.\pipe\mukhbir-{}-{what}", channel.as_str()));
    [name("messages"), name("orders")]
}

impl Pipes {
    pub fn create() -> Result<Self> {
        let mut bytes = [0; 16];
        // SAFETY: the buffer is writable, and this option needs no algorithm.
        unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok()?;
        let text: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let channel = Channel::parse(&text).ok_or(ErrorKind::InvalidData)?;
        let [messages, orders] = names(&channel);
        Ok(Self {
            messages: create(&messages)?,
            orders: create(&orders)?,
            channel,
        })
    }

    /// Waits for the helper that we started. `helper` is its process ID.
    pub fn accept(self, helper: u32, patience: Duration) -> Result<(Receiver, OrderSender)> {
        let until = Instant::now() + patience;
        for pipe in [&self.messages, &self.orders] {
            wait_for_client(pipe, until)?;
            let mut client = 0;
            // SAFETY: the pipe is open, and `client` is writable.
            unsafe { GetNamedPipeClientProcessId(handle(pipe), &mut client) }?;
            if client != helper {
                return Err(wrong("another program answered instead of the helper"));
            }
        }
        Ok((
            Receiver(BufReader::new(self.messages)),
            OrderSender(self.orders),
        ))
    }
}

fn wait_for_client(pipe: &File, until: Instant) -> Result<()> {
    loop {
        // SAFETY: the pipe is open. It was made with PIPE_NOWAIT, so this returns at once.
        match unsafe { ConnectNamedPipe(handle(pipe), None) } {
            Err(error) if error.code() == ERROR_PIPE_CONNECTED.to_hresult() => break,
            _ if Instant::now() > until => return Err(ErrorKind::TimedOut.into()),
            _ => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    let mode = PIPE_READMODE_BYTE | PIPE_WAIT;
    // SAFETY: the pipe is open, and `mode` outlives the call.
    unsafe { SetNamedPipeHandleState(handle(pipe), Some(&mode), None, None) }?;
    Ok(())
}

fn create(name: &HSTRING) -> Result<File> {
    // Only you and admins. The helper is an admin, and may be another user's.
    let rules = HSTRING::from(format!("D:P(A;;FA;;;BA)(A;;FA;;;{})", user()?));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the text ends with a zero. Windows allocates the result, which we free below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &rules,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    }?;
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: false.into(),
    };
    // SAFETY: the name and the rules outlive the call.
    let pipe = unsafe {
        CreateNamedPipeW(
            name,
            // Our end can do both, because Windows wants that before it lets us change how the pipe
            // waits. The helper opens each one in one direction. The second option fails if someone
            // else already has a pipe with this name.
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            BUFFER,
            BUFFER,
            0,
            Some(&security),
        )
    };
    let error = Error::last_os_error();
    // SAFETY: Windows allocated it for us, and nothing uses it any more.
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    if pipe == INVALID_HANDLE_VALUE {
        return Err(error);
    }
    // SAFETY: the handle is new, and only this `File` owns it.
    Ok(unsafe { File::from_raw_handle(pipe.0) })
}

/// The user's ID, as Windows writes it in security rules.
fn user() -> Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: `token` is writable, and `Owned` closes it.
    let token = unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        Owned::new(token)
    };
    // Aligned for the structure that Windows writes at its start.
    let mut buffer = [0_u64; 32];
    let size = size_of_val(&buffer) as u32;
    let mut used = 0;
    // SAFETY: the buffer is writable for `size` bytes. On success it starts with a TOKEN_USER,
    // whose ID points into the same buffer.
    unsafe {
        let start = buffer.as_mut_ptr().cast();
        GetTokenInformation(*token, TokenUser, Some(start), size, &mut used)?;
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        let mut text = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut text)?;
        let copy = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        copy.map_err(|_| wrong("the user ID can't be read"))
    }
}

/// The helper's ends. Refuses anything but the app that was installed beside it.
pub fn connect(channel: &Channel) -> Result<(Sender, OrderReceiver)> {
    let app = std::env::current_exe()?.with_file_name("mukhbir.exe");
    let [messages, orders] = names(channel);
    let messages = open(&messages, GENERIC_WRITE.0, &app)?;
    let orders = open(&orders, GENERIC_READ.0, &app)?;
    Ok((Sender(messages), OrderReceiver(orders)))
}

fn open(name: &HSTRING, access: u32, app: &Path) -> Result<File> {
    // SAFETY: the name outlives the call. The app may see who we are, but can't act as us.
    let pipe = unsafe {
        CreateFileW(
            name,
            access,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            None,
        )
    }?;
    // SAFETY: the handle is new, and only this `File` owns it.
    let pipe = unsafe { File::from_raw_handle(pipe.0) };
    let mut server = 0;
    // SAFETY: the pipe is open, and `server` is writable.
    unsafe { GetNamedPipeServerProcessId(handle(&pipe), &mut server) }?;
    let program = processes::open(server).and_then(|process| processes::path(*process));
    let program = program.map(PathBuf::from).ok_or(ErrorKind::NotFound)?;
    if !is_on_a_local_drive(&program) || program.canonicalize()? != app.canonicalize()? {
        return Err(wrong("the pipe belongs to another program"));
    }
    Ok(pipe)
}

/// Must be checked before touching the path. Just looking at `\\server\share\a.js` would make
/// us connect to that server and sign in to it.
pub fn is_on_a_local_drive(path: &Path) -> bool {
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const RAM_DISK: u32 = 6;
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return false;
    };
    let (Prefix::Disk(letter), Some(Component::RootDir)) = (prefix.kind(), parts.next()) else {
        return false;
    };
    let drive = HSTRING::from(format!("{}:\\", char::from(letter)));
    // SAFETY: `drive` is zero-terminated text that outlives the call.
    let kind = unsafe { GetDriveTypeW(&drive) };
    matches!(kind, REMOVABLE | FIXED | RAM_DISK)
}

fn handle(pipe: &File) -> HANDLE {
    HANDLE(pipe.as_raw_handle())
}

fn wrong(what: &'static str) -> Error {
    Error::new(ErrorKind::PermissionDenied, what)
}

pub struct Sender(File);

impl Sender {
    pub fn send(&mut self, message: &Message) -> Result<()> {
        let body = serde_json::to_vec(message)?;
        let mut all = (body.len() as u32).to_le_bytes().to_vec();
        all.extend(body);
        self.0.write_all(&all)
    }
}

pub struct Receiver(BufReader<File>);

impl Receiver {
    /// Waits for the next message. Fails when the helper has gone.
    pub fn receive(&mut self) -> Result<Message> {
        let mut length = [0; 4];
        self.0.read_exact(&mut length)?;
        let length = u32::from_le_bytes(length);
        if length > MAX_MESSAGE {
            return Err(ErrorKind::InvalidData.into());
        }
        let mut body = vec![0; length as usize];
        self.0.read_exact(&mut body)?;
        Ok(serde_json::from_slice(&body)?)
    }
}

pub struct OrderSender(File);

impl OrderSender {
    pub fn send(&mut self, order: Order) -> Result<()> {
        self.0.write_all(&[order.byte()])
    }
}

pub struct OrderReceiver(File);

impl OrderReceiver {
    /// `None` when the app has gone, or says something we don't know.
    pub fn receive(&mut self) -> Option<Order> {
        let mut byte = [0];
        self.0.read_exact(&mut byte).ok()?;
        Order::from_byte(byte[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(name: &HSTRING, access: u32) -> Result<File> {
        open(name, access, &std::env::current_exe().unwrap())
    }

    #[test]
    fn messages_and_orders_arrive() {
        let pipes = Pipes::create().unwrap();
        let [messages, orders] = names(&pipes.channel);
        let mut sender = Sender(client(&messages, GENERIC_WRITE.0).unwrap());
        let mut their_orders = OrderReceiver(client(&orders, GENERIC_READ.0).unwrap());
        let us = std::process::id();
        let (mut receiver, mut our_orders) = pipes.accept(us, Duration::from_secs(5)).unwrap();
        sender.send(&Message::Listening).unwrap();
        assert_eq!(receiver.receive().unwrap(), Message::Listening);
        our_orders.send(Order::Stop).unwrap();
        assert_eq!(their_orders.receive(), Some(Order::Stop));
        // Each side notices when the other one has gone.
        drop(sender);
        assert!(receiver.receive().is_err());
        drop(our_orders);
        assert_eq!(their_orders.receive(), None);
    }

    #[test]
    fn network_paths_are_never_opened() {
        for path in [
            r"\\server\share\a.exe",
            r"\\?\UNC\server\share\a.exe",
            r"C:a.exe",
            "a.exe",
        ] {
            assert!(!is_on_a_local_drive(Path::new(path)), "{path}");
        }
        assert!(is_on_a_local_drive(&std::env::current_exe().unwrap()));
    }

    #[test]
    fn another_program_is_refused() {
        let pipes = Pipes::create().unwrap();
        let [messages, orders] = names(&pipes.channel);
        let _a = client(&messages, GENERIC_WRITE.0).unwrap();
        let _b = client(&orders, GENERIC_READ.0).unwrap();
        let not_us = std::process::id() + 4;
        let refused = pipes.accept(not_us, Duration::from_secs(5)).err().unwrap();
        // The exact words, because Windows can deny access for other reasons too.
        assert_eq!(
            refused.to_string(),
            "another program answered instead of the helper"
        );
    }

    #[test]
    fn the_helper_refuses_a_pipe_of_another_program() {
        let pipes = Pipes::create().unwrap();
        let [messages, _] = names(&pipes.channel);
        let other = Path::new(r"C:\Windows\System32\curl.exe");
        let refused = open(&messages, GENERIC_WRITE.0, other).err().unwrap();
        assert_eq!(refused.to_string(), "the pipe belongs to another program");
    }

    #[test]
    fn gives_up_when_nobody_comes() {
        let pipes = Pipes::create().unwrap();
        let error = pipes.accept(1, Duration::from_millis(50)).err().unwrap();
        assert_eq!(error.kind(), ErrorKind::TimedOut);
    }

    #[test]
    fn nobody_can_take_the_name_twice() {
        let pipes = Pipes::create().unwrap();
        let [messages, _] = names(&pipes.channel);
        assert!(create(&messages).is_err());
    }
}
