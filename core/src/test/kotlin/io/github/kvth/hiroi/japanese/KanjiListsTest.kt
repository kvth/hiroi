package io.github.kvth.hiroi.japanese

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class KanjiListsTest {
    @Test
    fun sectionsAreTheJlptLevelsThenTheRest() {
        val sections = KanjiLevels.sections()
        assertEquals(listOf("N5", "N4", "N3", "N2", "N1", KanjiLevels.JOYO, KanjiLevels.JINMEIYO), sections.map { it.name })
        // Waller's lists: 79 + 166 + 367 + 367 + 1232
        assertEquals(listOf(79, 166, 367, 367, 1232), sections.take(5).map { it.kanji.size })
        val n5 = sections[0].kanji
        assertTrue("一" in n5 && "日" in n5 && "人" in n5)
        // The commonest first: 日 (rank 1) before 一 (rank 2)
        assertTrue(n5.indexOf("日") < n5.indexOf("一"))
        // Name kanji the lists don't have: 佃, 云…; no kanji twice
        assertTrue("佃" in sections.first { it.name == KanjiLevels.JINMEIYO }.kanji)
        val all = sections.flatMap { it.kanji }
        assertEquals(all.size, all.toSet().size)
    }

    @Test
    fun aKanjisSectionIsTheOneItsIn() {
        for (section in KanjiLevels.sections(listOf("龘"))) {
            for (kanji in section.kanji) assertEquals(kanji, section.name, KanjiLevels.sectionOf(kanji, inDeck = kanji == "龘"))
        }
        assertEquals(null, KanjiLevels.sectionOf("龘", inDeck = false))
        assertEquals(null, KanjiLevels.sectionOf("ひ", inDeck = true))
    }

    @Test
    fun theDecksOtherKanjiComeLast() {
        // 鬱 is N1; 龘 is no list's; ひ isn't a kanji
        val sections = KanjiLevels.sections(listOf("鬱", "龘", "ひ"))
        assertEquals(KanjiLevels.DECK, sections.last().name)
        assertEquals(listOf("龘"), sections.last().kanji)
    }

    @Test
    fun findsKanjiByAllTheirRadicals() {
        val mouth = Radicals.search(setOf("口"))
        assertTrue(mouth.kanji.size > 500)
        // 口 and 木: 杏, 呆… (困 is 囗's, the enclosure), the fewest strokes first
        val both = Radicals.search(setOf("口", "木"))
        assertTrue(both.kanji.containsAll(listOf("杏", "呆")))
        assertFalse("困" in both.kanji)
        assertTrue(both.kanji.all { it in mouth.kanji })
        // Radicals none of them have can't be chosen next; those chosen and some they have can
        assertTrue("口" in both.possible && "木" in both.possible)
        assertFalse("川" in both.possible)
        // RADKFILE's stand-ins are the radicals: 亻 (its 化), 氵 (its 汁)
        assertTrue("休" in Radicals.search(setOf("亻", "木")).kanji)
        assertTrue("海" in Radicals.search(setOf("氵")).kanji)
        // Nothing chosen: every radical
        assertEquals(Radicals.all.size, Radicals.search(emptySet()).possible.size)
    }

    @Test
    fun findsRadicalsByNameAndNickname() {
        assertTrue("口" in Radicals.named("mouth"))
        assertTrue("氵" in Radicals.named("さんずい"))
        // In katakana, or any case
        assertTrue("氵" in Radicals.named("サンズイ"))
        assertTrue("口" in Radicals.named("MOU"))
        assertFalse("口" in Radicals.named("box"))
        assertTrue("口" in Radicals.named("box", mapOf("口" to listOf("box"))))
        // The radical itself
        assertEquals(setOf("木"), Radicals.named("木") intersect setOf("木"))
    }
}
