//! Starts recording, opens the window and connects the two.

// Without this, release builds would also open a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod monitor;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mukhbir_core::Locations;
use tauri::{App, Manager, Webview, Window, WindowEvent};

use monitor::Monitor;

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::live_view,
            commands::search_history,
            commands::delete_everything,
            commands::settings,
            commands::save_settings
        ])
        .setup(|app| {
            // The "local" folder, because the roaming one can be copied to other computers.
            let history_file = app.path().app_local_data_dir()?.join("history.db");
            let locations = Locations::open(&location_folder(app)?);
            let monitor = Arc::new(Monitor::new(history_file));
            app.manage(monitor.clone());
            std::thread::Builder::new()
                .name("monitor".into())
                .spawn(move || monitor.run(mukhbir_platform::system_capture(), &locations))?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Minimising and restoring arrive as size changes.
            if matches!(event, WindowEvent::Resized(_)) {
                pause_when_minimised(window);
            }
        })
        .run(tauri::generate_context!())
        .expect("Mukhbir could not start");
}

/// The page doesn't notice by itself that the window is minimised, and would go on drawing.
/// Hiding it inside the window makes it stop.
fn pause_when_minimised(window: &Window) {
    static PAUSED: AtomicBool = AtomicBool::new(false);
    let minimised = window.is_minimized().unwrap_or(false);
    if PAUSED.swap(minimised, Ordering::Relaxed) == minimised {
        return;
    }
    if let Some(page) = window.get_webview_window(window.label()) {
        let page: &Webview = page.as_ref();
        // If this fails, the page only uses more power than it needs to.
        let _ = if minimised { page.hide() } else { page.show() };
    }
}

/// While developing, the files are in the project folder. `npm run data` puts them there.
#[cfg(debug_assertions)]
fn location_folder(_: &App) -> tauri::Result<PathBuf> {
    Ok(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../data"
    )))
}

/// The installer will put them beside the app.
#[cfg(not(debug_assertions))]
fn location_folder(app: &App) -> tauri::Result<PathBuf> {
    Ok(app.path().resource_dir()?.join("data"))
}
