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

    @Test
    fun stepsToTheNextWordAndBackPastPunctuation() {
        val screen = ScreenWords.of(words)
        // From 昨日 over 、 to 寿司, then を
        assertEquals(3..4, screen.step(0 to 2, next = true))
        assertEquals(5..5, screen.step(3 to 5, next = true))
        assertEquals(0..1, screen.step(3 to 5, next = false))
        // Nothing looked up yet: the first or last word
        assertEquals(0..1, screen.step(null, next = true))
        assertEquals(6..8, screen.step(null, next = false))
        // At either end, nowhere
        assertEquals(null, screen.step(6 to 9, next = true))
        assertEquals(null, screen.step(0 to 2, next = false))
    }

    @Test
    fun aWordLookedUpFromWithinOneStepsOnFromItsEndAndBackToItsStart() {
        val screen = ScreenWords.of(words)
        // 司 tapped (4 to 5): on to を, back to 寿司
        assertEquals(5..5, screen.step(4 to 5, next = true))
        assertEquals(3..4, screen.step(4 to 5, next = false))
        // A lookup longer than the split (寿司を as one, 3 to 6) goes on after all of it
        assertEquals(6..8, screen.step(3 to 6, next = true))
    }
}
