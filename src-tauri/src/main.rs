//! Starts recording, opens the window and connects the two.

// Without this, release builds would also open a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod blocks;
mod commands;
mod monitor;
mod recorder;
mod window;

use std::path::PathBuf;
use std::sync::Arc;

use mukhbir_core::Locations;
use tauri::{App, Manager};

use monitor::Monitor;
use recorder::Recordings;

fn main() {
    // Install Watch starts Mukhbir once more to test itself. That one needs no window.
    #[cfg(windows)]
    if mukhbir_platform::ran_self_test() {
        return;
    }
    tauri::Builder::default()
        // Must come first. A second start only opens the window of the first one.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            window::show(app)
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(autostart::plugin())
        .invoke_handler(tauri::generate_handler![
            commands::live_view,
            commands::search_history,
            commands::delete_everything,
            commands::settings,
            commands::save_settings,
            commands::alerts,
            commands::dismiss_alerts,
            commands::mute_app,
            commands::blocked_apps,
            commands::preview_block,
            commands::block_app,
            commands::unblock_app,
            commands::recording_status,
            commands::start_recording,
            commands::stop_recording,
            commands::recordings,
            commands::recording,
            commands::recording_text,
            commands::export_recording,
            commands::start_with_windows,
            commands::set_start_with_windows
        ])
        .setup(|app| {
            // The "local" folder, because the roaming one can be copied to other computers.
            let history_file = app.path().app_local_data_dir()?.join("history.db");
            let locations = Arc::new(Locations::open(&location_folder(app)?));
            let (monitor, requests) =
                Monitor::new(history_file, mukhbir_platform::system_firewall());
            let monitor = Arc::new(monitor);
            app.manage(monitor.clone());
            app.manage(Recordings::new(
                mukhbir_platform::system_recorder(),
                monitor.clone(),
                locations.clone(),
            ));

            window::add_tray_icon(app)?;
            window::open_alerts_on_click(app, monitor.clone())?;
            if std::env::args().any(|argument| argument == autostart::IN_TRAY) {
                window::stay_in_tray(app.handle());
            } else {
                window::show(app.handle());
            }

            let checker = monitor.clone();
            std::thread::Builder::new()
                .name("signatures".into())
                .spawn(move || {
                    let signatures = mukhbir_platform::system_signatures();
                    checker.check_signatures(requests, signatures.as_ref());
                })?;
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("monitor".into())
                .spawn(move || {
                    let capture = mukhbir_platform::system_capture();
                    monitor.run(capture, &locations, |notice| {
                        window::notify(&handle, notice)
                    });
                })?;
            Ok(())
        })
        .on_window_event(window::on_event)
        .run(tauri::generate_context!())
        .expect("Mukhbir could not start");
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
