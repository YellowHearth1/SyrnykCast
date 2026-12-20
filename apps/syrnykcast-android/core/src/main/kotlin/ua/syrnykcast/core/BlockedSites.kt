package ua.syrnykcast.core

/**
 * One entry of the list of blocked SyrnykCast sites the program carries (В-736). The list lives in
 * `crates/syrnyk-core/data/blocked-sites.toml`, shared with the server and the Tauri app; its
 * format and rules are in `docs/BLOCKED-SITES.md`.
 */
public data class BlockedSite(
    /** The site's domain, lowercase; its subdomains are blocked too. Empty when only the key is known. */
    val domain: String,
    /** The site's public key from the shared streamer list, lowercase hex; empty when unknown. */
    val key: String,
    val reasonUk: String,
    val reasonEn: String,
)

/** The list could not be read: the line and what was wrong. */
public class BlockedSitesFormatException(message: String) : IllegalArgumentException(message)

/** The list of blocked sites, read from the file the program carries. */
public class BlockedSites(public val sites: List<BlockedSite>) {
    /** The entry that covers this host or one of its parent domains. */
    public fun forHost(host: String): BlockedSite? {
        val name = host.trim().trimEnd('.').lowercase()
        if (name.isEmpty()) return null
        return sites.firstOrNull { it.domain.isNotEmpty() && (name == it.domain || name.endsWith(".${it.domain}")) }
    }

    /** The entry that covers a channel by its address, such as `https://spam.example:8443`. */
    public fun forAddress(address: String): BlockedSite? =
        forHost(address.substringAfter("://").takeWhile { it !in "/?#" }.substringAfterLast('@').substringBefore(':'))

    public companion object {
        private const val FILE = "/blocked-sites.toml"
        private const val KEY_HEX = 64
        private const val MAX_REASON = 200
        private val FIELDS = setOf("domain", "key", "added", "reason_uk", "reason_en")
        private val DATE = Regex("""20[2-9]\d-(0[1-9]|1[0-2])-(0[1-9]|[12]\d|3[01])""")
        private val DOMAIN = Regex("""[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+""")

        /** The list built into this version of the app. */
        public val builtIn: BlockedSites by lazy {
            val text = BlockedSites::class.java.getResourceAsStream(FILE)?.use { it.readBytes().decodeToString() }
                ?: throw BlockedSitesFormatException("$FILE is missing from the app")
            parse(text)
        }

        /**
         * Reads the subset of TOML the list uses: comments, `[[site]]` tables and `name = "text"`
         * lines. Anything else is refused, so a malformed list fails the tests instead of
         * silently blocking nothing.
         */
        public fun parse(text: String): BlockedSites {
            val entries = mutableListOf<MutableMap<String, String>>()
            text.lineSequence().forEachIndexed { index, raw ->
                val line = raw.trim()
                val number = index + 1
                when {
                    line.isEmpty() || line.startsWith("#") -> Unit
                    line == "[[site]]" -> entries += mutableMapOf()
                    else -> {
                        val entry = entries.lastOrNull() ?: throw fail(number, "a field outside [[site]]")
                        val name = line.substringBefore('=').trim()
                        if ('=' !in line || name !in FIELDS) throw fail(number, "unknown field")
                        if (name in entry) throw fail(number, "the field is repeated")
                        entry[name] = quoted(line.substringAfter('=').trim()) ?: throw fail(number, "not a \"string\"")
                    }
                }
            }
            return BlockedSites(entries.mapIndexed { index, entry -> checked(entry, index + 1) })
        }

        private fun fail(line: Int, problem: String) = BlockedSitesFormatException("line $line: $problem")

        /** The text of a basic TOML string with an optional comment after it; `\"` and `\\` only. */
        private fun quoted(value: String): String? {
            if (!value.startsWith("\"")) return null
            val out = StringBuilder()
            var index = 1
            while (index < value.length) {
                when (val char = value[index]) {
                    '\\' -> {
                        val next = value.getOrNull(index + 1) ?: return null
                        if (next != '"' && next != '\\') return null
                        out.append(next)
                        index += 2
                    }
                    '"' -> {
                        val after = value.substring(index + 1).trim()
                        return if (after.isEmpty() || after.startsWith("#")) out.toString() else null
                    }
                    else -> {
                        out.append(char)
                        index++
                    }
                }
            }
            return null
        }

        private fun checked(entry: Map<String, String>, number: Int): BlockedSite {
            fun fail(problem: String) = BlockedSitesFormatException("entry $number: $problem")
            val domain = entry["domain"].orEmpty().trim().lowercase()
            val key = entry["key"].orEmpty().trim().lowercase()
            if (domain.isEmpty() && key.isEmpty()) throw fail("needs a domain, a key or both")
            if (domain.isNotEmpty() && !DOMAIN.matches(domain)) throw fail("the domain is not a plain domain name")
            if (key.isNotEmpty() && !(key.length == KEY_HEX && key.all(::isHashChar))) throw fail("the key must be 64 hex characters")
            if (!DATE.matches(entry["added"].orEmpty())) throw fail("the date must look like 2026-12-12")
            val reasons = listOf(entry["reason_uk"].orEmpty().trim(), entry["reason_en"].orEmpty().trim())
            if (reasons.any { it.isEmpty() || it.codePointCount(0, it.length) > MAX_REASON || it.any(Char::isISOControl) }) {
                throw fail("both reasons must be one line of 1 to 200 characters")
            }
            return BlockedSite(domain, key, reasons[0], reasons[1])
        }

        private fun isHashChar(char: Char) = char in '0'..'9' || char in 'a'..'f'
    }
}
