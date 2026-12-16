package io.github.kvth.hiroi

import kotlin.math.ceil
import kotlin.math.floor

/**
 * An app's box of several paragraphs as a box per paragraph: an article, a chapter of a web novel,
 * a notice with a list in it, which an app gives as one view's text. A paragraph starts where the
 * text has a line break ([starts]): after an empty line; at a line indented with a full-width
 * space, as a novel's paragraphs are; in a text of three lines or more, at a line of dialogue
 * (「…」 on a line of its own, as a novel sets it) or the line after one, after a sentence's
 * end; and at each item of a list of two or more (・, ①, 1., (1)…). A subtitle's or a label's
 * lines stay one box, as do a box OCR read (its block's lines are a speech bubble's) and the
 * field being typed in.
 *
 * Only a box that knows where its characters are is split: each paragraph is a box around its
 * own characters. A paragraph none of whose characters are on screen (scrolled off, under the
 * status bar) is left out, as is one without Japanese.
 */
object Paragraphs {
    /** [block] as a box per paragraph; as it is if it's one, or if it can't be split */
    fun split(block: ScreenBlock): List<ScreenBlock> {
        if (block.ocr || block.cursor != null) return listOf(block)
        val characters = block.characters ?: return listOf(block)
        val text = block.text
        val starts = starts(text).takeIf { it.isNotEmpty() } ?: return listOf(block)
        val ends = starts + text.length
        val pieces = (listOf(0) + starts).zip(ends).mapNotNull { (from, to) ->
            // Without the line breaks and indentation around it
            var start = from
            var end = to
            while (start < end && text[start].isWhitespace()) start++
            while (end > start && text[end - 1].isWhitespace()) end--
            if (start == end) return@mapNotNull null
            val source = block.textOffset + start until block.textOffset + end
            // Not a line break's: Chrome gives it the whole element's box
            val shown = source.filterNot { text[it - block.textOffset].isWhitespace() }.mapNotNull { characters.getOrNull(it) }
            val bounds = around(shown)?.let { inside(it, block.bounds) } ?: return@mapNotNull null
            block.copy(
                text = text.substring(start, end),
                bounds = bounds,
                characters = source.map { characters.getOrNull(it) },
                textOffset = 0,
                selection = block.selection?.takeIf { it.first in source }?.let { (it.first - source.first)..(minOf(it.last, source.last) - source.first) },
                rubies = block.rubies.filter { it.start >= source.first && it.end <= source.last + 1 }
                    .map { it.copy(start = it.start - source.first, end = it.end - source.first) },
                links = block.links.filter { it.start <= source.last && it.end > source.first }
                    .map { it.copy(start = maxOf(it.start, source.first) - source.first, end = minOf(it.end, source.last + 1) - source.first) },
            )
        }
        return pieces.filter { it.hasJapanese() }.ifEmpty { listOf(block) }
    }

    /** Where in [text] paragraphs start after the first: at the first character of their line */
    internal fun starts(text: String): List<Int> {
        val lines = lines(text)
        if (lines.size < 2) return emptyList()
        val shown = lines.filter { (from, to) -> text.substring(from, to).isNotBlank() }
        val long = shown.size >= 3
        val items = shown.count { (from, to) -> isItem(text.substring(from, to)) } >= 2
        val starts = mutableListOf<Int>()
        for (i in 1 until lines.size) {
            val line = text.substring(lines[i].first, lines[i].second)
            if (line.isBlank()) continue
            val before = text.substring(lines[i - 1].first, lines[i - 1].second)
            val start = when {
                before.isBlank() -> true
                line.startsWith('　') -> true
                long && endsSentence(before) && (isDialogue(line) || isDialogue(before)) -> true
                items && isItem(line) -> true
                else -> false
            }
            if (start) starts += lines[i].first
        }
        return starts
    }

    /** Each line of [text]: where it starts and ends, without its line break */
    private fun lines(text: String): List<Pair<Int, Int>> {
        val lines = mutableListOf<Pair<Int, Int>>()
        var from = 0
        for (i in text.indices) {
            if (text[i] in LINE_BREAKS) {
                lines += from to (if (text[i] == '\n' && i > from && text[i - 1] == '\r') i - 1 else i)
                from = i + 1
            }
        }
        lines += from to text.length
        return lines
    }

    /** A line of dialogue: in 「」 or 『』 */
    private fun isDialogue(line: String) = line.trim().let { it.startsWith('「') || it.startsWith('『') }

    /** Whether [line] ends where a sentence does: 。, ！, ？, …, or a quote closed */
    private fun endsSentence(line: String) = line.trimEnd().lastOrNull()?.let { it in SENTENCE_ENDS } == true

    /** A list's item: a bullet (・, ※), a circled number, or a number and a full stop or bracket (1., 2）, (3)) */
    internal fun isItem(line: String): Boolean {
        val text = line.trimStart()
        val first = text.firstOrNull() ?: return false
        if (first in BULLETS || first in '①'..'⑳' || first in '⑴'..'⒇' || first in '❶'..'❿') return text.length > 1
        if (first in "-*+") return text.length > 2 && text[1] == ' '
        val number = NUMBERED.find(text) ?: return false
        // 1.5倍 is a number, not an item
        return number.range.last + 1 < text.length && !text[number.range.last + 1].isDigit()
    }

    /** The box around [characters]; null if there are none */
    private fun around(characters: List<BoxF>): Box? {
        if (characters.isEmpty()) return null
        return Box(
            floor(characters.minOf { it.left }).toInt(), floor(characters.minOf { it.top }).toInt(),
            ceil(characters.maxOf { it.right }).toInt(), ceil(characters.maxOf { it.bottom }).toInt(),
        )
    }

    /** What of [box] is inside [outer], where the view shows; null if nothing is */
    private fun inside(box: Box, outer: Box): Box? =
        Box(maxOf(box.left, outer.left), maxOf(box.top, outer.top), minOf(box.right, outer.right), minOf(box.bottom, outer.bottom)).takeUnless { it.isEmpty }

    private const val LINE_BREAKS = "\n  "
    private const val SENTENCE_ENDS = "。．！？!?」』…‥"
    private const val BULLETS = "・•●○◦◎■□◆◇▪▫▶▷►※★☆✓✔"
    private val NUMBERED = Regex("""^(\d{1,3}[.．)）]|[(（]\d{1,3}[)）])""")
}
