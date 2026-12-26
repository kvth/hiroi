package io.github.kvth.hiroi.translation

import io.github.kvth.hiroi.settings.MemoryStore
import org.junit.Assert.assertEquals
import org.junit.Test

class TranslationSettingsTest {
    private val store = MemoryStore()
    private val settings = TranslationSettings(store)

    @Test
    fun intoEnglishAndGermanUnlessChosenOtherwise() {
        assertEquals(listOf("en", "de"), settings.targets)
        settings.target = "de"
        // Never twice
        assertEquals(listOf("de"), settings.targets)
        settings.target = "fr"
        settings.moreTargets = listOf("it", "en", "de")
        // The target first, the others in the list's order
        assertEquals(listOf("en", "de", "it"), TranslationSettings(store).moreTargets)
        assertEquals(listOf("fr", "en", "de", "it"), settings.targets)
        settings.moreTargets = emptyList()
        assertEquals(listOf("fr"), settings.targets)
    }
}
