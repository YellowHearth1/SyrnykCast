//! Calls into the Kotlin plugin.

use serde::{Deserialize, Serialize};
use tauri::Runtime;
use tauri::plugin::PluginHandle;

/// Package of the Kotlin plugin class.
pub(crate) const PACKAGE: &str = "ua.syrnykcast.unifiedpush";

/// Registrations with the person's UnifiedPush distributor, one per site.
pub struct UnifiedPush<R: Runtime>(pub(crate) PluginHandle<R>);

#[derive(Serialize)]
struct Site<'a> {
    instance: &'a str,
    vapid: Option<&'a str>,
}

/// How a registration request went.
#[derive(Debug, Clone, Deserialize)]
pub struct Requested {
    /// `requested`: the distributor will hand out an address; `no_distributor`: none is
    /// installed; `failed`: the distributor refused the site's key.
    pub status: String,
}

#[derive(Deserialize)]
struct Registered {
    registered: bool,
}

impl<R: Runtime> UnifiedPush<R> {
    /// Asks the distributor for an address for the site `base`, signed with the site's key.
    ///
    /// # Errors
    /// Returns the plugin's error text.
    pub fn register(&self, base: &str, vapid: &str) -> Result<Requested, String> {
        self.0
            .run_mobile_plugin(
                "register",
                Site {
                    instance: base,
                    vapid: Some(vapid),
                },
            )
            .map_err(|error| error.to_string())
    }

    /// Drops the site's registration and tells the site to forget the address.
    ///
    /// # Errors
    /// Returns the plugin's error text.
    pub fn unregister(&self, base: &str) -> Result<(), String> {
        self.0
            .run_mobile_plugin::<serde::de::IgnoredAny>(
                "unregister",
                Site {
                    instance: base,
                    vapid: None,
                },
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// True when the site has an address, so it will tell the phone about streams itself.
    #[must_use]
    pub fn registered(&self, base: &str) -> bool {
        self.0
            .run_mobile_plugin::<Registered>(
                "registered",
                Site {
                    instance: base,
                    vapid: None,
                },
            )
            .is_ok_and(|answer| answer.registered)
    }
}
