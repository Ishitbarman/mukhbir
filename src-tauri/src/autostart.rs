//! Starting together with Windows. It's off until the user turns it on.

use tauri::plugin::TauriPlugin;
use tauri::{AppHandle, Runtime};
use tauri_plugin_autostart::ManagerExt;

/// Windows passes this to Mukhbir when it starts it. The window then stays closed.
pub const IN_TRAY: &str = "--in-tray";

pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    tauri_plugin_autostart::Builder::new()
        .args([IN_TRAY])
        .build()
}

/// A copy built from source can move or disappear, so Windows shouldn't start it.
fn is_installed() -> bool {
    let is_build_folder = |path: std::path::PathBuf| {
        path.parent().is_some_and(|folder| {
            folder.ends_with("target/debug") || folder.ends_with("target/release")
        })
    };
    std::env::current_exe().is_ok_and(|path| !is_build_folder(path))
}

pub fn is_on(app: &AppHandle) -> Result<Option<bool>, String> {
    if !is_installed() {
        return Ok(None);
    }
    let is_on = app.autolaunch().is_enabled();
    is_on.map(Some).map_err(|error| error.to_string())
}

pub fn set(app: &AppHandle, on: bool) -> Result<(), String> {
    if !is_installed() {
        return Err("only the installed app can start with Windows".into());
    }
    let autostart = app.autolaunch();
    let result = if on {
        autostart.enable()
    } else {
        autostart.disable()
    };
    result.map_err(|error| error.to_string())
}
