package ua.syrnykcast.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs

// The cases of `crates/syrnyk-client/src/lib.rs`, so both apps accept and refuse the same addresses.
class AddressTest {
    private fun ok(typed: String) = assertIs<ParsedAddress.Ok>(parseAddress(typed), typed).base

    private fun refused(typed: String) = assertIs<ParsedAddress.Refused>(parseAddress(typed), typed).error

    @Test
    fun typedAddressesBecomeOrigins() {
        assertEquals("https://stream.example.ua", ok("stream.example.ua"))
        assertEquals("https://stream.example.ua", ok("  https://Stream.Example.ua/studio?x=1 "))
        assertEquals("https://stream.example.ua:8443", ok("https://stream.example.ua:8443/"))
        assertEquals("https://stream.example.ua", ok("https://stream.example.ua:443"))
        assertEquals("http://localhost:8080", ok("http://localhost:8080"))
        assertEquals("http://127.0.0.1:8080", ok("http://127.0.0.1:8080"))
        assertEquals("http://[::1]:8080", ok("http://[::1]:8080"))
        assertEquals("https://xn--h1aagkoe.xn--j1amh", ok("сирник.укр"))
    }

    @Test
    fun twitchAndYoutubeChannelsAreRecognised() {
        for (typed in listOf("twitch.tv/Olena_UA", "https://www.twitch.tv/olena_ua/", "m.twitch.tv/olena_ua")) {
            assertEquals("https://www.twitch.tv/olena_ua", ok(typed))
        }
        assertEquals("https://www.youtube.com/@olena.ua", ok("youtube.com/@olena.ua/streams"))
        assertEquals("https://www.youtube.com/channel/UCabc_123-x", ok("https://www.youtube.com/channel/UCabc_123-x"))
        for (bad in listOf("twitch.tv", "twitch.tv/a", "twitch.tv/olena/videos", "youtube.com/watch?v=1", "youtube.com/@")) {
            assertEquals(AddressError.Invalid, refused(bad))
        }
        val twitch = Channel(base = "https://www.twitch.tv/olena_ua", name = "olena_ua")
        assertEquals(Source.Twitch, twitch.source)
        assertEquals("https://www.twitch.tv/popout/olena_ua/chat", twitch.chatPage())
        assertEquals("https://www.twitch.tv/olena_ua", twitch.watchPage())
        val youtube = twitch.copy(base = "https://www.youtube.com/@olena.ua")
        assertEquals(Source.YouTube, youtube.source)
        assertEquals("https://www.youtube.com/@olena.ua/live", youtube.watchPage())
        assertEquals("@olena.ua", Channel.platformName(youtube.base))
    }

    @Test
    fun unsafeAddressesAreRefused() {
        assertEquals(AddressError.NotSecure, refused("http://stream.example.ua"))
        assertEquals(AddressError.NotSecure, refused("http://192.168.1.5"))
        assertEquals(AddressError.NotSecure, refused("http://127.0.0.1.example.ua"))
        assertEquals(AddressError.Credentials, refused("https://user:pass@stream.example.ua"))
        for (bad in listOf("", "просто текст", "ftp://stream.example.ua", "javascript:alert(1)", "file:///etc/passwd",
            "https://", "https://exa mple.ua", "https://example.ua:99999", "https://a:b:c")) {
            refused(bad)
        }
    }
}
