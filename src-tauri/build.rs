fn main() {
    // Listing commands here means the window can call these and nothing else.
    let commands = tauri_build::AppManifest::new().commands(&["list_connections"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))
        .expect("the Tauri build step failed");
}
