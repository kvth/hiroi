package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.LookupText
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class TextsTest {
    @Test
    fun everyLookupTextHasTheAppsString() {
        for (text in LookupText.entries) assertNotEquals(text.name, text.name.lowercase(), Texts.get(text))
        assertEquals("No dictionary entry found", Texts.get(LookupText.NO_MATCH))
        assertEquals("3 contexts", Texts.get(LookupText.ANKI_CONTEXTS, 3))
    }

    @Test
    fun androidsEscapesAreUndone() {
        assertEquals("Hiroi's overlay", Texts.unescape("Hiroi\\'s overlay"))
        assertEquals("two\nlines", Texts.unescape("two\\nlines"))
        assertEquals("  kept  ", Texts.unescape("\"  kept  \""))
    }
}
