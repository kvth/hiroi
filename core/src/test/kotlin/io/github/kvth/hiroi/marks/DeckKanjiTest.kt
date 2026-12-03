package io.github.kvth.hiroi.marks

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DeckKanjiTest {
    private val deck = DeckKanji(
        mapOf(
            "食べる" to listOf(RuleNote("learning", 1), RuleNote("mature", 1)),
            "食事" to listOf(RuleNote("new", 2)),
            "事故" to listOf(RuleNote("mature", 3)),
            "見る" to listOf(RuleNote("leech", 4)),
        ),
        // The enabled rules, in order: leech is off
        listOf("mature", "learning", "new"),
    )

    @Test
    fun aKanjisWordsTheBestKnownFirst() {
        assertEquals(listOf("食べる" to "mature", "食事" to "new"), deck.words("食").map { it.word to it.rule })
        assertEquals("mature", deck.rule("食"))
        assertEquals("mature", deck.rule("事"))
        assertEquals("new", deck.words("事").last().rule)
        // Only by enabled rules; kana aren't kanji
        assertNull(deck.rule("見"))
        assertEquals(setOf("食", "事", "故"), deck.kanji)
    }
}
