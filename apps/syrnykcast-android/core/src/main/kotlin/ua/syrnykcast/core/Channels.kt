package ua.syrnykcast.core

import kotlinx.serialization.EncodeDefault
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerializationException
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

/** Version of the saved channel list. Raise it when the format changes. */
public const val LIBRARY_VERSION: Int = 1

/** More channels than anyone follows; it keeps the file and the polling small. */
public const val MAX_CHANNELS: Int = 200

private const val MAX_NAME_CHARS = 60

/** Where a followed channel lives. */
public enum class Source { SyrnykCast, Twitch, YouTube }

/** One followed channel. The saved form matches the Tauri app's `channels.json`. */
@Serializable
public data class Channel(
    /** Origin of the channel's site, or the canonical Twitch or YouTube address. */
    val base: String,
    /** Name the channel gives itself. */
    val name: String,
    /** Picture hash on that site. */
    val avatar: String? = null,
    /** Banner hash on that site. */
    val banner: String? = null,
    /** Tell the person when the stream starts. */
    val notify: Boolean = true,
) {
    /** Where the channel lives. */
    val source: Source
        get() = when {
            base.startsWith("https://www.twitch.tv/") -> Source.Twitch
            base.startsWith("https://www.youtube.com/") -> Source.YouTube
            else -> Source.SyrnykCast
        }

    /** Address of the channel picture, if it has one. */
    val avatarUrl: String? get() = pictureUrl(avatar)

    /** Address of the channel banner, if it has one. */
    val bannerUrl: String? get() = pictureUrl(banner)

    private fun pictureUrl(hash: String?): String? =
        hash?.takeIf(::isHash)?.let { "$base/avatars/$it" }

    /** Address of the page with the stream itself. */
    public fun watchPage(): String = when (source) {
        Source.SyrnykCast -> "$base/"
        Source.Twitch -> base
        // YouTube opens the running broadcast of a channel at `/live`.
        Source.YouTube -> "$base/live"
    }

    /** Address of the chat alone. */
    public fun chatPage(): String = when (source) {
        Source.SyrnykCast -> "$base/chat"
        Source.Twitch -> "https://www.twitch.tv/popout/${platformName(base)}/chat"
        Source.YouTube -> "$base/live"
    }

    public companion object {
        /** The name in a Twitch or YouTube address, used until the site tells its own. */
        public fun platformName(base: String): String = base.substringAfterLast('/')
    }
}

/** Name and pictures a channel's site gives about itself. */
public data class ChannelInfo(
    val name: String,
    val avatar: String? = null,
    val banner: String? = null,
)

/** Why the channel list could not be changed or read. */
public enum class LibraryError { Duplicate, Full, TooNew, Damaged }

/** The result of a change to the list. */
public sealed interface LibraryResult {
    public data class Ok(val library: Library) : LibraryResult
    public data class Failed(val error: LibraryError) : LibraryResult
}

/** The list kept on the device. Every change returns a new list, so the screen state stays immutable. */
@OptIn(ExperimentalSerializationApi::class)
@Serializable
public data class Library(
    @EncodeDefault val version: Int = LIBRARY_VERSION,
    /** Channels in the order they were added. */
    val channels: List<Channel> = emptyList(),
) {
    /** The list as saved on the device. */
    public fun toJson(): String = JSON.encodeToString(serializer(), this)

    /** Adds a channel at the end. */
    public fun add(base: String, info: ChannelInfo): LibraryResult {
        if (channels.any { it.base == base }) return LibraryResult.Failed(LibraryError.Duplicate)
        if (channels.size >= MAX_CHANNELS) return LibraryResult.Failed(LibraryError.Full)
        val name = short(info.name, MAX_NAME_CHARS).ifEmpty { base }
        val channel = Channel(base = base, name = name, avatar = info.avatar, banner = info.banner)
        return LibraryResult.Ok(copy(channels = channels + channel))
    }

    /** Takes a channel's new name and pictures; null when nothing changed. */
    public fun updateInfo(base: String, info: ChannelInfo): Library? {
        val before = get(base) ?: return null
        val name = short(info.name, MAX_NAME_CHARS)
        val after = before.copy(name = name.ifEmpty { before.name }, avatar = info.avatar, banner = info.banner)
        return if (after == before) null else replace(after)
    }

    /** Removes a channel; null when it was not there. */
    public fun remove(base: String): Library? =
        if (get(base) == null) null else copy(channels = channels.filterNot { it.base == base })

    /** Switches start notifications for a channel; null when it is not there. */
    public fun setNotify(base: String, notify: Boolean): Library? =
        get(base)?.let { replace(it.copy(notify = notify)) }

    /** Finds a channel. */
    public fun get(base: String): Channel? = channels.firstOrNull { it.base == base }

    private fun replace(channel: Channel): Library =
        copy(channels = channels.map { if (it.base == channel.base) channel else it })

    public companion object {
        private val JSON = Json {
            ignoreUnknownKeys = true
            prettyPrint = true
        }

        /** Reads a saved list. */
        public fun fromJson(text: String): LibraryResult {
            val library = try {
                JSON.decodeFromString(serializer(), text)
            } catch (_: SerializationException) {
                return LibraryResult.Failed(LibraryError.Damaged)
            } catch (_: IllegalArgumentException) {
                return LibraryResult.Failed(LibraryError.Damaged)
            }
            if (library.version > LIBRARY_VERSION) return LibraryResult.Failed(LibraryError.TooNew)
            return LibraryResult.Ok(library)
        }
    }
}

internal fun isHash(text: String): Boolean =
    text.isNotEmpty() && text.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }

/** Drops control characters, keeps at most [limit] characters and trims the ends. */
internal fun short(text: String, limit: Int): String {
    val kept = StringBuilder()
    var count = 0
    var index = 0
    while (index < text.length && count < limit) {
        val point = text.codePointAt(index)
        if (!Character.isISOControl(point)) {
            kept.appendCodePoint(point)
            count++
        }
        index += Character.charCount(point)
    }
    return kept.toString().trim()
}
