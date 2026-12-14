package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.TermEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ResultBriefTest {
    private fun entry(glossary: String) = TermEntry("新しい", "あたらしい", "", "adj-i", 0, glossary, 0, "", "Jitendex")
    private fun word(vararg entries: TermEntry) = TermGroup("新しい", "あたらしい", "新しい", emptyList(), entries.toList(), emptyList())

    @Test
    fun theFirstWordsFirstMeanings() {
        // Jitendex: the glossary list among tags and an example
        val jitendex = """[{"type":"structured-content","content":[
            {"tag":"span","data":{"content":"part-of-speech-info"},"content":"adjective"},
            {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"new"},{"tag":"li","content":"novel"},{"tag":"li","content":"fresh"},{"tag":"li","content":"recent"}]},
            {"tag":"div","data":{"content":"example-sentence"},"content":"新しい車"}]}]"""
        val other = TermGroup("新", "しん", "新", emptyList(), listOf(entry("[\"new\"]")), emptyList())
        assertEquals(ResultBrief("新しい", "あたらしい", "new; novel; fresh"), ResultBrief.of(LookupResult(0, 3, listOf(word(entry(jitendex)), other), emptyList())))
    }

    @Test
    fun anEntryWithoutMeaningsIsPassedOver() {
        // A form of another word: [term, [rules]]
        val brief = ResultBrief.of(LookupResult(0, 3, listOf(word(entry("""[["新しい", ["adj-i"]]]"""), entry("[\"new\"]"))), emptyList()))
        assertEquals("new", brief?.meaning)
    }

    @Test
    fun noReadingForAKanaWord() {
        val kana = TermGroup("いつ", "いつ", "いつ", emptyList(), listOf(entry("[\"when\"]")), emptyList())
        assertEquals(ResultBrief("いつ", "", "when"), ResultBrief.of(LookupResult(0, 2, listOf(kana), emptyList())))
    }

    @Test
    fun aKanjiWhenOnlyKanjiWereFound() {
        val kanji = KanjiEntry("損", "ソン", "そこ.なう そこ.ねる", "", listOf("damage", "loss", "disadvantage", "hurt"))
        assertEquals(ResultBrief("損", "ソン、そこ.なう、そこ.ねる", "damage; loss; disadvantage"), ResultBrief.of(LookupResult(0, 1, emptyList(), listOf(kanji))))
        assertNull(ResultBrief.of(LookupResult(0, 1, emptyList(), emptyList())))
    }
}
