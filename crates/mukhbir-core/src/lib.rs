//! Shared logic for Mukhbir. Nothing in this crate asks the operating system about apps or
//! connections. The only files it opens are the history database and the location data.

mod block;
mod connection;
mod history;
mod identity;
mod label;
mod location;
mod process;
mod recording;
mod script;
mod settings;
mod signature;
mod view;
mod wording;

pub use block::{block_failed_notice, block_status, block_warnings, file_name};
pub use connection::{TcpConnection, TcpState, UdpListener};
pub use history::{
    ActiveBlock, AlertRow, Alerts, BlockFacts, History, HistoryError, HistoryPage, KEEP_DAYS,
    KnownApp, Notice, SavedRecording, SignatureRequest,
};
pub use identity::same_file;
pub use label::{safe_label, safe_path};
pub use location::{Location, Locations};
pub use process::{ProcessInfo, Script, Snapshot};
pub use recording::{Known, Linked, ProcessId, Recording, Report, Server, TreeProcess, Unrelated};
pub use script::{ScriptHost, script_argument};
pub use settings::Settings;
pub use signature::Signature;
pub use view::{ConnectionRow, ListenerRow, Observed, connection_rows, listener_rows, observe};
