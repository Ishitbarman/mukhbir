//! Everything the window is allowed to ask for.
//!
//! `async` runs these away from the main thread, so a slow answer can't freeze the window.

use std::sync::Arc;

use mukhbir_core::{Alerts, HistoryPage, Report, SavedRecording, Settings};
use tauri::{AppHandle, Manager, State, Window};

use crate::autostart;
use crate::blocks::{BlockedApps, Preview};
use crate::monitor::{LiveView, Monitor};
use crate::recorder::{Finished, Recordings, Status};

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
pub fn delete_everything(recordings: State<'_, Recordings>) -> Result<(), String> {
    recordings.delete_everything()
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

#[tauri::command(async)]
pub fn recording_status(recordings: State<'_, Recordings>) -> Status {
    recordings.status()
}

/// Windows asks the user first. It answers once the terminal is open.
#[tauri::command(async)]
pub fn start_recording(
    recordings: State<'_, Recordings>,
    window: Window,
    also_row: Option<String>,
) -> Result<(), String> {
    recordings.start(also_row.as_deref(), handle(&window))
}

#[tauri::command(async)]
pub fn stop_recording(recordings: State<'_, Recordings>) -> Result<Finished, String> {
    recordings.stop()
}

#[tauri::command(async)]
pub fn recordings(recordings: State<'_, Recordings>) -> Result<Vec<SavedRecording>, String> {
    recordings.list()
}

#[tauri::command(async)]
pub fn recording(recordings: State<'_, Recordings>, id: i64) -> Result<Report, String> {
    recordings.report(id)
}

/// Shows exactly what `export_recording` would save.
#[tauri::command(async)]
pub fn recording_text(recordings: State<'_, Recordings>, id: i64) -> Result<String, String> {
    recordings.text(id)
}

/// Saves it in Downloads and answers with the path. The window can't choose another place.
#[tauri::command(async)]
pub fn export_recording(
    app: AppHandle,
    recordings: State<'_, Recordings>,
    id: i64,
) -> Result<String, String> {
    let folder = app
        .path()
        .download_dir()
        .map_err(|error| error.to_string())?;
    let path = recordings.export(id, &folder)?;
    Ok(path.display().to_string())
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
