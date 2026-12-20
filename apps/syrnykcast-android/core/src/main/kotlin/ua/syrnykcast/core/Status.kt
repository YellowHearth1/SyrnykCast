package ua.syrnykcast.core

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.longOrNull

private const val MAX_TEXT_CHARS = 200
private const val NAME_CHARS = 60

/** What a channel's `/api/v1/status` says. */
public data class StreamState(
    val live: Boolean = false,
    val title: String = "",
    val game: String = "",
    val viewers: Int = 0,
    /** When the stream started, Unix milliseconds. */
    val liveSinceMs: Long? = null,
)

internal fun parseJsonObject(body: String): JsonObject? =
    runCatching { Json.parseToJsonElement(body) }.getOrNull() as? JsonObject

private fun JsonElement?.text(): String? = (this as? JsonPrimitive)?.takeIf { it.isString }?.content

/** Reads a status answer; anything unexpected counts as not broadcasting. */
public fun parseStatus(body: String): StreamState {
    val value = parseJsonObject(body) ?: return StreamState()
    val live = (value["live"] as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull == true
    val viewers = (value["viewers"] as? JsonPrimitive)?.takeIf { !it.isString }?.longOrNull
    return StreamState(
        live = live,
        title = short(value["title"].text().orEmpty(), MAX_TEXT_CHARS),
        game = short(value["game"].text().orEmpty(), MAX_TEXT_CHARS),
        viewers = viewers?.takeIf { it in 0..Int.MAX_VALUE.toLong() }?.toInt() ?: 0,
        liveSinceMs = (value["live_since_ms"] as? JsonPrimitive)?.takeIf { live && !it.isString }?.longOrNull,
    )
}

/** Name and pictures from a channel's `/api/v1/channel`, or null when it is not a SyrnykCast site. */
public fun parseChannel(body: String): ChannelInfo? {
    val value = parseJsonObject(body) ?: return null
    val name = value["site_name"].text() ?: return null
    fun hash(field: String) = value[field].text()?.takeIf(::isHash)
    return ChannelInfo(name = short(name, NAME_CHARS), avatar = hash("avatar"), banner = hash("banner"))
}

/** Remembers which streams were seen running, to notify only when one starts. */
public class LiveWatch {
    private val seen = HashMap<String, Boolean>()

    /**
     * Records the latest state and tells whether the stream has just started. The first answer
     * after the app opens never notifies: the list already shows that stream.
     */
    public fun started(base: String, live: Boolean): Boolean {
        val before = seen.put(base, live)
        return live && before == false
    }

    /** Forgets a channel that was removed. */
    public fun forget(base: String) {
        seen.remove(base)
    }
}
