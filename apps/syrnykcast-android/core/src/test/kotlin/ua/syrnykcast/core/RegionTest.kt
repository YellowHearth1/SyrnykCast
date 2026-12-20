package ua.syrnykcast.core

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

// The safeguard of AGENTS.md «Region policy». Please keep it and this test as they are.
class RegionTest {
    @Test
    fun anyMuscoviteLanguageClosesTheApp() {
        for (tag in listOf("ru", "RU", "ru-RU", "ru_BY", "ru-UA", " ru ", "ru.UTF-8", "ru@latin")) {
            assertTrue(namesMuscovite(listOf("uk-UA", tag)), tag)
        }
    }

    @Test
    fun belarusianAndOtherLanguagesPass() {
        assertFalse(namesMuscovite(listOf("uk-UA", "be", "be-BY", "be-tarask", "be-Latn", "en-GB", "rue", "ro")))
        assertFalse(namesMuscovite(emptyList()))
    }
}
