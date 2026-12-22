//! Everything the window is allowed to ask for.
//!
//! `async` runs these away from the main thread, so a slow answer can't freeze the window.

use std::sync::Arc;

use mukhbir_core::{Alerts, HistoryPage, Settings};
use tauri::{AppHandle, State};

use crate::autostart;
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

#[tauri::command(async)]
pub fn settings(monitor: State<'_, Arc<Monitor>>) -> Result<Settings, String> {
    monitor.settings()
}

#[tauri::command(async)]
pub fn save_settings(monitor: State<'_, Arc<Monitor>>, settings: Settings) -> Result<(), String> {
    monitor.save_settings(settings)
}

#[tauri::command(async)]
pub fn alerts(monitor: State<'_, Arc<Monitor>>) -> Result<Alerts, String> {
    monitor.alerts()
}

/// Without an ID, it dismisses all of them.
#[tauri::command(async)]
pub fn dismiss_alerts(monitor: State<'_, Arc<Monitor>>, id: Option<i64>) -> Result<(), String> {
    monitor.dismiss_alerts(id)
}

#[tauri::command(async)]
pub fn mute_app(monitor: State<'_, Arc<Monitor>>, app_id: i64, muted: bool) -> Result<(), String> {
    monitor.mute_app(app_id, muted)
}

/// `None` when this copy isn't installed.
#[tauri::command(async)]
pub fn start_with_windows(app: AppHandle) -> Result<Option<bool>, String> {
    autostart::is_on(&app)
}

#[tauri::command(async)]
pub fn set_start_with_windows(app: AppHandle, on: bool) -> Result<(), String> {
    autostart::set(&app, on)
}
