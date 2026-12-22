package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.TermEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.TermMeta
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

    @Test
    fun theWordsRankFromItsFrequencyLists() {
        fun freq(value: String, dictionary: String, expression: String = "新しい") = TermMeta(expression, "freq", "[$value]", dictionary)
        fun brief(vararg meta: TermMeta, occurrenceBased: Set<String> = emptySet()) =
            ResultBrief.of(LookupResult(0, 3, listOf(word(entry("[\"new\"]")).copy(meta = meta.toList())), emptyList()), occurrenceBased)?.rank
        assertNull(brief())
        // One list: its lowest rank for the word
        assertEquals(480, brief(freq("480", "JPDB"), freq("900", "JPDB")))
        // Another reading's, another word's and a list of occurrences aren't
        assertEquals(480, brief(freq("480", "JPDB"), freq("""{"reading":"あらた","frequency":5}""", "JPDB"), freq("3", "JPDB", "新"), freq("100000", "Count"), occurrenceBased = setOf("Count")))
        // Several: their harmonic mean
        assertEquals(240, brief(freq("160", "JPDB"), freq("480", "BCCWJ")))
        // Found from text with kanji, the spelling's ranks; from text in kana, the better of those and those in kana (㋕)
        val inKana = freq("""{"value":90,"displayValue":"90㋕"}""", "JPDB")
        assertEquals(480, brief(freq("480", "JPDB"), inKana))
        val fromKana = ResultBrief.of(LookupResult(0, 5, listOf(word(entry("[\"new\"]")).copy(source = "あたらしい", meta = listOf(freq("480", "JPDB"), inKana))), emptyList()))
        assertEquals(90, fromKana?.rank)
    }
}
