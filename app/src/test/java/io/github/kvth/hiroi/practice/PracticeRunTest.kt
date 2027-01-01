package io.github.kvth.hiroi.practice

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.random.Random

/** Writing practice's runs through a set: how a character written is graded, and what's missed. */
class PracticeRunTest {
    private fun attempt(vararg kinds: String, hints: Int = 0, shown: Boolean = false) = Attempt().apply {
        kinds.forEach { mistake(it) }
        repeat(hints) { hint(it) }
        this.shown = shown
    }

    @Test
    fun aCharacterIsRightWithoutHelpSlipsATimeOrTwoAndIsMissedOtherwise() {
        assertEquals(Outcome.RIGHT, attempt().outcome())
        assertEquals(Outcome.SLIPS, attempt("order").outcome())
        assertEquals(Outcome.SLIPS, attempt("direction", hints = 1).outcome())
        assertEquals(Outcome.MISSED, attempt("order", "shape", "direction").outcome())
        // Shown whole, or a stroke left out, is a miss
        assertEquals(Outcome.MISSED, attempt(shown = true).outcome())
        assertEquals(Outcome.MISSED, attempt("missing").outcome())
    }

    @Test
    fun eachStrokeHintedCountsOnce() {
        val attempt = attempt()
        listOf(2, 3, 2).forEach { attempt.hint(it) }
        assertEquals(2, attempt.hints)
        assertEquals(Outcome.SLIPS, attempt.outcome())
        attempt.hint(4)
        assertEquals(Outcome.MISSED, attempt.outcome())
    }

    @Test
    fun theFirstAttemptCountsUnlessItWasRightAfterAll() {
        val run = PracticeRun(listOf(PracticeItem("右"), PracticeItem("左"), PracticeItem("あ")))
        assertEquals("右", run.current?.character)
        assertEquals(Outcome.MISSED, run.finish(attempt(shown = true)))
        // Written again, right: still missed
        assertEquals(Outcome.MISSED, run.finish(attempt()))
        assertTrue(run.next())
        assertEquals(Outcome.SLIPS, run.finish(attempt("order")))
        run.wroteItRight()
        assertEquals(Outcome.RIGHT, run.outcome(1))
        assertTrue(run.next())
        assertEquals(Outcome.SLIPS, run.finish(attempt("shape", "shape")))
        assertFalse(run.next())
        assertTrue(run.isOver)
        assertEquals(listOf("右", "あ"), run.missed.map { it.character })
        assertEquals(listOf(1, 1, 1), Outcome.entries.map { run.count(it) })
        // The order mistake of 左, right after all, isn't counted
        assertEquals(listOf("shape" to 2), run.mistakes)
    }

    @Test
    fun goesBackAndForthKeepingWhatWasWritten() {
        val run = PracticeRun(listOf(PracticeItem("右"), PracticeItem("左"), PracticeItem("上")))
        assertFalse(run.previous())
        // The first passed over, the second missed, back to both
        assertTrue(run.next())
        assertEquals(Outcome.MISSED, run.finish(attempt(shown = true)))
        assertTrue(run.previous())
        assertEquals("右", run.current?.character)
        assertEquals(null, run.outcome(0))
        assertEquals(Outcome.SLIPS, run.finish(attempt("room")))
        assertTrue(run.next())
        assertEquals(Outcome.MISSED, run.finish(attempt()))
        assertTrue(run.next())
        assertFalse(run.next())
        // The one passed over at the end isn't missed
        assertEquals(listOf("右", "左"), run.missed.map { it.character })
        assertEquals(listOf(0, 1, 1), Outcome.entries.map { run.count(it) })
    }

    @Test
    fun aRunTakesAsManyAsAskedInOrderOrShuffled() {
        val set = "一二三四五六七八九十".map { PracticeItem(it.toString()) }
        assertEquals("一二三", PracticeRun.of(set, 3, shuffle = false).items.joinToString("") { it.character })
        assertEquals(10, PracticeRun.of(set, 0, shuffle = false).items.size)
        val shuffled = PracticeRun.of(set, 0, shuffle = true, random = Random(1)).items
        assertEquals(set.toSet(), shuffled.toSet())
        assertTrue(shuffled != set)
    }
}

/** The kanji of a text to practise, and a word's cue. */
class PracticeCueTest {
    @Test
    fun aTextsKanjiInOrderEachOnce() {
        assertEquals(listOf("勉", "強", "会", "社", "𠮟"), PracticePage.kanjiOf("勉強の会社で勉強、𠮟る"))
        assertEquals(emptyList<String>(), PracticePage.kanjiOf("ひらがな カタカナ abc 々"))
    }

    @Test
    fun aWordCuesItsKanjiLeftOut() {
        assertEquals("○強", PracticePage.blanked("勉強", "勉"))
        assertEquals("○々", PracticePage.blanked("人々", "人"))
    }
}
