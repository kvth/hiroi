package io.github.kvth.hiroi

import java.text.Normalizer

/**
 * Checks the app's boxes that don't say where their characters are against what OCR read in the
 * screenshot. Those are mostly what the app says to screen readers rather than text it draws:
 * Instagram has 「いいね！」の数は1621件です。… under a heart and 1,621, and labels its buttons and
 * the whole reel. A box OCR read the same text in (most of it: OCR misreads some characters) is
 * kept, where OCR read it, and with OCR's characters if it read exactly the box's text; one it
 * didn't isn't on screen.
 */
object OcrCheck {
    /**
     * [boxes]: each app box as OCR has it: the same one, null (not on screen) or the one placed
     * where OCR read it; [used]: the OCR lines that placed one, which aren't boxes of their own.
     */
    class Result(val boxes: List<ScreenBlock?>, val used: Set<Int>)

    fun check(app: List<ScreenBlock>, lines: List<ScreenBlock>): Result {
        val used = mutableSetOf<Int>()
        val boxes = app.map { box ->
            if (box.ocr || box.characters != null || !box.hasJapanese()) return@map box
            val text = letters(box.text)
            if (text.isEmpty()) return@map box
            val inside = lines.indices.filter { i -> lines[i].bounds.let { box.bounds.contains((it.left + it.right) / 2, (it.top + it.bottom) / 2) } }
            val read = letters(inside.joinToString("") { lines[it].text })
            if (2 * commonLength(text, read) < SAME * (text.length + read.length)) return@map null
            used += inside
            val line = inside.singleOrNull()?.let(lines::get)
            if (line != null && line.text == box.text.trim()) {
                // OCR's text is the box's from its first character on
                val selection = box.selection?.let { (it.first - box.textOffset)..(it.last - box.textOffset) }?.takeIf { it.first >= 0 && it.last < line.text.length }
                ScreenBlock(line.text, line.bounds, line.characters, selection = selection)
            } else {
                ScreenBlock(box.text, inside.map { lines[it].bounds }.reduce(Box::union), textOffset = box.textOffset, selection = box.selection)
            }
        }
        return Result(boxes, used)
    }

    /** How much of the two texts must be the same, of their length together */
    private const val SAME = 0.6

    /** The letters and digits, full-width forms as their usual ones (！ as !, ５ as 5): punctuation is what OCR reads worst */
    private fun letters(text: String) = Normalizer.normalize(text, Normalizer.Form.NFKC).filter(Char::isLetterOrDigit)

    /** How long the longest sequence of characters both have in that order is */
    private fun commonLength(a: String, b: String): Int {
        var previous = IntArray(b.length + 1)
        var row = IntArray(b.length + 1)
        for (x in a) {
            for (j in b.indices) row[j + 1] = if (x == b[j]) previous[j] + 1 else maxOf(previous[j + 1], row[j])
            previous = row.also { row = previous }
        }
        return previous[b.length]
    }
}
