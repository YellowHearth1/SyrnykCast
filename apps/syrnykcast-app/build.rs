//! Generates the app's permissions. Every command is listed, so only windows that are granted it
//! may call it: remote channel pages are granted nothing.

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "channels",
        "add_channel",
        "remove_channel",
        "set_notify",
        "open_window",
        "show_page",
        "directory",
        "app_settings",
        "set_user_agent",
        "set_hidden",
        "set_region_closed",
        "system_locale",
    ]);
    if let Err(error) =
        tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
    {
        // A build script can only stop the build by failing.
        #[allow(clippy::panic)]
        {
            panic!("tauri-build failed: {error}");
        }
    }
}
