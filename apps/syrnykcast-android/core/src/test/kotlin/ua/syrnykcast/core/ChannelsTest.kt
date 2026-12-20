package ua.syrnykcast.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ChannelsTest {
    private fun Library.added(base: String, name: String, avatar: String? = null) =
        assertIs<LibraryResult.Ok>(add(base, ChannelInfo(name, avatar))).library

    @Test
    fun theListSurvivesSavingAndRefusesRepeats() {
        var library = Library().added("https://a.example.ua", "Канал Олени", "ab12")
        assertEquals(LibraryResult.Failed(LibraryError.Duplicate), library.add("https://a.example.ua", ChannelInfo("Знову")))
        library = library.added("https://b.example.ua", "  ")
        assertEquals("https://b.example.ua", library.get("https://b.example.ua")?.name)
        library = assertNotNull(library.setNotify("https://a.example.ua", false))
        val restored = assertIs<LibraryResult.Ok>(Library.fromJson(library.toJson())).library
        assertEquals(library, restored)
        assertFalse(restored.get("https://a.example.ua")!!.notify)
        val without = assertNotNull(restored.remove("https://a.example.ua"))
        assertNull(without.remove("https://a.example.ua"))
    }

    @Test
    fun savedFilesAreChecked() {
        assertEquals(LibraryResult.Failed(LibraryError.Damaged), Library.fromJson("{не json"))
        val newer = """{"version": ${LIBRARY_VERSION + 1}, "channels": []}"""
        assertEquals(LibraryResult.Failed(LibraryError.TooNew), Library.fromJson(newer))
        // A file of the Tauri app, written before pictures and notifications existed.
        val old = """{"version": 1, "channels": [{"base": "https://a.example.ua", "name": "A"}]}"""
        val channel = assertIs<LibraryResult.Ok>(Library.fromJson(old)).library.channels.single()
        assertTrue(channel.notify, "missing fields get defaults")
        assertNull(channel.banner)
        assertTrue(""""version": 1""" in Library().toJson(), "the version is always written")
    }

    @Test
    fun theListHasALimit() {
        var library = Library()
        repeat(MAX_CHANNELS) { library = library.added("https://c$it.example.ua", "C") }
        assertEquals(LibraryResult.Failed(LibraryError.Full), library.add("https://more.example.ua", ChannelInfo("M")))
    }

    @Test
    fun newNamesAndPicturesAreTakenOver() {
        val library = Library().added("https://a.example.ua", "Старе")
        val fresh = ChannelInfo("Нове", "ab", "cd")
        val updated = assertNotNull(library.updateInfo("https://a.example.ua", fresh))
        assertNull(updated.updateInfo("https://a.example.ua", fresh))
        assertEquals("Нове", updated.channels[0].name)
        assertNull(updated.updateInfo("https://b.example.ua", ChannelInfo("")))
    }

    @Test
    fun picturesAndPagesStayOnTheChannelSite() {
        val channel = Channel("https://a.example.ua", "A", avatar = "ab12", banner = "cd34")
        assertEquals("https://a.example.ua/avatars/ab12", channel.avatarUrl)
        assertEquals("https://a.example.ua/avatars/cd34", channel.bannerUrl)
        assertEquals("https://a.example.ua/chat", channel.chatPage())
        assertEquals("https://a.example.ua/", channel.watchPage())
        assertNull(channel.copy(avatar = "../../etc").avatarUrl)
    }

    @Test
    fun namesLoseControlCharactersAndLength() {
        assertEquals("Етер", short("Етер\u0007", 200))
        assertEquals("😀😀", short("😀😀😀", 2), "emoji count as one character")
    }
}
