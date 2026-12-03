package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.anki.Furigana.Segment
import org.junit.Assert.assertEquals
import org.junit.Test

class ScreenWordsTest {
    // 昨日、寿司を食べた。 as the dictionaries split it
    private val words = listOf(
        listOf(Segment("昨日", "きのう")),
        listOf(Segment("、", null)),
        listOf(Segment("寿司", "すし")),
        listOf(Segment("を", null)),
        listOf(Segment("食", "た"), Segment("べた", null)),
        listOf(Segment("。", null)),
    )

    @Test
    fun readingsOverEachWordsKanjiAndWhereTheWordsAre() {
        val screen = ScreenWords.of(words)
        assertEquals(listOf(Ruby(0, 2, "きのう"), Ruby(3, 5, "すし"), Ruby(6, 7, "た")), screen.rubies)
        // Punctuation is no word
        assertEquals(listOf(0..1, 3..4, 5..5, 6..8), screen.words)
    }

    @Test
    fun noReadingsForTheWordsYouHaveNorWhereThePageGivesThem() {
        // 寿司 is in Anki (marked 3..4); the page has <ruby> over 昨日
        val screen = ScreenWords.of(words, known = listOf(3..4), given = listOf(Ruby(0, 2, "きのう")))
        assertEquals(listOf(Ruby(6, 7, "た")), screen.rubies)
        // Still words
        assertEquals(listOf(0..1, 3..4, 5..5, 6..8), screen.words)
    }

    @Test
    fun aKnownWordInsideALongerOneDoesntHideTheLongersReadings() {
        // 食 alone known: 食べた is still a word of its own
        assertEquals(listOf(Ruby(0, 2, "きのう"), Ruby(3, 5, "すし"), Ruby(6, 7, "た")), ScreenWords.of(words, known = listOf(6..6)).rubies)
    }

    @Test
    fun theWholeTextIsCounted() {
        // Latin text no word starts in, then a word
        val screen = ScreenWords.of(Furigana.forText("OK 本") { text, i -> if (text[i] == '本') Furigana.TermGroupLike("本", "本", "ほん") else null })
        assertEquals(listOf(Ruby(3, 4, "ほん")), screen.rubies)
        assertEquals(listOf(3..3), screen.words)
    }
}
