//! UnifiedPush for the SyrnykCast app on Android (requirement В-456).
//!
//! The app follows channels without an account and asks their sites every minute whether a
//! stream started, but Android stops apps in the background. With UnifiedPush the site itself
//! tells the phone, through the distributor the person chose (ntfy, NextPush and others), and no
//! Google service is involved. Each site gets its own registration, because each site signs its
//! notices with its own key (VAPID).
//!
//! The Kotlin side (`android/`) does the work that must happen while the app is closed: it gives
//! the address to the site, sends back the confirmation code and shows the notice. Rust only asks
//! it to register or unregister a site. On other systems the plugin does nothing.

use tauri::Runtime;
use tauri::plugin::{Builder, TauriPlugin};

#[cfg(target_os = "android")]
mod android;

#[cfg(target_os = "android")]
pub use android::UnifiedPush;

/// The plugin; on Android it also puts [`UnifiedPush`] into the app's state.
#[must_use]
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("unifiedpush")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                let handle = api.register_android_plugin(android::PACKAGE, "UnifiedPushPlugin")?;
                app.manage(UnifiedPush(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}
