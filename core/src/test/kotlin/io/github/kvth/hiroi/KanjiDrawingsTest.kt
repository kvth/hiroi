package io.github.kvth.hiroi

import io.github.kvth.hiroi.japanese.KanjiStrokes
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class KanjiDrawingsTest {
    private val strokes = KanjiStrokes("働\t働:1-3(亻=人:1-2,力:3)\tM1,1|M2,2|M3,3\t5,5 6,6 7,7\n久\t久:1-3(=勹:1-2,:3)\tM1,1|M2,2|M3,3\t\n".toByteArray())
    private val work = strokes.get("働")!!

    @Test
    fun drawsTheStrokesNumberedInTheTextsColour() {
        val still = KanjiDrawings.strokeOrder(work, animated = false)
        assertTrue(still, still.startsWith("<svg class=\"stroke-order\" data-character=\"働\" viewBox=\"0 0 109 109\" role=\"img\" aria-label=\"働, 3 strokes\" style=\"width: 6em; height: 6em; vertical-align: middle;\">"))
        assertTrue(still, "<g fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path class=\"stroke\" d=\"M1,1\"/>" in still)
        assertTrue(still, "<g fill=\"currentColor\" fill-opacity=\"0.55\" font-family=\"sans-serif\" font-size=\"8\"><text x=\"5.0\" y=\"5.0\">1</text>" in still)
        assertFalse(still, "animation" in still || "ghost" in still)
        // Animated: each stroke and its number when its turn comes, over the whole kanji in a faint colour
        val animated = KanjiDrawings.strokeOrder(work, animated = true)
        assertTrue(animated, "<g class=\"ghost\" stroke-opacity=\"0.2\"><path d=\"M1,1\"/>" in animated)
        assertTrue(animated, "<path class=\"stroke\" pathLength=\"1\" style=\"animation-delay: 1.00s\" d=\"M3,3\"/>" in animated)
        assertTrue(animated, "<text x=\"7.0\" y=\"7.0\" style=\"animation-delay: 1.00s\">3</text>" in animated)
    }

    @Test
    fun drawsTheTreeEachPartWithItsStrokesAndTheKanjiToLookItUpAs() {
        val tree = KanjiDrawings.tree(work, interactive = false)
        // 働 over 亻 and 力, and the lines between them
        assertTrue(tree, tree.startsWith("<svg class=\"kanji-tree\" data-character=\"働\" lang=\"ja\" viewBox=\"0 0 88 94\" style=\"width: 5.2em; max-width: 100%; height: auto; vertical-align: middle;\">"))
        assertTrue(tree, "<path class=\"tree-line\" d=\"M44,39V47M22,47H66M22,47V55M66,47V55\"/>" in tree)
        val circle = "fill=\"currentColor\" fill-opacity=\"0.08\" stroke=\"currentColor\" stroke-opacity=\"0.5\" stroke-width=\"1.5\"/>"
        val text = "fill=\"currentColor\" font-size=\"20\" text-anchor=\"middle\" dominant-baseline=\"central\">"
        assertTrue(tree, "<g class=\"tree-node\" data-strokes=\"1 2 3\" data-root=\"\"><circle cx=\"44\" cy=\"22\" r=\"17\" $circle<text x=\"44\" y=\"22\" ${text}働</text></g>" in tree)
        assertTrue(tree, "<g class=\"tree-node\" data-strokes=\"1 2\" data-kanji=\"人\"><circle cx=\"22\" cy=\"72\" r=\"17\" $circle<text x=\"22\" y=\"72\" ${text}亻</text></g>" in tree)
        assertFalse(tree, "role" in tree)
        assertTrue(KanjiDrawings.tree(work, interactive = true).contains("<g class=\"tree-node\" role=\"button\" data-strokes=\"1 2\""))
        // A part fonts may not have: its strokes, zoomed in on (a third of the box at least, with a margin); one that isn't a character has no kanji either
        val drawn = KanjiDrawings.tree(strokes.get("久")!!, interactive = false)
        assertTrue(drawn, "data-strokes=\"1 2\" data-kanji=\"勹\"><circle cx=\"22\" cy=\"72\" r=\"17\" $circle<svg class=\"tree-strokes\" viewBox=\"-22.7 -22.7 48.3 48.3\" x=\"11\" y=\"61\" width=\"22.1\" height=\"22.1\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"3.1\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M1,1\"/><path d=\"M2,2\"/></svg></g>" in drawn)
        assertTrue(drawn, "<g class=\"tree-node\" data-strokes=\"3\"><circle" in drawn)
    }

    @Test
    fun measuresPathsWithTheirCurvesControlPoints() {
        // Relative curves from where the last one ended, a repeated command without its letter
        assertEquals(listOf(10.0, 15.0, 15.0, 22.0), KanjiDrawings.bounds("M10,20c1,1,2,2,5-5")!!.toList())
        assertEquals(listOf(10.0, 15.0, 17.0, 22.0), KanjiDrawings.bounds("M10,20c1,1,2,2,5-5 1,0,2,0,2,0")!!.toList())
        // Absolute ones, compact numbers (.5.5 is .5 and .5), lines across and down
        assertEquals(listOf(0.5, 0.5, 30.0, 40.0), KanjiDrawings.bounds("M1,1C.5.5,2,2,3,3H30V40")!!.toList())
        assertEquals(null, KanjiDrawings.bounds(""))
        // The square around the strokes: centred, with a margin
        assertEquals(Triple(14.0, 14.0, 81.0), KanjiDrawings.square(listOf("M20,20L89,89")))
    }
}
