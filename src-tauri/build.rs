/// The window can call these and nothing else.
const COMMANDS: &[&str] = &[
    "live_view",
    "search_history",
    "delete_everything",
    "settings",
    "save_settings",
    "alerts",
    "dismiss_alerts",
    "mute_app",
    "blocked_apps",
    "preview_block",
    "block_app",
    "unblock_app",
    "recording_status",
    "start_recording",
    "stop_recording",
    "recordings",
    "recording",
    "recording_text",
    "export_recording",
    "start_with_windows",
    "set_start_with_windows",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("the Tauri build step failed");
}
