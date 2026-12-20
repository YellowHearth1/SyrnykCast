package ua.syrnykcast.unifiedpush

import android.content.Context

/** The distributor's address for each site, kept in the app's private preferences. */
internal object Endpoints {
    private const val FILE = "syrnykcast_unifiedpush"

    private fun preferences(context: Context) =
        context.getSharedPreferences(FILE, Context.MODE_PRIVATE)

    fun save(context: Context, instance: String, endpoint: String) {
        preferences(context).edit().putString(instance, endpoint).apply()
    }

    fun get(context: Context, instance: String): String? =
        preferences(context).getString(instance, null)

    fun forget(context: Context, instance: String) {
        preferences(context).edit().remove(instance).apply()
    }
}
