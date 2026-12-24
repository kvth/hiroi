package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.KanjiEntry
import org.junit.Assert.assertEquals
import org.junit.Test

class KanjiCardsTest {
    private val kanjidic = KanjiEntry(
        "損", "ソン", "そこ.なう そこな.う -そこ.なう そこ.ねる -そこ.ねる", "", listOf("damage", "loss"), "KANJIDIC",
        stats = """{"strokes": "13", "grade": "5", "freq": "807"}""",
    )
    private val jpdb = KanjiEntry(
        "損", "", "そん(68%) そこ(29%) ぞん(1%) ぞこ そこな", "",
        listOf("損", "損ねる", "損傷", "機嫌を損ねる", "", "漢字分解:", "扌 員"), "JPDB Kanji", stats = """{"漢字検定": "6", "strokes": "13"}""",
    )

    @Test
    fun sortsOutWhatADictionarySays() {
        val info = KanjiCards.info(jpdb)
        // JPDB's "meanings" are words with the kanji and, labelled, its parts
        assertEquals(emptyList<String>(), info.meanings)
        assertEquals(listOf("損", "損ねる", "損傷", "機嫌を損ねる"), info.words)
        assertEquals(listOf(KanjiCards.PARTS_NOTE to "扌 員"), info.notes)
        // Its kun field has the readings in words, a share of them with most
        assertEquals(
            listOf(
                KanjiCards.Reading("そん", KanjiCards.USAGE, 68.0), KanjiCards.Reading("そこ", KanjiCards.USAGE, 29.0),
                KanjiCards.Reading("ぞん", KanjiCards.USAGE, 1.0), KanjiCards.Reading("ぞこ", KanjiCards.USAGE), KanjiCards.Reading("そこな", KanjiCards.USAGE),
            ),
            info.readings,
        )
        // KANJIDIC's are on and kun readings, its meanings meanings
        val kanjidic = KanjiCards.info(kanjidic)
        assertEquals(listOf("damage", "loss"), kanjidic.meanings)
        assertEquals(listOf("ソン" to "on", "そこ.なう" to "kun"), kanjidic.readings.take(2).map { it.text to it.kind })
        // The same reading in either: hiragana, no dash, no okurigana
        assertEquals(listOf("そん", "そこ", "そこな", "そこ"), kanjidic.readings.take(4).map { it.key })
    }

    @Test
    fun combinesTheDictionaries() {
        val combined = KanjiCards.combine(listOf(KanjiCards.info(kanjidic), KanjiCards.info(jpdb)), "損", knownParts = true)
        assertEquals(listOf("KANJIDIC" to listOf("damage", "loss")), combined.meanings)
        // Each reading once with its share of words; a prefix's or suffix's dash only if there's no plain one
        assertEquals(listOf(KanjiCards.Readings(listOf("ソン"), "68%")), combined.on)
        assertEquals(listOf(KanjiCards.Readings(listOf("そこ.なう", "そこ.ねる"), "29%"), KanjiCards.Readings(listOf("そこな.う"), null)), combined.kun)
        // Readings only words have: those whose share is known
        assertEquals(listOf(KanjiCards.Readings(listOf("ぞん"), "1%")), combined.inWords)
        // The strokes once, the kanji itself no word
        assertEquals(listOf("13 strokes", "grade 5", "frequency 807", "Kanken 6"), combined.numbers)
        assertEquals(listOf("損ねる", "損傷", "機嫌を損ねる"), combined.words)
        // The parts are Hiroi's own
        assertEquals(emptyList<Pair<String, String>>(), combined.notes)
        assertEquals(listOf(KanjiCards.PARTS_NOTE to "扌 員"), KanjiCards.combine(listOf(KanjiCards.info(jpdb)), "損", knownParts = false).notes)
    }

    @Test
    fun showsAllReadingsInWordsWithoutOnAndKun() {
        val combined = KanjiCards.combine(listOf(KanjiCards.info(jpdb)), "損", knownParts = false)
        assertEquals(emptyList<KanjiCards.Readings>(), combined.on + combined.kun)
        assertEquals(listOf("そん", "そこ", "ぞん", "ぞこ", "そこな"), combined.inWords.map { it.texts.single() })
    }
}
