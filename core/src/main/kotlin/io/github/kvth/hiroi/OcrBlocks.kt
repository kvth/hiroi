package io.github.kvth.hiroi

import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.ocr.OcrLine
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/**
 * OCR's lines put together into the blocks they're lines of, as an app's text is: a speech
 * bubble's columns into one box, read from right to left, and a paragraph's rows into one, read
 * from the top, so a sentence runs on from one line to the next (a word across them is found,
 * and a card's sentence is the whole bubble). OCR reads each column or row on its own, and its
 * detector may cut one in pieces at a wide gap (after 、 or ー), which go back together first.
 *
 * Lines are put together only where they look like one block's: the same size of text (not
 * furigana beside its column, at half the size), the same direction, close together (a bubble's
 * columns are less than a character apart, paragraphs and bubbles further, and a row isn't the
 * next one's past an empty line, as in a note) and lined up (a
 * bubble's columns start at the same height or are centred, a wrapped paragraph's rows start
 * at the same place or are centred), turned alike (a sign photographed at a slant) and in alike
 * colours (a sign's lines in blue and in red are two).
 */
object OcrBlocks {
    /**
     * The text of a picture read with OCR alone, with no app's text to go by (the desktop's
     * screens, a picture opened): its Japanese lines, not furigana over or beside others
     * ([OcrCheck.isFurigana]) nor a Latin line with a symbol read as kana
     * ([OcrCheck.isMisreadSymbol]), put together into blocks.
     */
    fun ofPicture(lines: List<OcrLine>): List<ScreenBlock> {
        val blocks = lines.map { it.screenBlock() }
        return group(blocks.filter { it.hasJapanese() && !OcrCheck.isMisreadSymbol(it) && !OcrCheck.isFurigana(it, blocks) })
    }

    fun group(lines: List<ScreenBlock>): List<ScreenBlock> {
        if (lines.size < 2) return lines
        val pieces = lines.map { Line(listOf(it)) }
        val whole = connect(pieces, ::continues).map { group -> Line(group.sortedBy { if (it.vertical == true) it.box.top else it.box.left }.flatMap { it.pieces }) }
        return connect(whole, ::readsOn).map { group ->
            val vertical = group.firstNotNullOfOrNull { it.vertical } ?: false
            join(group.sortedBy { if (vertical) -it.box.centerX else it.box.centerY }.flatMap { it.pieces })
        }
    }

    /**
     * A line of text and its [pieces] as OCR read them, in reading order: [vertical] if a column,
     * null if it can't tell (a single character); [size] a character's, [thickness] the line's
     * across (its box's, as OCR grew it around the text).
     */
    private class Line(val pieces: List<ScreenBlock>) {
        val box = pieces.map { it.bounds.toBoxF() }.reduce { a, b -> BoxF(min(a.left, b.left), min(a.top, b.top), max(a.right, b.right), max(a.bottom, b.bottom)) }
        private val characters = pieces.flatMap { it.characters.orEmpty().filterNotNull() }
        val vertical: Boolean? = when {
            characters.size >= 2 -> abs(characters.last().centerY - characters.first().centerY) > abs(characters.last().centerX - characters.first().centerX)
            pieces.sumOf { it.text.count { c -> !c.isWhitespace() } } >= 2 -> box.height > box.width
            else -> null
        }
        val thickness = if (vertical == true) box.width else if (vertical == false) box.height else min(box.width, box.height)
        val size = characters.map { min(it.width, it.height) }.sorted().getOrNull(characters.size / 2)?.takeIf { characters.size >= 3 } ?: (thickness * 0.8f)

        /**
         * A Japanese character's size, as wide as it's tall: the middle one's, even of one or two
         * (OCR grows a row's box around its text, so 轟く's thickness is half as much again), null
         * if it has none.
         */
        val japaneseSize: Float? = pieces.flatMap { piece ->
            piece.text.indices.filter { Japanese.isJapanese(piece.text[it]) }.mapNotNull { piece.characters?.getOrNull(piece.textOffset + it) }
        }.map { min(it.width, it.height) }.sorted().let { it.getOrNull(it.size / 2) }

        /** How far its rows or columns are turned ([TextLook.angle]), if it has enough characters to say */
        val slant = pieces.firstNotNullOfOrNull { it.look }?.angle?.takeIf { characters.size >= 3 }

        /** How its text looks ([TextLook]), if OCR said */
        val look = pieces.firstNotNullOfOrNull { it.look }
    }

    /** [lines] in groups: those that [linked] links, directly or through others, in a group, in the order they came */
    private fun connect(lines: List<Line>, linked: (Line, Line) -> Boolean): List<List<Line>> {
        val parent = IntArray(lines.size) { it }
        fun root(i: Int): Int {
            var r = i
            while (parent[r] != r) r = parent[r]
            return r
        }
        for (i in lines.indices) for (j in lines.indices) {
            if (i != j && root(i) != root(j) && linked(lines[i], lines[j])) parent[root(j)] = root(i)
        }
        return lines.indices.groupBy(::root).values.map { group -> group.map(lines::get) }
    }

    /**
     * The direction [a] and [b] are both in, if they can be one block's; null if they can't. Their
     * text is the same size if their characters are or their lines are as thick: a short line's
     * characters say little (した。's 。 is narrow), and a line's box can be wider than its text
     * (……やっぱり、's).
     */
    private fun direction(a: Line, b: Line): Boolean? {
        if (a.vertical != null && b.vertical != null && a.vertical != b.vertical) return null
        if (a.slant != null && b.slant != null && abs(a.slant - b.slant) > SAME_SLANT) return null
        if (a.look != null && b.look != null && !alike(a.look, b.look)) return null
        fun ratio(x: Float, y: Float) = max(x, y) / max(1f, min(x, y))
        if (min(ratio(a.size, b.size), ratio(a.thickness, b.thickness)) > SAME_SIZE) return null
        return a.vertical ?: b.vertical
    }

    /** Whether [b] is the rest of [a]'s line, which OCR's detector cut there: just after it, along the same line */
    private fun continues(a: Line, b: Line): Boolean {
        val vertical = direction(a, b) ?: return false
        val size = max(a.size, b.size)
        return if (vertical) {
            overlap(a.box.left, a.box.right, b.box.left, b.box.right) >= min(a.box.width, b.box.width) * ALONG &&
                b.box.top >= a.box.top + size / 2 && b.box.top - a.box.bottom <= size * PIECE_GAP
        } else {
            overlap(a.box.top, a.box.bottom, b.box.top, b.box.bottom) >= min(a.box.height, b.box.height) * ALONG &&
                b.box.left >= a.box.left + size / 2 && b.box.left - a.box.right <= size * PIECE_GAP
        }
    }

    /**
     * Whether [b] is the line after [a] in a block: the next column, left of it, or the next row,
     * under it, at most [LINE_GAP] characters away, beside it for at least half the shorter one,
     * and starting where it starts or centred on it. A row's middle is at most [ROW_PITCH]
     * characters below the one before's, its Japanese characters' if it has any: OCR's boxes are
     * grown around their rows, so a row past an empty line can be less than [LINE_GAP] from the
     * one before (a note's lines in GitJournal). A bubble's columns can be further apart.
     */
    private fun readsOn(a: Line, b: Line): Boolean {
        val vertical = direction(a, b) ?: return false
        val size = max(a.size, b.size)
        return if (vertical) {
            b.box.centerX <= a.box.centerX - size / 2 && a.box.left - b.box.right <= size * LINE_GAP &&
                overlap(a.box.top, a.box.bottom, b.box.top, b.box.bottom) >= min(a.box.height, b.box.height) / 2 &&
                (abs(a.box.top - b.box.top) <= size * ALIGNED || abs(a.box.centerY - b.box.centerY) <= size * CENTRED)
        } else {
            val pitch = listOfNotNull(a.japaneseSize, b.japaneseSize).maxOrNull() ?: (max(a.thickness, b.thickness) * 0.8f)
            b.box.centerY >= a.box.centerY + size / 2 && b.box.top - a.box.bottom <= size * LINE_GAP &&
                b.box.centerY - a.box.centerY <= pitch * ROW_PITCH &&
                overlap(a.box.left, a.box.right, b.box.left, b.box.right) >= min(a.box.width, b.box.width) / 2 &&
                ((abs(a.box.left - b.box.left) <= size * ALIGNED && a.box.right >= b.box.right - size * ALIGNED) ||
                    abs(a.box.centerX - b.box.centerX) <= size * CENTRED)
        }
    }

    /** Whether two lines' text looks like one block's: in alike colours, outlined or not alike */
    private fun alike(a: TextLook, b: TextLook): Boolean {
        val distance = sqrt((0..2).sumOf { val d = ((a.ink shr 8 * it) and 0xff) - ((b.ink shr 8 * it) and 0xff); d * d }.toDouble())
        return distance <= SAME_INK && (a.outline == null) == (b.outline == null)
    }

    private fun overlap(a0: Float, a1: Float, b0: Float, b1: Float) = max(0f, min(a1, b1) - max(a0, b0))

    /** [lines] as one block, in that order: a space only between two words in Latin script, never inside Japanese */
    private fun join(lines: List<ScreenBlock>): ScreenBlock {
        if (lines.size == 1) return lines[0]
        val text = StringBuilder()
        val characters = mutableListOf<BoxF?>()
        val glyphs = mutableListOf<BoxF?>()
        val alternatives = mutableListOf<List<String>>()
        var bounds = lines[0].bounds
        for (line in lines) {
            val first = line.text.firstOrNull() ?: continue
            if (text.isNotEmpty() && text.last().isLetterOrDigit() && first.isLetterOrDigit() && !Japanese.isJapanese(text.last()) && !Japanese.isJapanese(first)) {
                text.append(' ')
                characters += null
                glyphs += null
                alternatives += emptyList<String>()
            }
            text.append(line.text)
            characters += line.text.indices.map { line.characters?.getOrNull(line.textOffset + it) }
            glyphs += line.text.indices.map { line.look?.glyphs?.getOrNull(line.textOffset + it) }
            alternatives += line.text.indices.map { line.look?.alternatives?.getOrNull(line.textOffset + it).orEmpty() }
            bounds = bounds.union(line.bounds)
        }
        // The colours of the line with the most text: a block's lines are alike
        val look = lines.filter { it.look != null }.maxByOrNull { it.text.length }?.look?.copy(glyphs = glyphs, alternatives = alternatives)
        return ScreenBlock(text.toString(), bounds, characters, ocr = lines.all { it.ocr }, look = look)
    }

    /** How far one line's colour may be from another's of the same block (red, green and blue as a distance) */
    private const val SAME_INK = 75

    /** How many degrees one line may be turned from another of the same block */
    private const val SAME_SLANT = 5f

    /** How many times thicker one line may be than another of the same block */
    private const val SAME_SIZE = 1.4f
    /** How much of the thinner one two pieces of a line overlap across it */
    private const val ALONG = 0.6f
    /** How far apart, in characters, two pieces of one line can be */
    private const val PIECE_GAP = 0.5f
    /** How far apart, in characters, two lines of one block can be */
    private const val LINE_GAP = 1.2f
    /** How far, in characters, the middle of a block's row may be from the one before's: 1.7 on a page set wide apart, 2.4 past an empty line in a note */
    private const val ROW_PITCH = 2.2f
    /** How far, in characters, two lines of one block may start from each other */
    private const val ALIGNED = 1.5f
    /** How far, in characters, the middles of two centred lines of one block may be from each other */
    private const val CENTRED = 0.75f
}

/** A line OCR read as a box of text read from the screenshot */
fun OcrLine.screenBlock() = ScreenBlock(text, bounds, characters, ocr = true, look = look)
