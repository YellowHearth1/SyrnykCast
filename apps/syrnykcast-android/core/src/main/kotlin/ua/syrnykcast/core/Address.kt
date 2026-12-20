package ua.syrnykcast.core

import java.net.IDN
import java.net.InetAddress
import java.net.URI
import java.net.URISyntaxException

/** Why a typed address cannot be followed. Same rules as `parse_address` in `crates/syrnyk-client`. */
public enum class AddressError {
    /** Not an address at all. */
    Invalid,

    /** Plain HTTP would let anyone on the way read and change the page. */
    NotSecure,

    /** Addresses with a login inside are refused. */
    Credentials,
}

/** The result of reading a typed address: the channel's origin or the reason it was refused. */
public sealed interface ParsedAddress {
    /** The channel's origin, such as `https://stream.example.ua`. */
    public data class Ok(val base: String) : ParsedAddress

    /** The address cannot be used. */
    public data class Refused(val error: AddressError) : ParsedAddress
}

private val TWITCH_HOSTS = setOf("twitch.tv", "www.twitch.tv", "m.twitch.tv")
private val YOUTUBE_HOSTS = setOf("youtube.com", "www.youtube.com", "m.youtube.com")
private val TWITCH_NAME = 4..25
private val YOUTUBE_NAME = 2..100

/** Turns what a person typed into the channel's origin, or tells why it cannot be followed. */
public fun parseAddress(typed: String): ParsedAddress {
    val text = typed.trim()
    if (text.isEmpty() || text.any { it.isWhitespace() }) return refused(AddressError.Invalid)
    val withScheme = if ("://" in text) text else "https://$text"
    val scheme = withScheme.substringBefore("://").lowercase()
    val rest = withScheme.substringAfter("://")
    val authority = rest.takeWhile { it !in "/?#\\" }
    val path = rest.drop(authority.length).takeWhile { it !in "?#" }
    if ('@' in authority) return refused(AddressError.Credentials)
    val (rawHost, rawPort) = splitHostPort(authority) ?: return refused(AddressError.Invalid)
    val host = asciiHost(rawHost) ?: return refused(AddressError.Invalid)
    val port = when {
        rawPort == null -> null
        rawPort.isNotEmpty() && rawPort.all { it.isAsciiDigit() } && rawPort.length <= 5 &&
            rawPort.toInt() in 1..65535 -> rawPort.toInt()
        rawPort.isEmpty() -> null
        else -> return refused(AddressError.Invalid)
    }
    when (scheme) {
        "https" -> Unit
        "http" -> if (!isThisComputer(host)) return refused(AddressError.NotSecure)
        else -> return refused(AddressError.Invalid)
    }
    platformChannel(host, path)?.let { return it }
    val defaultPort = if (scheme == "https") 443 else 80
    val portText = if (port == null || port == defaultPort) "" else ":$port"
    return ParsedAddress.Ok("$scheme://$host$portText")
}

private fun refused(error: AddressError) = ParsedAddress.Refused(error)

/** Host and port text of an authority such as `example.ua:8443` or `[::1]:8080`. */
private fun splitHostPort(authority: String): Pair<String, String?>? {
    if (authority.startsWith("[")) {
        val close = authority.indexOf(']')
        if (close < 0) return null
        val after = authority.substring(close + 1)
        if (after.isNotEmpty() && !after.startsWith(":")) return null
        return authority.substring(0, close + 1) to after.removePrefix(":").takeIf { after.isNotEmpty() }
    }
    if (authority.count { it == ':' } > 1) return null
    return authority.substringBefore(':') to authority.substringAfter(':', "").takeIf { ':' in authority }
}

/**
 * The host in lowercase ASCII (international names as `xn--`), or null when it is not a host
 * name or an IP address. `URI` checks the characters, as browsers do.
 */
private fun asciiHost(raw: String): String? {
    if (raw.isEmpty()) return null
    val ascii = if (raw.startsWith("[")) {
        raw.lowercase()
    } else {
        try {
            IDN.toASCII(raw.trimEnd('.'), IDN.ALLOW_UNASSIGNED).lowercase()
        } catch (_: IllegalArgumentException) {
            return null
        }
    }
    if (ascii.isEmpty()) return null
    val checked = try {
        URI("https://$ascii/").host
    } catch (_: URISyntaxException) {
        null
    }
    return checked?.let { ascii }
}

/** True for this device, where plain HTTP is fine for trying out one's own server. */
private fun isThisComputer(host: String): Boolean {
    if (host == "localhost" || host.endsWith(".localhost")) return true
    val literal = host.removePrefix("[").removeSuffix("]")
    val looksNumeric = literal.all { it.isDigit() || it == '.' } || ':' in literal
    // Only a literal address is read, so no name lookup happens here.
    return looksNumeric && runCatching { InetAddress.getByName(literal).isLoopbackAddress }.getOrDefault(false)
}

private fun isName(text: String, limit: IntRange): Boolean =
    text.length in limit && text.all { (it in 'a'..'z') || (it in 'A'..'Z') || it.isAsciiDigit() || it in "_-." }

private fun Char.isAsciiDigit() = this in '0'..'9'

/** A Twitch or YouTube channel address in one canonical form, or null for other sites. */
private fun platformChannel(host: String, path: String): ParsedAddress? {
    val parts = path.split('/').filter { it.isNotEmpty() }
    if (host in TWITCH_HOSTS) {
        val name = parts.singleOrNull()
        return if (name != null && isName(name, TWITCH_NAME) && '-' !in name && '.' !in name) {
            ParsedAddress.Ok("https://www.twitch.tv/${name.lowercase()}")
        } else {
            refused(AddressError.Invalid)
        }
    }
    if (host in YOUTUBE_HOSTS) {
        val first = parts.getOrNull(0)
        val second = parts.getOrNull(1)
        return when {
            first != null && first.startsWith("@") && isName(first.drop(1), YOUTUBE_NAME) ->
                ParsedAddress.Ok("https://www.youtube.com/$first")
            first == "channel" && second != null && second.startsWith("UC") && isName(second, YOUTUBE_NAME) ->
                ParsedAddress.Ok("https://www.youtube.com/channel/$second")
            else -> refused(AddressError.Invalid)
        }
    }
    return null
}
