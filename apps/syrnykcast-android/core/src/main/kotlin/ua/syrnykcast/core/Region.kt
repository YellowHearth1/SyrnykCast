package ua.syrnykcast.core

/**
 * The refusal for a muscovite interface (В-648…В-650, AGENTS.md «Region policy»): muscovy is
 * waging a war against Ukraine, and the app serves no muscovite interface. True when any of the
 * system's languages names muscovite in any form (`ru`, `ru-RU`, `ru_BY` and the like).
 * Belarusian (`be`, `be-BY`, `be-tarask`) is never taken for it. Same rule as `guardRegion` in
 * `apps/syrnykcast-app/ui/app.js`; nothing is stored or sent anywhere.
 */
public fun namesMuscovite(languageTags: Iterable<String>): Boolean =
    languageTags.any { tag -> tag.trim().lowercase().split('-', '_', '.', '@').first() == "ru" }
