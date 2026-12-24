package io.github.kvth.hiroi.anki

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class MarkerCatalogTest {
    /** Yomitan's markers, as the app has them (app/src/main/assets/yomitan/markers.json) */
    private val standard = File("../app/src/main/assets/yomitan/markers.json").readText().let { JSONArray(it) }.let { a -> List(a.length()) { a.getString(it) } }
    private val available = standard + AnkiMarkers.HIROI_MARKERS + MarkedGlossary.MARKERS + listOf("single-glossary-jitendex", "single-frequency-number-jpdb")

    @Test
    fun everyMarkerHasAGroupAndADescription() {
        for (marker in available - "clipboard-image") {
            assertTrue(marker, MarkerCatalog.group(marker) != MarkerCatalog.Group.OWN)
            assertNotNull(marker, MarkerCatalog.description(marker))
        }
        assertEquals(MarkerCatalog.Group.OWN, MarkerCatalog.group("my-own"))
        assertEquals(MarkerCatalog.Group.MEANING, MarkerCatalog.group("single-glossary-jitendex"))
        assertEquals(MarkerCatalog.Group.EXAMPLES, MarkerCatalog.group("tatoeba-sentence-audio"))
    }

    @Test
    fun fieldNamesSuggestMarkers() {
        // The guess comes first, then the others like it
        assertEquals(listOf("glossary", "glossary-brief", "glossary-first", "glossary-no-dictionary", "glossary-summary", "single-glossary-jitendex"),
            MarkerCatalog.suggestions("Glossary", available))
        assertEquals("glossary-summary", MarkerCatalog.suggestions("ShortMeaning", available).first())
        assertEquals("expression", MarkerCatalog.suggestions("Expression", available).first())
        assertEquals("furigana-plain", MarkerCatalog.suggestions("ExpressionFurigana", available).first())
        assertEquals("sentence-furigana", MarkerCatalog.suggestions("SentenceFurigana", available).first())
        assertEquals(listOf("example-sentence-audio"), MarkerCatalog.suggestions("SentenceAudio", available))
        assertEquals("document-title", MarkerCatalog.suggestions("MiscInfo", available).first())
        assertTrue("single-frequency-number-jpdb" in MarkerCatalog.suggestions("FreqSort", available))
        assertEquals(listOf("kanji-strokes"), MarkerCatalog.suggestions("KanjiStrokes", available))
        assertEquals("kanji-tree", MarkerCatalog.suggestions("Decomposition", available).first())
        assertEquals(listOf("screenshot-box", "screenshot-picture-box"), MarkerCatalog.suggestions("ScreenshotBox", available))
        assertEquals(listOf("example-sentences", "tatoeba-sentences", "immersion-kit-sentences"), MarkerCatalog.suggestions("ExampleSentences", available))
        assertEquals("marked-glossary", MarkerCatalog.suggestions("SelectionText", available).first())
        assertEquals("marked-glossary", MarkerCatalog.suggestions("MarkedDefinition", available).first())
        assertEquals("conjugations", MarkerCatalog.suggestions("Conjugations", available).first())
        assertTrue("conjugations" in MarkerCatalog.suggestions("Conjugation", available))
        // The hint written for the card, and the comment on the word, which is like it
        assertEquals(listOf("hint", "comment"), MarkerCatalog.suggestions("Hint", available))
        // Only markers that can be used
        assertEquals(listOf("glossary"), MarkerCatalog.suggestions("Meaning", listOf("glossary", "expression")))
    }
}
