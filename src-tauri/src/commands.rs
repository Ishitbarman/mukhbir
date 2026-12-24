//! Everything the window is allowed to ask for.
//!
//! `async` runs these away from the main thread, so a slow answer can't freeze the window.

use std::sync::Arc;

use mukhbir_core::{Alerts, HistoryPage, Settings};
use tauri::{AppHandle, State, Window};

use crate::autostart;
use crate::blocks::{BlockedApps, Preview};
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

#[tauri::command(async)]
pub fn blocked_apps(monitor: State<'_, Arc<Monitor>>) -> Result<BlockedApps, String> {
    monitor.blocked_apps()
}

/// Changes nothing. It answers with the exact rule that `block_app` would add.
#[tauri::command(async)]
pub fn preview_block(monitor: State<'_, Arc<Monitor>>, row_id: String) -> Result<Preview, String> {
    monitor.preview_block(&row_id)
}

/// Windows asks the user first.
#[tauri::command(async)]
pub fn block_app(
    monitor: State<'_, Arc<Monitor>>,
    window: Window,
    id: String,
) -> Result<(), String> {
    monitor.blocks.block(&id, handle(&window))
}

/// Windows asks the user first.
#[tauri::command(async)]
pub fn unblock_app(
    monitor: State<'_, Arc<Monitor>>,
    window: Window,
    id: String,
) -> Result<(), String> {
    monitor.blocks.unblock(&id, handle(&window))
}

/// Without it, the question from Windows could open behind the window.
#[cfg(windows)]
fn handle(window: &Window) -> isize {
    window.hwnd().map_or(0, |handle| handle.0 as isize)
}

#[cfg(not(windows))]
fn handle(_: &Window) -> isize {
    0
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
