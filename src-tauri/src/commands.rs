//! Everything the window is allowed to ask for.
//!
//! `async` runs these away from the main thread, so a slow answer can't freeze the window.

use std::sync::Arc;

use mukhbir_core::HistoryPage;
use tauri::State;

use crate::monitor::{LiveView, Monitor};

#[tauri::command(async)]
pub fn live_view(monitor: State<'_, Arc<Monitor>>) -> Result<Option<LiveView>, String> {
    monitor.live()
}

#[tauri::command(async)]
pub fn search_history(
    monitor: State<'_, Arc<Monitor>>,
    text: String,
    hide_home_network: bool,
) -> Result<HistoryPage, String> {
    monitor.search(&text, hide_home_network)
}

/// The window asks "are you sure?" first.
#[tauri::command(async)]
pub fn delete_everything(monitor: State<'_, Arc<Monitor>>) -> Result<(), String> {
    monitor.delete_everything()
}
