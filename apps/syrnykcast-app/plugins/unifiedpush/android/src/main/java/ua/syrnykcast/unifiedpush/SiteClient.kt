package ua.syrnykcast.unifiedpush

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

/**
 * Requests to a channel's site: give it the address, send back the code, ask it to forget the
 * address. They run on their own thread, because the distributor's callbacks come on the main one.
 */
internal object SiteClient {
    private const val TIMEOUT_MS = 15_000

    fun subscribe(site: String, endpoint: String, publicKey: String, auth: String, lang: String) {
        val keys = JSONObject().put("p256dh", publicKey).put("auth", auth)
        send(site, "POST", JSONObject().put("endpoint", endpoint).put("keys", keys).put("lang", lang))
    }

    fun confirm(site: String, endpoint: String, code: String) {
        send(site, "POST", JSONObject().put("endpoint", endpoint).put("code", code), "/confirm")
    }

    fun unsubscribe(site: String, endpoint: String) {
        send(site, "DELETE", JSONObject().put("endpoint", endpoint))
    }

    private fun send(site: String, method: String, body: JSONObject, suffix: String = "") {
        // Only the site's own HTTPS address: the address the app follows, never one from a message.
        if (!site.startsWith("https://")) return
        Thread {
            try {
                val connection = URL("$site/api/v1/push/app$suffix").openConnection() as HttpURLConnection
                connection.requestMethod = method
                connection.connectTimeout = TIMEOUT_MS
                connection.readTimeout = TIMEOUT_MS
                connection.doOutput = true
                connection.setRequestProperty("Content-Type", "application/json")
                // The site accepts changes only with its own origin, as from its pages.
                connection.setRequestProperty("Origin", site)
                connection.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
                connection.responseCode
                connection.disconnect()
            } catch (error: Exception) {
                // The site is unreachable; the next registration or stream start tries again.
            }
        }.start()
    }
}
