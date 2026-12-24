package ua.syrnykcast.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue

// The same cases as `syrnyk_client::hidden::tests`, so both apps hide the same streamers.
class HiddenTest {
    private val olena = Triple("https://olena.example.ua", "Stardew Valley", listOf("затишне", "ферма"))

    private fun Hidden.hides(streamer: Triple<String, String, List<String>>) = hides(streamer.first, streamer.second, streamer.third)

    @Test
    fun aHiddenChannelGameOrTopicHidesTheStreamer() {
        var hidden = Hidden()
        assertFalse(hidden.hides(olena))
        hidden = hidden.set(Hidden.Kind.TOPIC, " #Ферма ", true)
        assertTrue(hidden.hides(olena))
        hidden = hidden.set(Hidden.Kind.TOPIC, "ферма", false)
        assertFalse(hidden.hides(olena))
        hidden = hidden.set(Hidden.Kind.GAME, "stardew valley", true)
        assertTrue(hidden.hides(olena))
        assertFalse(hidden.hides("https://taras.example.ua", "Factorio", emptyList()))
        hidden = Hidden().set(Hidden.Kind.CHANNEL, "https://olena.example.ua/", true)
        assertTrue(hidden.hides(olena))
        assertFalse(hidden.hides("https://taras.example.ua", "", emptyList()))
    }

    @Test
    fun aStreamerWithoutAGameIsNotHiddenByAnEmptyOne() {
        assertFalse(Hidden(games = listOf("")).hides("https://olena.example.ua", "", emptyList()))
    }

    @Test
    fun entriesAreKeptOnceAndWithinLimits() {
        var hidden = Hidden().set(Hidden.Kind.GAME, "Factorio", true).set(Hidden.Kind.GAME, " factorio ", true)
        assertEquals(listOf("factorio"), hidden.games)
        hidden = hidden.set(Hidden.Kind.GAME, "Minecraft", false)
        assertEquals(listOf("factorio"), hidden.games)
        assertFailsWith<Hidden.Refused.Bad> { hidden.set(Hidden.Kind.TOPIC, "  # ", true) }
        assertFailsWith<Hidden.Refused.Bad> { hidden.set(Hidden.Kind.TOPIC, "а".repeat(Hidden.MAX_CHARS + 1), true) }
        for (index in 0 until Hidden.MAX_ENTRIES) hidden = hidden.set(Hidden.Kind.TOPIC, "тема $index", true)
        assertFailsWith<Hidden.Refused.Full> { hidden.set(Hidden.Kind.TOPIC, "ще одна", true) }
        hidden = hidden.set(Hidden.Kind.TOPIC, "тема 0", false).set(Hidden.Kind.TOPIC, "ще одна", true)
        assertTrue("ще одна" in hidden.topics)
    }
}
