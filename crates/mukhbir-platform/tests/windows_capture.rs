//! Opens real connections inside this computer and checks that Windows reports them.
#![cfg(windows)]

use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};

use mukhbir_core::{Script, Snapshot, TcpConnection, TcpState};
use mukhbir_platform::system_capture;

fn snapshot() -> Snapshot {
    system_capture().snapshot().expect("read connections")
}

fn find(local: SocketAddr, remote: SocketAddr) -> Option<TcpConnection> {
    snapshot()
        .connections
        .into_iter()
        .find(|connection| connection.local == local && connection.remote == remote)
}

fn finds_own_connection(address: &str) {
    let listener = TcpListener::bind(address).expect("listen");
    let stream = TcpStream::connect(listener.local_addr().unwrap()).expect("connect");
    let (local, remote) = (stream.local_addr().unwrap(), stream.peer_addr().unwrap());

    let found = find(local, remote).expect("our connection is listed");
    assert_eq!(found.pid, std::process::id());
    assert_eq!(found.state, TcpState::Established);
}

#[test]
fn finds_a_real_ipv4_connection() {
    finds_own_connection("127.0.0.1:0");
}

#[test]
fn finds_a_real_ipv6_connection() {
    finds_own_connection("[::1]:0");
}

#[test]
fn a_closed_connection_is_no_longer_established() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("listen");
    let stream = TcpStream::connect(listener.local_addr().unwrap()).expect("connect");
    let (accepted, _) = listener.accept().expect("accept");
    let (local, remote) = (stream.local_addr().unwrap(), stream.peer_addr().unwrap());
    drop(stream);
    drop(accepted);

    let state = find(local, remote).map(|connection| connection.state);
    assert_ne!(state, Some(TcpState::Established));
}

#[test]
fn describes_this_process_and_its_udp_port() {
    let socket = UdpSocket::bind("127.0.0.1:0").expect("listen");
    let snapshot = snapshot();
    let pid = std::process::id();

    let local = socket.local_addr().unwrap();
    assert!(
        snapshot
            .listeners
            .iter()
            .any(|item| item.pid == pid && item.local == local)
    );

    let own_path = std::env::current_exe().unwrap();
    let process = &snapshot.processes[&pid];
    assert_eq!(
        process.name,
        own_path.file_name().unwrap().to_string_lossy()
    );
    assert_eq!(process.path.as_deref(), Some(&*own_path.to_string_lossy()));
    assert_eq!(process.script, Script::NotAHost);
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
    let age = now - process.started.unwrap();
    assert!((0..600_000).contains(&age), "started {age} ms ago");
}

#[test]
fn names_a_windows_service() {
    // Every Windows computer runs services inside `svchost.exe`, and some wait for UDP.
    let snapshot = snapshot();
    let named = snapshot
        .processes
        .values()
        .filter(|process| process.name.eq_ignore_ascii_case("svchost.exe"))
        .filter(|process| !process.services.is_empty())
        .count();
    assert!(named > 0);
}

/// Starts a real PowerShell that runs a script, and one that runs typed-in code.
#[test]
fn identifies_a_real_script() {
    let folder = tempfile::tempdir().unwrap();
    let code = "$u = [Net.Sockets.UdpClient]::new(0); 'ready'; [Console]::In.ReadLine()";
    let script = folder.path().join("demo script.ps1");
    std::fs::write(&script, code).unwrap();

    let started_with = |args: &[&str]| {
        use std::io::{BufRead, BufReader};
        use std::process::{Command, Stdio};
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass"])
            .args(args)
            .current_dir(folder.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start PowerShell");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let found = snapshot().processes.get(&child.id()).cloned();
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(line.trim(), "ready");
        found.expect("PowerShell is listed").script
    };

    let Script::Identified { path, package } = started_with(&["-File", "demo script.ps1"]) else {
        panic!("the script was not identified");
    };
    assert_eq!(std::path::Path::new(&path).file_name(), script.file_name());
    assert_eq!(package, None);
    assert_eq!(started_with(&["-Command", code]), Script::NotIdentified);
}
