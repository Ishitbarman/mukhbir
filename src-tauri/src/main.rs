//! Opens the window and connects it to the code that reads connections.

// Without this, release builds would also open a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

fn main() {
    tauri::Builder::default()
        .manage(commands::SystemCapture(mukhbir_platform::system_capture()))
        .invoke_handler(tauri::generate_handler![commands::list_connections])
        .run(tauri::generate_context!())
        .expect("Mukhbir could not start");
}
