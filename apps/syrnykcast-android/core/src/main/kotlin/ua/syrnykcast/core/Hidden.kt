package ua.syrnykcast.core

import kotlinx.serialization.Serializable

/**
 * What a person never wants to see in the shared list of streamers (В-320): channels, games and
 * topics, kept on the device. The same rules as `syrnyk_client::hidden` in the desktop app, so a
 * list moved between the two apps hides the same streamers. Games and topics compare without case
 * and spaces at the ends; a topic loses a leading `#`; a channel loses a trailing `/`.
 */
@Serializable
public data class Hidden(
    val channels: List<String> = emptyList(),
    val games: List<String> = emptyList(),
    val topics: List<String> = emptyList(),
) {
    /** What to hide. */
    public enum class Kind { CHANNEL, GAME, TOPIC }

    /** Why an entry was refused; the text is shown in the app. */
    public sealed class Refused(message: String) : Exception(message) {
        /** Empty or longer than [MAX_CHARS]. */
        public class Bad : Refused("Що приховати, має бути від 1 до 200 символів.")

        /** [MAX_ENTRIES] of this kind are hidden already. */
        public class Full : Refused("Приховано вже 500 таких записів: покажіть якийсь, щоб додати новий.")
    }

    /** Hides or shows again one entry; hiding twice or showing what is not hidden changes nothing. */
    public fun set(kind: Kind, value: String, hide: Boolean): Hidden {
        val entry = normal(kind, value)
        if (entry.isEmpty() || entry.codePointCount(0, entry.length) > MAX_CHARS) throw Refused.Bad()
        val list = when (kind) {
            Kind.CHANNEL -> channels
            Kind.GAME -> games
            Kind.TOPIC -> topics
        }
        val changed = when {
            hide && entry in list -> list
            hide && list.size >= MAX_ENTRIES -> throw Refused.Full()
            hide -> list + entry
            else -> list - entry
        }
        return when (kind) {
            Kind.CHANNEL -> copy(channels = changed)
            Kind.GAME -> copy(games = changed)
            Kind.TOPIC -> copy(topics = changed)
        }
    }

    /** Whether the list hides a streamer of this site, game and topics. */
    public fun hides(site: String, game: String, topics: List<String>): Boolean {
        val gameEntry = normal(Kind.GAME, game)
        return normal(Kind.CHANNEL, site) in channels ||
            (gameEntry.isNotEmpty() && gameEntry in games) ||
            topics.any { normal(Kind.TOPIC, it) in this.topics }
    }

    public companion object {
        /** Most entries of one kind. */
        public const val MAX_ENTRIES: Int = 500

        /** Longest entry, in characters. */
        public const val MAX_CHARS: Int = 200

        private fun normal(kind: Kind, value: String): String {
            val text = value.trim()
            return when (kind) {
                Kind.CHANNEL -> text.trimEnd('/')
                Kind.GAME -> text.lowercase()
                Kind.TOPIC -> text.trimStart('#').trim().lowercase()
            }
        }
    }
}
