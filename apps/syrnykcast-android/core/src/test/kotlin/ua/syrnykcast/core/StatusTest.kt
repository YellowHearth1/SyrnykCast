package ua.syrnykcast.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class StatusTest {
    @Test
    fun statusesAndChannelsAreReadCarefully() {
        val state = parseStatus("""{"live": true, "title": "Етер\u0007", "game": "Hitman", "viewers": 3, "live_since_ms": 1000}""")
        assertEquals(StreamState(live = true, title = "Етер", game = "Hitman", viewers = 3, liveSinceMs = 1000), state)
        assertEquals(StreamState(), parseStatus("<html>"))
        assertFalse(parseStatus("""{"live": "yes"}""").live)
        assertFalse(parseStatus("""{"live": "true"}""").live)
        assertNull(parseStatus("""{"live": false, "live_since_ms": 1000}""").liveSinceMs)
        assertEquals(0, parseStatus("""{"live": true, "viewers": -4}""").viewers)
        assertEquals(
            ChannelInfo(name = "Канал", avatar = "abc123", banner = null),
            parseChannel("""{"site_name": "Канал", "avatar": "abc123", "banner": "../x"}"""),
        )
        assertNull(parseChannel("""{"title": "не той сайт"}"""))
        assertNull(parseChannel("[]"))
    }

    @Test
    fun onlyAStreamThatStartsIsAnnounced() {
        val watch = LiveWatch()
        assertFalse(watch.started("a", true), "already running when the app opened")
        assertFalse(watch.started("b", false))
        assertTrue(watch.started("b", true))
        assertFalse(watch.started("b", true), "once per start")
        watch.forget("b")
        assertFalse(watch.started("b", true))
    }
}
