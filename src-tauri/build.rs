/// The window can call these and nothing else.
const COMMANDS: &[&str] = &[
    "live_view",
    "search_history",
    "delete_everything",
    "settings",
    "save_settings",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("the Tauri build step failed");
}
