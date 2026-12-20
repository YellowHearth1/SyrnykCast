//! Stream notices through UnifiedPush on Android (requirement В-456).
//!
//! When notifications for a SyrnykCast channel are on, the app registers the channel's site with
//! the person's UnifiedPush distributor (ntfy, NextPush and others), so the site tells the phone
//! about a stream even while Android keeps the app asleep. While the app runs and polls, it leaves
//! those channels to UnifiedPush, so nobody gets the same notice twice. Elsewhere nothing changes:
//! the desktop app polls as before.

use tauri::AppHandle;

/// What a site says about notifications (`GET /api/v1/push`).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
#[derive(serde::Deserialize)]
struct SitePush {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    apps: bool,
    #[serde(default)]
    key: Option<String>,
}

/// True when the site will tell the phone about streams itself.
pub(crate) fn site_notifies(app: &AppHandle, base: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        app.try_state::<tauri_plugin_unifiedpush::UnifiedPush<tauri::Wry>>()
            .is_some_and(|push| push.registered(base))
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (app, base);
        false
    }
}

/// Registers or unregisters the channel's site after its notifications were switched.
pub(crate) fn notify_changed(app: &AppHandle, http: &reqwest::Client, base: &str, notify: bool) {
    #[cfg(target_os = "android")]
    {
        let (app, http, base) = (app.clone(), http.clone(), base.to_owned());
        tauri::async_runtime::spawn(async move {
            if notify {
                register(app, http, base).await;
            } else {
                unregister(app, base).await;
            }
        });
    }
    #[cfg(not(target_os = "android"))]
    let _ = (app, http, base, notify);
}

/// Registers the sites of channels with notifications on that have no address yet, for example
/// after an update of the app.
pub(crate) fn catch_up(app: &AppHandle, http: &reqwest::Client, bases: Vec<String>) {
    for base in bases {
        if !site_notifies(app, &base) {
            notify_changed(app, http, &base, true);
        }
    }
}

#[cfg(target_os = "android")]
async fn register(app: AppHandle, http: reqwest::Client, base: String) {
    use tauri::Manager;
    let Ok(body) = crate::fetch(&http, &format!("{base}/api/v1/push")).await else {
        return;
    };
    let Ok(site) = serde_json::from_slice::<SitePush>(&body) else {
        return;
    };
    // A site that switched apps off keeps the app's own polling.
    let Some(key) = site.key.filter(|_| site.enabled && site.apps) else {
        return;
    };
    // The plugin may wait for the person to pick a distributor, so it runs off the async threads.
    let requested = tauri::async_runtime::spawn_blocking(move || {
        app.try_state::<tauri_plugin_unifiedpush::UnifiedPush<tauri::Wry>>()
            .map(|push| push.register(&base, &key))
    })
    .await;
    if let Ok(Some(Err(error))) = requested {
        eprintln!("UnifiedPush: {error}");
    }
}

#[cfg(target_os = "android")]
async fn unregister(app: AppHandle, base: String) {
    use tauri::Manager;
    let removed = tauri::async_runtime::spawn_blocking(move || {
        app.try_state::<tauri_plugin_unifiedpush::UnifiedPush<tauri::Wry>>()
            .map(|push| push.unregister(&base))
    })
    .await;
    if let Ok(Some(Err(error))) = removed {
        eprintln!("UnifiedPush: {error}");
    }
}
