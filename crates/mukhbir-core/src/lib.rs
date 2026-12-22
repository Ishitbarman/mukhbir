//! Shared logic for Mukhbir. Nothing in this crate asks the operating system about apps or
//! connections. The only files it opens are the history database and the location data.

mod connection;
mod history;
mod identity;
mod label;
mod location;
mod process;
mod script;
mod settings;
mod signature;
mod view;
mod wording;

pub use connection::{TcpConnection, TcpState, UdpListener};
pub use history::{
    AlertRow, Alerts, History, HistoryError, HistoryPage, KEEP_DAYS, KnownApp, Notice,
    SignatureRequest,
};
pub use label::{safe_label, safe_path};
pub use location::{Location, Locations};
pub use process::{ProcessInfo, Script, Snapshot};
pub use script::{ScriptHost, script_argument};
pub use settings::Settings;
pub use signature::Signature;
pub use view::{ConnectionRow, ListenerRow, Observed, connection_rows, listener_rows, observe};
