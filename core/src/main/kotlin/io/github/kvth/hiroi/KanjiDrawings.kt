package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.Html
import io.github.kvth.hiroi.japanese.KanjiStrokes
import java.util.Locale

/**
 * A kanji's strokes ([KanjiStrokes]) drawn as SVG, as the results' "Strokes" and the
 * {kanji-strokes} and {kanji-tree} markers show them: in the order they're written, numbered,
 * and the tree of its parts. They're in the text's colour (currentColor), the numbers, lines and
 * circles fainter, so they suit a card's light or dark theme as they are; the results page's CSS
 * colours them by their classes instead. Each says which kanji it is (data-character), for a note
 * type's script to put it with that kanji.
 */
object KanjiDrawings {
    /** How long a stroke takes to draw, and the next one waits, in seconds */
    const val STROKE_SECONDS = 0.5

    /** The tree's columns and rows, and its circles' radius, in its own units; and how wide a column is shown, in em */
    const val TREE_COLUMN = 44
    const val TREE_ROW = 50
    const val TREE_RADIUS = 17
    const val TREE_EM = 2.6

    /** How wide a stroke order is on a card, in em */
    const val CARD_EM = 6

    /**
     * [kanji]'s strokes with their numbers in KanjiVG's 109 × 109 box. [animated] (the
     * results'): each drawn after the one before (the "play" class), over the whole kanji in a
     * faint colour, the page's CSS giving its size; else all of them, [CARD_EM] wide.
     */
    fun strokeOrder(kanji: KanjiStrokes.Kanji, animated: Boolean): String = buildString {
        append("<svg class=\"stroke-order").append(if (animated) " play" else "").append("\" data-character=\"").append(Html.escape(kanji.character))
        append("\" viewBox=\"0 0 109 109\" role=\"img\" aria-label=\"")
        append(Html.escape(kanji.character)).append(", ").append(kanji.strokes.size).append(" strokes\"")
        if (!animated) append(" style=\"width: ${CARD_EM}em; height: ${CARD_EM}em; vertical-align: middle;\"")
        append("><g fill=\"none\" stroke=\"currentColor\" stroke-width=\"3\" stroke-linecap=\"round\" stroke-linejoin=\"round\">")
        if (animated) {
            append("<g class=\"ghost\" stroke-opacity=\"0.2\">")
            for (d in kanji.strokes) append("<path d=\"").append(Html.escape(d)).append("\"/>")
            append("</g>")
        }
        for ((i, d) in kanji.strokes.withIndex()) {
            append("<path class=\"stroke\"")
            if (animated) append(" pathLength=\"1\" style=\"animation-delay: ").append(strokeDelay(i)).append("s\"")
            append(" d=\"").append(Html.escape(d)).append("\"/>")
        }
        append("</g><g fill=\"currentColor\" fill-opacity=\"0.55\" font-family=\"sans-serif\" font-size=\"8\">")
        for ((i, position) in kanji.numbers.withIndex()) {
            val (x, y) = position ?: continue
            append("<text x=\"").append(x).append("\" y=\"").append(y).append('"')
            if (animated) append(" style=\"animation-delay: ").append(strokeDelay(i)).append("s\"")
            append('>').append(i + 1).append("</text>")
        }
        append("</g></svg>")
    }

    /** When the [index]th stroke starts being drawn, in seconds */
    private fun strokeDelay(index: Int) = "%.2f".format(Locale.ROOT, index * STROKE_SECONDS)

    /**
     * [kanji]'s tree as [KanjiStrokes.layout] places its parts, each a circle with its text, or
     * its strokes where they are in the kanji for one without text (fonts may not have it); each
     * with its strokes (data-strokes) and the kanji to look it up as (data-kanji), the root
     * marked (data-root). [interactive]: its parts are buttons (the results', which tap them).
     */
    fun tree(kanji: KanjiStrokes.Kanji, interactive: Boolean): String = buildString {
        val placed = KanjiStrokes.layout(kanji.tree)
        val columns = placed.count { it.part.parts.isEmpty() }
        val rows = placed.maxOf { it.row } + 1
        fun x(p: KanjiStrokes.Placed) = p.column * TREE_COLUMN + TREE_COLUMN / 2
        fun y(p: KanjiStrokes.Placed) = p.row * TREE_ROW + TREE_COLUMN / 2.0
        append("<svg class=\"kanji-tree\" data-character=\"").append(Html.escape(kanji.character)).append("\" lang=\"ja\" viewBox=\"0 0 ").append(columns * TREE_COLUMN).append(' ').append((rows - 1) * TREE_ROW + TREE_COLUMN)
        append("\" style=\"width: ").append(number(columns * TREE_EM)).append("em; max-width: 100%; height: auto; vertical-align: middle;\">")
        // Down from each part, across over its parts, and down to each
        append("<g fill=\"none\" stroke=\"currentColor\" stroke-opacity=\"0.5\" stroke-width=\"1.5\">")
        for (p in placed) {
            val own = placed.filter { it.parent === p }
            if (own.isEmpty()) continue
            val bar = y(p) + TREE_ROW / 2.0
            append("<path class=\"tree-line\" d=\"M").append(number(x(p))).append(',').append(number(y(p) + TREE_RADIUS)).append("V").append(number(bar))
            append("M").append(number(x(own.first()))).append(',').append(number(bar)).append("H").append(number(x(own.last())))
            for (o in own) append("M").append(number(x(o))).append(',').append(number(bar)).append("V").append(number(y(o) - TREE_RADIUS))
            append("\"/>")
        }
        append("</g>")
        for (p in placed) {
            append("<g class=\"tree-node\"")
            if (interactive) append(" role=\"button\"")
            append(" data-strokes=\"").append(p.part.strokes.joinToString(" ")).append('"')
            if (p.parent == null) append(" data-root=\"\"") else p.part.kanji?.let { append(" data-kanji=\"").append(Html.escape(it)).append('"') }
            append("><circle cx=\"").append(number(x(p))).append("\" cy=\"").append(number(y(p))).append("\" r=\"").append(TREE_RADIUS)
            append("\" fill=\"currentColor\" fill-opacity=\"0.08\" stroke=\"currentColor\" stroke-opacity=\"0.5\" stroke-width=\"1.5\"/>")
            if (p.part.text.isNotEmpty()) {
                append("<text x=\"").append(number(x(p))).append("\" y=\"").append(number(y(p)))
                append("\" fill=\"currentColor\" font-size=\"20\" text-anchor=\"middle\" dominant-baseline=\"central\">").append(Html.escape(p.part.text)).append("</text>")
            } else {
                // Its strokes, zoomed in to fill a square a little smaller than the circle, as thick as a character's
                val paths = p.part.strokes.mapNotNull { kanji.strokes.getOrNull(it - 1) }
                val side = TREE_RADIUS * 1.3
                val (left, top, box) = square(paths)
                append("<svg class=\"tree-strokes\" viewBox=\"").append(number(left)).append(' ').append(number(top)).append(' ').append(number(box)).append(' ').append(number(box))
                append("\" x=\"").append(number(x(p) - side / 2)).append("\" y=\"").append(number(y(p) - side / 2))
                append("\" width=\"").append(number(side)).append("\" height=\"").append(number(side))
                append("\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"").append(number(box * 7 / 109)).append("\" stroke-linecap=\"round\" stroke-linejoin=\"round\">")
                for (d in paths) append("<path d=\"").append(Html.escape(d)).append("\"/>")
                append("</svg>")
            }
            append("</g>")
        }
        append("</svg>")
    }

    /**
     * The square (left, top, side) around [paths] in KanjiVG's box, with a margin, at least a
     * third of the box (a dot isn't blown up into a blob); the whole box if there's nothing to measure.
     */
    internal fun square(paths: List<String>): Triple<Double, Double, Double> {
        val bounds = paths.mapNotNull(::bounds)
        if (bounds.isEmpty()) return Triple(0.0, 0.0, 109.0)
        val minX = bounds.minOf { it[0] }
        val minY = bounds.minOf { it[1] }
        val maxX = bounds.maxOf { it[2] }
        val maxY = bounds.maxOf { it[3] }
        val side = maxOf(maxX - minX, maxY - minY, 109.0 / 3) + 12
        return Triple((minX + maxX - side) / 2, (minY + maxY - side) / 2, side)
    }

    /**
     * An SVG path's bounds (left, top, right, bottom), its curves' control points counted (so a
     * little wider than the curves at most); null for one without points. KanjiVG's paths use
     * M, L, H, V, C, S, Q, T and Z, in absolute and relative forms.
     */
    internal fun bounds(d: String): DoubleArray? {
        val tokens = Regex("[A-Za-z]|-?(?:\\d+\\.?\\d*|\\.\\d+)(?:e-?\\d+)?").findAll(d).map { it.value }.toList()
        var minX = Double.MAX_VALUE; var minY = Double.MAX_VALUE; var maxX = -Double.MAX_VALUE; var maxY = -Double.MAX_VALUE
        fun see(x: Double, y: Double) { minX = minOf(minX, x); minY = minOf(minY, y); maxX = maxOf(maxX, x); maxY = maxOf(maxY, y) }
        var x = 0.0; var y = 0.0; var startX = 0.0; var startY = 0.0
        var command = 'M'
        var i = 0
        fun next() = tokens[i++].toDouble()
        while (i < tokens.size) {
            if (tokens[i][0].isLetter()) command = tokens[i++][0]
            val relative = command.isLowerCase()
            val baseX = if (relative) x else 0.0
            val baseY = if (relative) y else 0.0
            // How many numbers the command takes; each pair is a point, the last the one it ends at
            val count = when (command.uppercaseChar()) { 'M', 'L', 'T' -> 2; 'H', 'V' -> 1; 'C' -> 6; 'S', 'Q' -> 4; 'Z' -> 0; else -> return null }
            if (count == 0) { x = startX; y = startY; continue }
            if (i + count > tokens.size || tokens.subList(i, i + count).any { it[0].isLetter() }) return null
            when (command.uppercaseChar()) {
                'H' -> x = baseX + next()
                'V' -> y = baseY + next()
                else -> repeat(count / 2) { val px = baseX + next(); val py = baseY + next(); see(px, py); x = px; y = py }
            }
            see(x, y)
            if (command.uppercaseChar() == 'M') { startX = x; startY = y; command = if (relative) 'l' else 'L' }
        }
        return if (minX == Double.MAX_VALUE) null else doubleArrayOf(minX, minY, maxX, maxY)
    }

    /** [value] to a tenth, without ".0" */
    private fun number(value: Double) = "%.1f".format(Locale.ROOT, value).removeSuffix(".0")
}
