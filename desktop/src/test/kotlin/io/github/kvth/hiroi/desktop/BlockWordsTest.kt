package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.Furigana.Segment
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class BlockWordsTest {
    @Test
    fun wordsArePlacedInTheTextAndPunctuationLeftOut() {
        val text = "今日は、晴れ。"
        val segments = listOf(
            listOf(Segment("今日", "きょう")), listOf(Segment("は", null)), listOf(Segment("、", null)),
            listOf(Segment("晴", "は"), Segment("れ", null)), listOf(Segment("。", null)),
        )
        assertEquals(listOf(0 to 2, 2 to 3, 4 to 6), BlockWords.of(text, segments))
    }

    @Test
    fun withoutWordsThereAreNone() {
        assertNull(BlockWords.of("今日は", emptyList()))
        assertNull(BlockWords.of("。", listOf(listOf(Segment("。", null)))))
    }
}
