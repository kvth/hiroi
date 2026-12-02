package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.ResultSection
import io.github.kvth.hiroi.dictionary.TermGroup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class RubyTest {
    private fun term(expression: String, reading: String, source: String) = TermGroup(expression, reading, source, emptyList(), emptyList(), emptyList())

    @Test
    fun readsTheTextAsItsFuriganaSays() {
        // 今日は<ruby>漢字<rt>かんじ</rt></ruby>を<ruby>読<rt>よ</rt></ruby>みます。
        val text = "今日は漢字を読みます。"
        val rubies = listOf(Ruby(3, 5, "かんじ"), Ruby(6, 7, "よ"))
        assertEquals("かんじ", furigana(text, rubies, 3, 5))
        // Up to the last ruby: what comes after it may be inflected
        assertEquals("かんじをよ", furigana(text, rubies, 3, 10))
        assertEquals("よ", furigana(text, rubies, 6, 10))
        // From inside a ruby's base, from where none starts, past a kanji without one
        assertNull(furigana(text, rubies, 4, 5))
        assertNull(furigana(text, rubies, 0, 3))
        assertEquals("かんじ", furigana("漢字分", listOf(Ruby(0, 2, "かんじ")), 0, 3))
        // A ruby that the text ends inside of
        assertNull(furigana(text, rubies, 3, 4))
        // Katakana furigana, a ruby per character
        assertEquals("とうきょう", furigana("東京", listOf(Ruby(0, 1, "トウ"), Ruby(1, 2, "きょう")), 0, 2))
    }

    @Test
    fun putsTheWordsReadAsTheFuriganaSaysFirst() {
        val result = LookupResult(0, 3, listOf(term("今日は", "こんにちは", "今日は"), term("今日", "こんにち", "今日"), term("今日", "きょう", "今日"), term("今", "いま", "今")), emptyList())
        val rubies = listOf(Ruby(0, 2, "きょう"))
        assertEquals(listOf("きょう", "こんにちは", "こんにち", "いま"), result.byFurigana("今日は", rubies).terms.map { it.reading })
        // Katakana readings fit too
        val katakana = LookupResult(0, 1, listOf(term("生", "せい", "生"), term("生", "ナマ", "生")), emptyList())
        assertEquals(listOf("ナマ", "せい"), katakana.byFurigana("生", listOf(Ruby(0, 1, "なま"))).terms.map { it.reading })
        // As it was without furigana, where none fits, and for a search's sections
        assertSame(result, result.byFurigana("今日は", emptyList()))
        assertSame(result, result.byFurigana("今日は", listOf(Ruby(0, 2, "あした"))))
        val sections = result.copy(sections = listOf(ResultSection(0, "words")))
        assertSame(sections, sections.byFurigana("今日は", rubies))
    }
}
