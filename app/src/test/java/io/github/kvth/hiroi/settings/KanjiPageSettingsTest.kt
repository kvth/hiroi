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
}
