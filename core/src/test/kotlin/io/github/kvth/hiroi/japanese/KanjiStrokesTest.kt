package io.github.kvth.hiroi.japanese

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class KanjiStrokesTest {
    private val sample = KanjiStrokes(
        """
        # comment
        人	人:1-2	M54.5,15.5c0,8-3,20-40,40|M48,45c10,10,20,20,30,30	47,15 57,48
        林	林:1-8(木:1-4,木:5-8)	M1,1|M2,2|M3,3|M4,4|M5,5|M6,6|M7,7|M8,8
        """.trimIndent().toByteArray(),
    )

    private fun part(text: String, strokes: IntRange, vararg parts: KanjiStrokes.Part, kanji: String? = text) =
        KanjiStrokes.Part(text, kanji, strokes.toList(), parts.toList())

    @Test
    fun readsAKanjisStrokesWhereTheirNumbersGoAndItsTree() {
        val person = sample.get("人")!!
        assertEquals(listOf("M54.5,15.5c0,8-3,20-40,40", "M48,45c10,10,20,20,30,30"), person.strokes)
        assertEquals(listOf(47f to 15f, 57f to 48f), person.numbers)
        assertEquals(part("人", 1..2), person.tree)
        // Without the numbers' places, none
        assertEquals(List(8) { null }, sample.get("林")!!.numbers)
        assertEquals(part("林", 1..8, part("木", 1..4), part("木", 5..8)), sample.get("林")!!.tree)
        assertTrue(sample.has("林"))
        assertFalse(sample.has("木"))
        assertNull(sample.get("木"))
    }

    @Test
    fun readsTreesWithFormsAndPartsInPieces() {
        assertEquals(
            part(
                "働", 1..13,
                part("亻", 1..2, kanji = "人"),
                part(
                    "動", 3..13,
                    // 千 is in pieces: strokes 3, 4 and 9
                    KanjiStrokes.Part("重", "重", listOf(3, 4, 5, 6, 7, 8, 9, 10, 11), listOf(
                        KanjiStrokes.Part("千", "千", listOf(3, 4, 9), listOf(part("丿", 3..3), KanjiStrokes.Part("十", "十", listOf(4, 9), emptyList()))),
                        KanjiStrokes.Part("里", "里", listOf(5, 6, 7, 8, 10, 11), emptyList()),
                    )),
                    part("力", 12..13),
                ),
            ),
            KanjiStrokes.parseTree("働:1-13(亻=人:1-2,動:3-13(重:3-11(千:3-4.9(丿:3,十:4.9),里:5-8.10-11),力:12-13))"),
        )
        // A part fonts may not have, and one that isn't a character
        assertEquals(
            part("原", 1..10, part("", 1..2, kanji = "勹"), part("", 3..10, kanji = null)),
            KanjiStrokes.parseTree("原:1-10(=勹:1-2,:3-10)"),
        )
    }

    @Test
    fun laysTreesOutWithTheLeavesInTheBottomRowAndEachPartOverThoseUnderIt() {
        val tree = KanjiStrokes.parseTree("働:1-13(亻=人:1-2,動:3-13(重:3-11(丿:3,里:4-11),力:12-13))")
        val placed = KanjiStrokes.layout(tree)
        assertEquals(listOf("働", "亻", "動", "重", "丿", "里", "力"), placed.map { it.part.text })
        val at = placed.associate { it.part.text to (it.column to it.row) }
        // 亻 丿 里 力 in the bottom row, though 亻 and 力 are less deep
        assertEquals(0.0 to 3, at["亻"])
        assertEquals(1.0 to 3, at["丿"])
        assertEquals(2.0 to 3, at["里"])
        assertEquals(3.0 to 3, at["力"])
        // Each part over the leaves under it
        assertEquals(1.5 to 2, at["重"])
        assertEquals(2.0 to 1, at["動"])
        assertEquals(1.5 to 0, at["働"])
        assertEquals(listOf(null, "働", "働", "動", "重", "重", "動"), placed.map { it.parent?.part?.text })
        // Two equal parts each in their place
        assertEquals(listOf(0.5, 0.0, 1.0), KanjiStrokes.layout(KanjiStrokes.parseTree("林:1-8(木:1-4,木:5-8)")).map { it.column })
    }

    @Test
    fun theAppsData() {
        val strokes = KanjiStrokes(File("src/main/resources/io/github/kvth/hiroi/japanese/kanji-strokes.txt").readBytes())
        val work = strokes.get("働")!!
        assertEquals(13, work.strokes.size)
        assertEquals(13, work.numbers.filterNotNull().size)
        assertEquals(listOf("亻", "動"), work.tree.parts.map { it.text })
        assertEquals("人", work.tree.parts.first().kanji)
        assertEquals(listOf("重", "力"), work.tree.parts[1].parts.map { it.text })
        // Each stroke in the root, once
        assertEquals((1..13).toList(), work.tree.strokes)
        assertTrue(strokes.has("鬱"))
        // 乘's 禾 is only its 丿: one part, the 丿
        assertEquals(listOf("丿", "木", "北"), strokes.get("乘")!!.tree.parts.map { it.text })
        // Kana aren't kanji
        assertFalse(strokes.has("あ"))
    }
}
