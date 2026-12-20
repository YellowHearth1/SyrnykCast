package ua.syrnykcast.unifiedpush

import org.json.JSONException
import org.json.JSONObject
import org.unifiedpush.android.connector.FailedReason
import org.unifiedpush.android.connector.PushService
import org.unifiedpush.android.connector.data.PushEndpoint
import org.unifiedpush.android.connector.data.PushMessage
import java.util.Locale

/**
 * Events from the distributor, delivered also while the app is closed. The instance is always the
 * channel's site address the app registered, so codes and removals go only there, never to an
 * address a message names.
 */
class StreamPushService : PushService() {

    override fun onNewEndpoint(endpoint: PushEndpoint, instance: String) {
        // Without keys the site could not encrypt notices; connector 3 always provides them.
        val keys = endpoint.pubKeySet ?: return
        Endpoints.save(this, instance, endpoint.url)
        SiteClient.subscribe(instance, endpoint.url, keys.pubKey, keys.auth, language())
    }

    override fun onMessage(message: PushMessage, instance: String) {
        // The site encrypts everything it sends; anything else did not come from it.
        if (!message.decrypted) return
        val notice = try {
            JSONObject(String(message.content, Charsets.UTF_8))
        } catch (error: JSONException) {
            return
        }
        when (notice.optString("kind")) {
            "confirm" -> Endpoints.get(this, instance)?.let { endpoint ->
                SiteClient.confirm(instance, endpoint, notice.optString("code"))
            }
            else -> Notices.show(this, instance, notice)
        }
    }

    override fun onRegistrationFailed(reason: FailedReason, instance: String) {
        Endpoints.forget(this, instance)
    }

    override fun onUnregistered(instance: String) {
        val endpoint = Endpoints.get(this, instance) ?: return
        Endpoints.forget(this, instance)
        SiteClient.unsubscribe(instance, endpoint)
    }

    /** Ukrainian for Ukrainian, muscovite and Belarusian systems, as in the app; English otherwise. */
    private fun language(): String =
        if (Locale.getDefault().language in setOf("uk", "ru", "be")) "uk" else "en"
}
