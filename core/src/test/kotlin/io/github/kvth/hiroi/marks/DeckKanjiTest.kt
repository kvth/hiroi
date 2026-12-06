package io.github.kvth.hiroi.marks

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DeckKanjiTest {
    private val fieldWords = mapOf(
        "食べる" to listOf(RuleNote("learning", 1), RuleNote("mature", 1)),
        "食事" to listOf(RuleNote("new", 2)),
        "事故" to listOf(RuleNote("mature", 3)),
        "見る" to listOf(RuleNote("leech", 4)),
        "虜" to listOf(RuleNote("new", 5)),
    )
    private val deck = DeckKanji(
        // 擒: another spelling of 虜, from the field script
        fieldWords + ("擒" to listOf(RuleNote("new", 5))),
        fieldWords,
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
        assertEquals(setOf("食", "事", "故", "虜", "擒"), deck.kanji)
    }

    @Test
    fun onlyTheNotesChosenFieldsColourAKanji() {
        assertEquals("new", deck.rule("虜"))
        // 擒 is only another spelling of 虜: it lists the word but isn't coloured by it
        assertEquals(listOf("擒" to "new"), deck.words("擒").map { it.word to it.rule })
        assertNull(deck.rule("擒"))
    }
}
