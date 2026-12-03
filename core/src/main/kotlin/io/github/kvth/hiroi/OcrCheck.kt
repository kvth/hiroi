package io.github.kvth.hiroi

import io.github.kvth.hiroi.japanese.Japanese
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

    /**
     * Whether OCR's [line] is furigana over text of [others] (the app's boxes, OCR's other
     * lines), not text of its own: kana only, right over kanji of one of them, and either how
     * the app says they're read (a web page's <ruby>, which OCR reads as lines of their own: あな
     * over 穴) or at most [FURIGANA_SIZE] as tall as they are.
     */
    fun isFurigana(line: ScreenBlock, others: List<ScreenBlock>): Boolean {
        val text = letters(line.text)
        if (text.isEmpty() || !Japanese.isKanaOnly(text)) return false
        val box = line.bounds
        for (other in others) {
            if (other === line) continue
            val characters = other.characters ?: continue
            // Across from it and reaching well below it, from at most its height under it: a
            // <ruby>'s box has its furigana in it (穴's [320, 1563, 367, 1642] around あな's
            // [325, 1570, 360, 1588]), a picture's kanji start under them
            val under = other.text.indices.filter { i ->
                val c = characters.getOrNull(other.textOffset + i) ?: return@filter false
                Japanese.isKanji(other.text[i]) && c.centerX >= box.left && c.centerX <= box.right &&
                    c.bottom >= box.bottom + box.height / 2f && c.top <= box.bottom + box.height
            }
            if (under.isEmpty()) continue
            val readings = other.rubies.filter { ruby -> under.any { it in ruby.start until ruby.end } }.joinToString("") { it.reading }
            if (readings.isNotEmpty() && Japanese.toHiragana(letters(readings)) == Japanese.toHiragana(text)) return true
            val height = under.map { characters[other.textOffset + it]!!.height }.sorted()[under.size / 2]
            if (box.height <= height * FURIGANA_SIZE) return true
        }
        return false
    }

    /** How tall furigana are at most, of the characters under them (they're about half) */
    private const val FURIGANA_SIZE = 0.7

    /**
     * Whether the app's boxes across OCR's [line] have its text between them, in their order:
     * a web page's line the app gives in pieces ("See also" and a link 穴が開く), and without
     * where their characters are (the assistant's). Only boxes about a line tall count, and
     * only if they say little more: a picture's description says a lot, and its text must count.
     */
    fun spelledOut(line: ScreenBlock, app: List<ScreenBlock>): Boolean {
        val text = letters(line.text)
        if (text.isEmpty()) return false
        val box = line.bounds
        val across = app.filter { other ->
            val b = other.bounds
            // On the same line: at least half of the line's height
            b.intersects(box) && b.height <= box.height * 3 && (minOf(b.bottom, box.bottom) - maxOf(b.top, box.top)) * 2 >= box.height
        }
        if (across.isEmpty()) return false
        val said = letters(across.sortedBy { it.bounds.left }.joinToString("") { it.text })
        return said.length <= text.length * 3 && commonLength(text, said) >= SPELLED * text.length
    }

    /**
     * Whether OCR's [line] is a line in Latin script with a symbol read as one kana: a list's ○
     * as る (る 5-dan intransitive), an icon as ロ. It's no Japanese.
     */
    fun isMisreadSymbol(line: ScreenBlock): Boolean {
        val text = letters(line.text)
        val japanese = text.filter(Japanese::isJapanese)
        return japanese.length == 1 && Japanese.isKanaOnly(japanese) && text.count { it in 'a'..'z' || it in 'A'..'Z' } >= 3
    }

    /** How much of OCR's line the app's boxes must say, as OCR misreads some characters */
    private const val SPELLED = 0.85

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
