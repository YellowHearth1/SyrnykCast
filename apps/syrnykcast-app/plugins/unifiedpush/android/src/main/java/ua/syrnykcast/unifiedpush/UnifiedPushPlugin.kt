package ua.syrnykcast.unifiedpush

import android.app.Activity
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.unifiedpush.android.connector.UnifiedPush

/** One channel's site; `vapid` is the site's public key for a new registration. */
@InvokeArg
class SiteArgs {
    lateinit var instance: String
    var vapid: String? = null
}

/**
 * Registrations with the person's UnifiedPush distributor, one per followed site. The Rust side
 * calls it when notifications for a channel are switched on or off; everything after that runs in
 * [StreamPushService], also while the app is closed.
 */
@TauriPlugin
class UnifiedPushPlugin(private val activity: Activity) : Plugin(activity) {

    /** Picks the distributor (asking the person when there are several) and registers the site. */
    @Command
    fun register(invoke: Invoke) {
        val args = invoke.parseArgs(SiteArgs::class.java)
        UnifiedPush.tryUseCurrentOrDefaultDistributor(activity) { found ->
            val result = JSObject()
            if (!found) {
                result.put("status", "no_distributor")
            } else {
                try {
                    UnifiedPush.register(activity, args.instance, null, args.vapid)
                    result.put("status", "requested")
                } catch (error: Exception) {
                    // The connector refuses a key that is not a valid P-256 public key.
                    result.put("status", "failed")
                }
            }
            invoke.resolve(result)
        }
    }

    /** Drops the site's registration and asks the site to forget the address. */
    @Command
    fun unregister(invoke: Invoke) {
        val args = invoke.parseArgs(SiteArgs::class.java)
        val endpoint = Endpoints.get(activity, args.instance)
        UnifiedPush.unregister(activity, args.instance)
        Endpoints.forget(activity, args.instance)
        if (endpoint != null) SiteClient.unsubscribe(args.instance, endpoint)
        invoke.resolve(JSObject())
    }

    /** Whether the site has an address, so it tells the phone about streams by itself. */
    @Command
    fun registered(invoke: Invoke) {
        val args = invoke.parseArgs(SiteArgs::class.java)
        val result = JSObject()
        result.put("registered", Endpoints.get(activity, args.instance) != null)
        invoke.resolve(result)
    }
}
