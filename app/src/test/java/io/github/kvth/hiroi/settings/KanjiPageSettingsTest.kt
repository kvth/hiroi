package io.github.kvth.hiroi.settings

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class KanjiPageSettingsTest {
    private val store = MemoryStore()
    private val settings = KanjiPageSettings(store)

    @Test
    fun handwritingIsMlKitUntilAnotherIsChosen() {
        assertEquals(KanjiPageSettings.ML_KIT, settings.handwriting)
        settings.handwriting = KanjiPageSettings.STROKES
        assertEquals(KanjiPageSettings.STROKES, KanjiPageSettings(store).handwriting)
        settings.handwriting = KanjiPageSettings.OCR
        assertEquals(KanjiPageSettings.OCR, settings.handwriting)
        // One it doesn't know (from a newer version's backup)
        store.edit().putString("handwriting", "camera").apply()
        assertEquals(KanjiPageSettings.ML_KIT, settings.handwriting)
    }

    @Test
    fun strictStrokeOrderIsOffUntilTurnedOn() {
        assertFalse(settings.strictStrokeOrder)
        settings.strictStrokeOrder = true
        assertTrue(KanjiPageSettings(store).strictStrokeOrder)
    }

    @Test
    fun practisesTheEasiestKankenLevelUntilAnotherIsChosen() {
        assertFalse(settings.kanken)
        assertEquals("10", settings.practiceKanken)
        settings.practiceSource = KanjiPageSettings.FROM_KANKEN
        settings.practiceKanken = "pre-2"
        assertEquals(KanjiPageSettings.FROM_KANKEN, KanjiPageSettings(store).practiceSource)
        assertEquals("pre-2", KanjiPageSettings(store).practiceKanken)
        store.edit().putString("practiceKanken", "11").apply()
        assertEquals("10", settings.practiceKanken)
    }
}
