package io.github.kvth.hiroi.stats

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.time.LocalDate
import java.time.ZoneOffset

class LookupHistoryTest {
    @get:Rule
    val temp = TemporaryFolder()

    private val file by lazy { File(temp.root, "lookups.tsv") }

    private fun at(date: String, hour: Int = 12) = LocalDate.parse(date).atTime(hour, 0).toInstant(ZoneOffset.UTC).toEpochMilli()

    @Test
    fun countsLookupsAndCardsPerWordAndKeepsThemInTheFile() {
        val history = LookupHistory(file)
        history.lookedUp("食べる", "たべる", at("2026-11-01"))
        history.lookedUp("食べる", "たべる", at("2026-11-03"))
        history.lookedUp("猫", "ねこ", at("2026-11-02"))
        history.cardAdded("食べる", "たべる", at("2026-11-03"))
        history.cardAdded("犬", "いぬ", at("2026-11-04"))
        val again = LookupHistory(file)
        assertEquals(WordStats("食べる", "たべる", 2, at("2026-11-01"), at("2026-11-03"), 1), again.stats("食べる"))
        // A card's time isn't a lookup's
        history.cardAdded("猫", "ねこ", at("2026-11-05"))
        assertEquals(at("2026-11-02"), history.stats("猫")?.last)
        history.lookedUp("犬", "いぬ", at("2026-11-06"))
        assertEquals(WordStats("犬", "いぬ", 1, at("2026-11-06"), at("2026-11-06"), 1), history.stats("犬"))
        assertEquals(WordStats("犬", "いぬ", 0, at("2026-11-04"), at("2026-11-04"), 1), again.stats("犬"))
        assertNull(again.stats("鳥"))
        // Most looked up first, then the one looked up last
        assertEquals(listOf("食べる", "猫", "犬"), again.words().map { it.word })
    }

    @Test
    fun findsTheWordsLookedUpOftenWithoutACard() {
        val history = LookupHistory(file)
        repeat(3) { history.lookedUp("食べる", "たべる", it.toLong()) }
        repeat(3) { history.lookedUp("猫", "ねこ", it.toLong()) }
        repeat(2) { history.lookedUp("犬", "いぬ", it.toLong()) }
        history.cardAdded("猫", "ねこ")
        assertEquals(setOf("食べる"), history.lookedUpAtLeast(3).keys)
        assertEquals(setOf("食べる", "犬"), history.lookedUpAtLeast(2).keys)
    }

    @Test
    fun countsByPeriodInLocalDays() {
        val history = LookupHistory(file)
        history.lookedUp("猫", "ねこ", at("2026-10-01"))
        history.lookedUp("食べる", "たべる", at("2026-11-24", hour = 0))
        history.lookedUp("食べる", "たべる", at("2026-11-29", hour = 8))
        history.lookedUp("犬", "いぬ", at("2026-11-29", hour = 9))
        history.cardAdded("犬", "いぬ", at("2026-11-29", hour = 10))
        val today = LocalDate.parse("2026-11-30")
        assertEquals(PeriodStats(0, 0, 0), history.period(1, today, ZoneOffset.UTC))
        assertEquals(PeriodStats(2, 2, 1), history.period(2, today, ZoneOffset.UTC))
        assertEquals(PeriodStats(3, 2, 1), history.period(7, today, ZoneOffset.UTC))
        assertEquals(PeriodStats(4, 3, 1), history.period(null, today, ZoneOffset.UTC))
    }

    @Test
    fun skipsLinesItCantReadAndClears() {
        file.writeText("1\tL\t猫\tねこ\nnonsense\n2\tX\t犬\t\n3\tL\t\t\n4\tC\t猫\n")
        val history = LookupHistory(file)
        assertEquals(listOf(WordStats("猫", "ねこ", 1, 1, 1, 1)), history.words())
        var changed = 0
        history.listeners += { changed++ }
        history.lookedUp("犬\t", "いぬ\n")
        assertEquals("いぬ", history.stats("犬")?.reading)
        history.clear()
        assertEquals(2, changed)
        assertEquals(emptyList<WordStats>(), history.words())
        assertEquals(emptyList<WordStats>(), LookupHistory(file).words())
    }

    @Test
    fun lookupsFromAnotherPhoneAreAddedOnce() {
        val here = LookupHistory(file)
        here.lookedUp("猫", "ねこ", at("2026-11-01"))
        here.lookedUp("犬", "いぬ", at("2026-11-03"))
        val there = LookupHistory(File(temp.root, "there.tsv"))
        there.lookedUp("猫", "ねこ", at("2026-11-01"))
        there.lookedUp("猫", "ねこ", at("2026-11-02"))
        there.cardAdded("猫", "ねこ", at("2026-11-04"))
        assertEquals(PeriodStats(2, 1, 1), LookupHistory.summary(there.text() + "nonsense\n"))
        var changed = 0
        here.listeners += { changed++ }
        assertEquals(2, here.merge(there.text()))
        assertEquals(1, changed)
        assertEquals(WordStats("猫", "ねこ", 2, at("2026-11-01"), at("2026-11-02"), 1), here.stats("猫"))
        // In the file, in order of time
        val again = LookupHistory(file)
        assertEquals(here.words(), again.words())
        assertEquals(listOf(at("2026-11-01"), at("2026-11-02"), at("2026-11-03"), at("2026-11-04")), file.readLines().map { it.substringBefore('\t').toLong() })
        assertEquals(0, again.merge(there.text()))
        assertEquals(PeriodStats(0, 0, 0), LookupHistory.summary(""))
    }
}
