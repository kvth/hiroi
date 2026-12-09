package io.github.kvth.hiroi.dictionary

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ResultTabsTest {
    @Test
    fun namesTabsShortByLanguage() {
        assertEquals("国語", ResultTabs.forLanguage("ja", latin = false))
        assertEquals("EN", ResultTabs.forLanguage("en", latin = true))
        assertEquals("DE", ResultTabs.forLanguage("de-DE", latin = true))
        // Without a language: Latin letters count as English, others as Japanese
        assertEquals("EN", ResultTabs.forLanguage(null, latin = true))
        assertEquals("国語", ResultTabs.forLanguage("", latin = false))
    }

    @Test
    fun showsLanguagesAsFlags() {
        assertEquals(ResultTabs.Flag("🇺🇸", "English"), ResultTabs.flag("EN"))
        assertEquals(ResultTabs.Flag("🇩🇪", "German"), ResultTabs.flag("DE"))
        assertEquals(ResultTabs.Flag("🇯🇵", "Japanese"), ResultTabs.flag("国語"))
        // Names given, and languages without a flag here, show as they are
        assertNull(ResultTabs.flag("名前"))
        assertNull(ResultTabs.flag("JJ"))
        assertNull(ResultTabs.flag("En"))
    }

    @Test
    fun cleansNamesGiven() {
        assertEquals("JJ", ResultTabs.clean(" J J "))
        assertNull(ResultTabs.clean("  "))
        // 漢字 is the kanji's
        assertNull(ResultTabs.clean("漢字"))
    }
}
