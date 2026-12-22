//! Shared logic for Mukhbir. Nothing in this crate talks to the operating system.

mod connection;
mod label;

pub use connection::{ConnectionRow, TcpConnection, TcpState, build_list};
pub use label::safe_label;
