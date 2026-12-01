package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.SentenceParsing
import io.github.kvth.hiroi.settings.MemoryStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DictionarySettingsTest {
    private val store = MemoryStore()
    private val settings = DictionarySettings(store)

    @Test
    fun lookupOptionsAreYomitansUntilChosen() {
        assertEquals(DictionaryOptions(scanLength = 16, maxResults = 32), settings.options())
        settings.scanLength = 500
        settings.maxResults = 0
        assertEquals(DictionaryOptions(scanLength = 100, maxResults = 1), settings.options())
    }

    @Test
    fun collapsibleDefinitionsFollowTheirDictionary() {
        settings.setCollapsible("Jitendex [2026-11-01]", "collapsed")
        settings.setCollapsible("JMdict", "expanded")
        settings.setCollapsible("JMdict", DictionarySettings.NOT_COLLAPSIBLE)
        settings.setCollapsible("Wadoku", "folded")
        assertEquals(mapOf("Jitendex [2026-11-01]" to "collapsed"), settings.definitionsCollapsible)
        // An update that changes the title keeps it
        settings.rename("Jitendex [2026-11-01]", "Jitendex [2026-12-01]")
        assertEquals(mapOf("Jitendex [2026-12-01]" to "collapsed"), settings.definitionsCollapsible)
    }

    @Test
    fun sentenceParsingIsOnlyKeptIfItsNotYomitansDefault() {
        settings.sentenceParsing = SentenceParsing()
        assertNull(store.getString("sentence_parsing", null))
        val mine = SentenceParsing(scanExtent = 50, mode = "newlines")
        settings.sentenceParsing = mine
        assertEquals(mine, settings.sentenceParsing)
    }
}
