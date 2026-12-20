package ua.syrnykcast.core

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.longOrNull
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/** WCAG 2.2 level AA minimum for normal text, the same as `MIN_TEXT_CONTRAST` on the server. */
public const val MIN_TEXT_CONTRAST: Double = 4.5

/** Interface text size the server allows, percent (`TEXT_SCALE_RANGE`). */
public val TEXT_SCALE_RANGE: IntRange = 80..160

/** Chat text size the server allows, percent (`CHAT_SCALE_RANGE`). */
public val CHAT_SCALE_RANGE: IntRange = 80..220

/** An sRGB colour written as `#rrggbb`. */
public data class Rgb(val red: Int, val green: Int, val blue: Int) {
    /** The colour as an opaque Android colour int, for `Color(argb)`. */
    public val argb: Int get() = (0xff shl 24) or (red shl 16) or (green shl 8) or blue

    /** Relative luminance as defined by WCAG. */
    public val luminance: Double
        get() {
            fun channel(value: Int): Double {
                val c = value / 255.0
                return if (c <= 0.04045) c / 12.92 else ((c + 0.055) / 1.055).pow(2.4)
            }
            return 0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
        }

    public companion object {
        public val BLACK: Rgb = Rgb(0, 0, 0)
        public val WHITE: Rgb = Rgb(255, 255, 255)

        /** Reads `#rrggbb` and nothing else, like the server. */
        public fun parse(text: String): Rgb? {
            val digits = text.removePrefix("#")
            if (digits.length == text.length || digits.length != 6 || !isHash(digits)) return null
            val value = digits.toInt(16)
            return Rgb((value shr 16) and 0xff, (value shr 8) and 0xff, value and 0xff)
        }
    }
}

/** Contrast ratio between two colours, from 1 to 21. */
public fun contrast(a: Rgb, b: Rgb): Double {
    val (first, second) = a.luminance to b.luminance
    return (max(first, second) + 0.05) / (min(first, second) + 0.05)
}

/** Black or white, whichever reads better on [background]; the server derives text on colour the same way. */
public fun readableOn(background: Rgb): Rgb =
    if (contrast(Rgb.BLACK, background) >= contrast(Rgb.WHITE, background)) Rgb.BLACK else Rgb.WHITE

/** The colours of a channel's theme, as `channel.palette` of `/api/v1/look` gives them. */
public data class LookPalette(
    val light: Boolean,
    val bg: Rgb,
    val panel: Rgb,
    val raised: Rgb,
    val line: Rgb,
    val text: Rgb,
    val muted: Rgb,
    val accent: Rgb,
    val danger: Rgb,
    val ok: Rgb,
    val live: Rgb,
) {
    /**
     * True when every text and surface pair the server checks reaches its minimum. The server
     * refuses unreadable themes, so this only fails for an old or broken site; the app then keeps
     * its own colours instead of drawing text nobody can read.
     */
    public fun readable(textMinimum: Double = MIN_TEXT_CONTRAST): Boolean {
        val pairs = listOf(
            Triple(text, bg, textMinimum),
            Triple(text, panel, textMinimum),
            Triple(text, raised, textMinimum),
            Triple(muted, bg, textMinimum),
            Triple(muted, panel, textMinimum),
            Triple(muted, raised, textMinimum),
            Triple(accent, bg, MIN_TEXT_CONTRAST),
            Triple(accent, panel, MIN_TEXT_CONTRAST),
            Triple(readableOn(accent), accent, MIN_TEXT_CONTRAST),
            Triple(danger, panel, MIN_TEXT_CONTRAST),
            Triple(danger, raised, MIN_TEXT_CONTRAST),
            Triple(ok, panel, MIN_TEXT_CONTRAST),
            Triple(ok, raised, MIN_TEXT_CONTRAST),
            Triple(readableOn(ok), ok, MIN_TEXT_CONTRAST),
            Triple(readableOn(live), live, MIN_TEXT_CONTRAST),
        )
        return pairs.all { (front, back, required) -> contrast(front, back) >= required }
    }
}

/** The sizes of `channel.layout` that a native screen can use; the rest is for web pages. */
public data class LookLayout(val textScale: Int = 100, val chatScale: Int = 100)

/** What `/api/v1/look` says about the channel's own look (THEMES.md, В-162). */
public data class ChannelLook(
    val palette: LookPalette,
    val layout: LookLayout = LookLayout(),
    /** The streamer chose their own colours rather than a built-in theme. */
    val customColours: Boolean = false,
    /** Contrast the site asks text to keep; never below the WCAG minimum. */
    val minimumContrast: Double = MIN_TEXT_CONTRAST,
) {
    /** The palette when the app may draw with it, or null to keep the app's own theme. */
    public val usablePalette: LookPalette? get() = palette.takeIf { it.readable(minimumContrast) }
}

/**
 * Reads `/api/v1/look`. Colours count only as `#rrggbb`; a palette with a missing or malformed
 * colour gives null, so the app keeps its own theme. Unknown layout fields and values are skipped.
 */
public fun parseLook(body: String): ChannelLook? {
    val root = parseJsonObject(body) ?: return null
    val channel = root["channel"] as? JsonObject ?: return null
    val palette = channel["palette"] as? JsonObject ?: return null
    fun colour(name: String): Rgb? = (palette[name] as? JsonPrimitive)?.takeIf { it.isString }?.content?.let(Rgb::parse)
    val light = (palette["light"] as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull ?: return null
    val look = LookPalette(
        light = light,
        bg = colour("bg") ?: return null,
        panel = colour("panel") ?: return null,
        raised = colour("raised") ?: return null,
        line = colour("line") ?: return null,
        text = colour("text") ?: return null,
        muted = colour("muted") ?: return null,
        accent = colour("accent") ?: return null,
        danger = colour("danger") ?: return null,
        ok = colour("ok") ?: return null,
        live = colour("live") ?: return null,
    )
    val layout = channel["layout"] as? JsonObject
    fun scale(name: String, range: IntRange): Int {
        val value = (layout?.get(name) as? JsonPrimitive)?.takeIf { !it.isString }?.longOrNull ?: return 100
        return value.coerceIn(range.first.toLong(), range.last.toLong()).toInt()
    }
    val minimum = (root["minimum_contrast"] as? JsonPrimitive)?.takeIf { !it.isString }?.doubleOrNull
    return ChannelLook(
        palette = look,
        layout = LookLayout(textScale = scale("text_scale", TEXT_SCALE_RANGE), chatScale = scale("chat_scale", CHAT_SCALE_RANGE)),
        customColours = (channel["custom_colours"] as? JsonPrimitive)?.takeIf { !it.isString }?.booleanOrNull == true,
        // A site may ask for more contrast, never for less; 21 is the most two colours can have.
        minimumContrast = minimum?.takeIf { it.isFinite() }?.coerceIn(MIN_TEXT_CONTRAST, 21.0) ?: MIN_TEXT_CONTRAST,
    )
}

/**
 * The channel's colours for the roles of a Material 3 colour scheme, so stock components draw the
 * channel as the site does. Only pairs that [LookPalette.readable] (and the server) check, or that
 * [readableOn] derives, ever meet: surfaces are `panel`, where text, muted text, the accent and
 * errors are all checked, and `raised` only holds text and errors. Other roles of the scheme take these: the
 * inverse ones swap [surface] and [onSurface].
 */
public data class LookScheme(
    val light: Boolean,
    val primary: Rgb,
    val onPrimary: Rgb,
    /** Raised surfaces, `raised` on the site: containers of tonal buttons and chips; text and errors only. */
    val container: Rgb,
    val onContainer: Rgb,
    /** Every background, bar and card: `panel` on the site. */
    val surface: Rgb,
    val onSurface: Rgb,
    val onSurfaceVariant: Rgb,
    val outline: Rgb,
    val outlineVariant: Rgb,
    val error: Rgb,
    val onError: Rgb,
)

/** Puts the palette into Material 3 roles; see [LookScheme]. */
public fun LookPalette.scheme(): LookScheme = LookScheme(
    light = light,
    primary = accent,
    onPrimary = readableOn(accent),
    container = raised,
    onContainer = text,
    surface = panel,
    onSurface = text,
    onSurfaceVariant = muted,
    outline = muted,
    outlineVariant = line,
    error = danger,
    onError = readableOn(danger),
)
