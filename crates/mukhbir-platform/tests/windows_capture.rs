//! Opens real connections inside this computer and checks that Windows reports them.
#![cfg(windows)]

use std::net::{SocketAddr, TcpListener, TcpStream};

use mukhbir_core::{TcpConnection, TcpState};
use mukhbir_platform::system_capture;

fn find(local: SocketAddr, remote: SocketAddr) -> Option<TcpConnection> {
    system_capture()
        .tcp_connections()
        .expect("read connections")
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
fn names_this_process() {
    let names = system_capture().process_names().expect("read processes");
    let own_path = std::env::current_exe().unwrap();
    let own_name = own_path.file_name().unwrap().to_string_lossy();
    assert_eq!(names[&std::process::id()], own_name);
}
