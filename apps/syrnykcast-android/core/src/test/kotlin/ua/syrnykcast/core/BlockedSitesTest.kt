package ua.syrnykcast.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertNull

class BlockedSitesTest {
    // A made-up key for the tests, the same as in the Rust tests of blocked_sites.
    private val key = "7e7e9c42a91bfef19fa929e5fda1b72e0ebc1a4c1141673e2794234d86addf4e" // gitleaks:allow

    private val example = BlockedSites.parse(
        """
        # comment
        [[site]]
        domain = "Spam.Example"   # its subdomains too
        added = "2026-12-12"
        reason_uk = "Бот засипає чати \"посиланнями\"."
        reason_en = "A bot floods chats with links."

        [[site]]
        key = "${key.uppercase()}"
        added = "2026-12-13"
        reason_uk = "Те саме з іншого домену."
        reason_en = "The same from another domain."
        """.trimIndent(),
    )

    @Test
    fun theShippedListIsValid() {
        // Throws on a malformed file; the list may well be empty.
        BlockedSites.builtIn.sites.forEach { assertNotNull(it.reasonUk) }
    }

    @Test
    fun listedSitesAndTheirSubdomainsAreFound() {
        assertEquals(2, example.sites.size)
        assertEquals("Бот засипає чати \"посиланнями\".", example.forAddress("https://live.spam.example:8443/x")?.reasonUk)
        assertNotNull(example.forHost("SPAM.example."))
        assertNull(example.forHost("notspam.example"))
        assertNull(example.forAddress("https://stream.example.ua"))
        assertEquals(key, example.sites[1].key)
    }

    @Test
    fun brokenListsAreRefused() {
        val entry = "[[site]]\nadded = \"2026-12-12\"\nreason_uk = \"Так\"\nreason_en = \"Yes\"\n"
        for (bad in listOf(
            "domain = \"a.example\"",
            entry,
            entry + "domain = \"not a domain\"",
            entry + "key = \"abc\"",
            entry + "domain = \"a.example\"\nsurprise = \"1\"",
            entry + "domain = \"a.example\"\ndomain = \"b.example\"",
            entry + "domain = 'a.example'",
            entry.replace("2026-12-12", "12.12.2026") + "domain = \"a.example\"",
        )) {
            assertFailsWith<BlockedSitesFormatException>(bad) { BlockedSites.parse(bad) }
        }
    }
}
