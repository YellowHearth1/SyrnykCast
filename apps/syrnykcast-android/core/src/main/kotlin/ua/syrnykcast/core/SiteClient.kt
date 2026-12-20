package ua.syrnykcast.core

import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/** A request to a channel's site failed; [message] is for people, in Ukrainian like the Tauri app. */
public class SiteException(message: String) : IOException(message)

/**
 * Asks a channel's own site, and nothing else, whether a stream runs, what the channel is
 * called and how it looks. Same limits as the Tauri app: no redirects, answers up to 64 KiB, a timeout.
 * The calls block: run them off the main thread.
 */
public class SiteClient(
    private val userAgent: String,
    private val timeoutMs: Int = 10_000,
) {
    /** The channel's `/api/v1/status`. */
    public fun status(base: String): StreamState = parseStatus(get("$base/api/v1/status"))

    /** The channel's name and pictures, or null when the site is not a SyrnykCast site. */
    public fun channel(base: String): ChannelInfo? = parseChannel(get("$base/api/v1/channel"))

    /** The channel's own colours and sizes, or null when the site gives none the app can use. */
    public fun look(base: String): ChannelLook? = parseLook(get("$base/api/v1/look"))

    private fun get(address: String): String {
        val connection = try {
            URL(address).openConnection() as HttpURLConnection
        } catch (_: IOException) {
            throw SiteException("немає зв'язку")
        }
        try {
            connection.instanceFollowRedirects = false
            connection.connectTimeout = timeoutMs
            connection.readTimeout = timeoutMs
            connection.setRequestProperty("User-Agent", userAgent)
            connection.setRequestProperty("Accept", "application/json")
            val code = try {
                connection.responseCode
            } catch (_: IOException) {
                throw SiteException("немає зв'язку")
            }
            if (code !in 200..299) throw SiteException("сайт відповів кодом $code")
            val body = try {
                connection.inputStream.use { stream ->
                    val buffer = ByteArray(MAX_ANSWER_BYTES + 1)
                    var size = 0
                    while (size < buffer.size) {
                        val read = stream.read(buffer, size, buffer.size - size)
                        if (read < 0) break
                        size += read
                    }
                    if (size > MAX_ANSWER_BYTES) throw SiteException("відповідь завелика")
                    buffer.copyOf(size)
                }
            } catch (error: SiteException) {
                throw error
            } catch (_: IOException) {
                throw SiteException("зв'язок обірвався")
            }
            return body.decodeToString()
        } finally {
            connection.disconnect()
        }
    }

    private companion object {
        const val MAX_ANSWER_BYTES = 64 * 1024
    }
}
