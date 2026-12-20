package ua.syrnykcast.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class LookTest {
    private val siryi = """
        "palette": { "light": false, "bg": "#0e0e10", "panel": "#18181b", "raised": "#26262c", "line": "#2f2f35",
                     "text": "#efeff1", "muted": "#adadb8", "accent": "#ffc83d", "danger": "#ff5c5c", "ok": "#4fd18b", "live": "#eb0400" }
    """

    private fun look(channel: String, extra: String = "") =
        parseLook("""{ "version": 1, "channel": { $channel }, "presets": [], $extra "fonts": [] }""")

    @Test
    fun coloursAreReadOnlyAsHexLikeOnTheServer() {
        assertEquals(Rgb(0xff, 0xc8, 0x3d), Rgb.parse("#ffc83d"))
        assertEquals(Rgb(0xab, 0xcd, 0xef), Rgb.parse("#ABCDEF"))
        for (refused in listOf("ffc83d", "#fff", "#ffc83d0", "red", "#ffc83g", "rgb(1,2,3)", "")) {
            assertNull(Rgb.parse(refused), refused)
        }
        assertEquals(0xffffc83d.toInt(), Rgb.parse("#ffc83d")!!.argb)
        assertEquals(21.0, contrast(Rgb.BLACK, Rgb.WHITE), 1e-9)
        assertEquals(1.0, contrast(Rgb(0x33, 0x66, 0x99), Rgb(0x33, 0x66, 0x99)), 1e-9)
        assertEquals(Rgb.BLACK, readableOn(Rgb.parse("#ffc83d")!!))
        assertEquals(Rgb.WHITE, readableOn(Rgb.parse("#eb0400")!!))
    }

    @Test
    fun theChannelsOwnLookIsTakenWithItsSizes() {
        val read = look(
            """"theme": "syrnyk", "custom_colours": true, $siryi,
               "layout": { "font": "serif", "text_scale": 125, "chat_scale": 9000, "radius": 6, "density": "дуже нове" }""",
            """"minimum_contrast": 4.5,""",
        )!!
        assertTrue(read.customColours)
        assertEquals(LookLayout(textScale = 125, chatScale = 220), read.layout)
        assertEquals(Rgb.parse("#ffc83d"), read.palette.accent)
        assertFalse(read.palette.light)
        assertEquals(read.palette, read.usablePalette, "a built-in theme reads well")
        assertEquals(LookLayout(), look(siryi)!!.layout, "no layout keeps the app's sizes")
        assertEquals(LookLayout(textScale = 80), look("""$siryi, "layout": { "text_scale": -3 }""")!!.layout)
        assertEquals(LookLayout(), look("""$siryi, "layout": { "text_scale": "125" }""")!!.layout)
    }

    @Test
    fun aBrokenOrUnreadableLookLeavesTheAppItsOwnTheme() {
        assertNull(parseLook("<html>"))
        assertNull(parseLook("""{ "channel": [] }"""))
        assertNull(look(siryi.replace("#ffc83d", "yellow")), "one bad colour drops the palette")
        assertNull(look(siryi.replace(""""live": "#eb0400"""", """"live": null""")))
        assertNull(look(siryi.replace(""""light": false""", """"light": "false"""")))
        val grey = look(siryi.replace("#efeff1", "#2a2a2e"))!!
        assertNull(grey.usablePalette, "dark text on a dark background")
        val strict = look(siryi, """"minimum_contrast": 30,""")!!
        assertEquals(21.0, strict.minimumContrast, "no pair of colours can be asked for more")
        assertNull(strict.usablePalette)
        assertEquals(MIN_TEXT_CONTRAST, look(siryi, """"minimum_contrast": 1,""")!!.minimumContrast, "never less than WCAG")
    }

    @Test
    fun everyTextRoleOfTheSchemeReadsOnItsSurface() {
        val palette = look(siryi)!!.palette
        val scheme = palette.scheme()
        assertEquals(palette.accent, scheme.primary)
        // Every foreground and background pair the app's theme draws (ChannelTheme in the app).
        val pairs = listOf(
            scheme.onPrimary to scheme.primary,
            scheme.onContainer to scheme.container,
            scheme.error to scheme.container,
            scheme.onSurface to scheme.surface,
            scheme.onSurfaceVariant to scheme.surface,
            scheme.primary to scheme.surface,
            scheme.error to scheme.surface,
            scheme.onError to scheme.error,
            scheme.surface to scheme.onSurface,
        )
        for ((front, back) in pairs) assertTrue(contrast(front, back) >= MIN_TEXT_CONTRAST, "$front on $back")
        assertEquals(Rgb.BLACK, scheme.onPrimary, "dark text on the yellow accent, as on the site")
    }
}
