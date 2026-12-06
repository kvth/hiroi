package io.github.kvth.hiroi

import io.github.kvth.hiroi.japanese.Japanese
import java.text.Normalizer

/**
 * Checks the app's boxes that don't say where their characters are against what OCR read in the
 * screenshot. Those are mostly what the app says to screen readers rather than text it draws:
 * Instagram has 「いいね！」の数は1621件です。… under a heart and 1,621, and labels its buttons and
 * the whole reel. A box OCR read the same text in (most of it: OCR misreads some characters) is
 * kept, where OCR read it, and with OCR's characters if it read exactly the box's text; one it
 * didn't isn't on screen. A field scrolled through text longer than it shows (a note in GitJournal,
 * a Flutter app) keeps the part OCR read ([shownPart]).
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
            if (2 * commonLength(text, read) < SAME * (text.length + read.length)) {
                val (shown, placed) = shownPart(box, inside.map(lines::get)) ?: return@map null
                used += placed.map(inside::get)
                return@map shown
            }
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
     * The part of [box]'s text OCR read on screen, in [lines] (those whose middle is in it), if the
     * box has much more: a field scrolled through a note, whose text is all of it. Where the
     * read lines are in it is found first ([find]); each line, top to bottom, is then found in
     * that stretch, and where OCR read a character is where the box's character there is, even
     * one it misread (購く for 轟く). The part is the whole lines of the box's text those are in;
     * the lines OCR read that aren't in it stay OCR's. Null if OCR didn't read enough of it
     * ([MIN_SHOWN] letters, [SAME] of the stretch), as a short line can be found anywhere in a
     * long text. Also the indices in [lines] of those found.
     */
    private fun shownPart(box: ScreenBlock, lines: List<ScreenBlock>): Pair<ScreenBlock, List<Int>>? {
        val order = lines.indices.sortedWith(compareBy({ lines[it].bounds.top }, { lines[it].bounds.left }))
        val read = order.joinToString("") { letters(lines[it].text) }
        if (read.length < MIN_SHOWN) return null
        val text = Letters(box.text)
        val (from, to) = find(read, text.letters)
        val stretch = text.letters.substring(from, to)
        if (2 * commonLength(read, stretch) < SAME * (read.length + stretch.length)) return null
        val characters = arrayOfNulls<BoxF>(box.text.length)
        val placed = mutableListOf<Int>()
        var at = from
        var first = -1
        var last = -1
        for (i in order) {
            val line = lines[i]
            val letters = Letters(line.text)
            if (letters.letters.isEmpty()) continue
            val pairs = align(letters.letters, text.letters.substring(at, to))
            if (pairs.isEmpty()) continue
            val same = pairs.count { (l, t) -> letters.letters[l] == text.letters[at + t] }
            val length = pairs.last().second - pairs.first().second + 1
            // Within the stretch, half its letters are enough: a short line OCR misread one of (購く)
            if (2 * same < letters.letters.length || length > 2 * letters.letters.length) continue
            for ((l, t) in pairs) characters[text.at[at + t]] = line.characters?.getOrNull(line.textOffset + letters.at[l])
            if (first < 0) first = text.at[at + pairs.first().second]
            last = text.at[at + pairs.last().second]
            at += pairs.last().second + 1
            placed += i
        }
        if (placed.isEmpty()) return null
        // Its whole lines, trimmed
        var start = box.text.lastIndexOf('\n', first) + 1
        var end = box.text.indexOf('\n', last).takeIf { it >= 0 } ?: box.text.length
        while (box.text[start].isWhitespace()) start++
        while (box.text[end - 1].isWhitespace()) end--
        val offset = box.textOffset
        return ScreenBlock(
            box.text.substring(start, end), placed.map { lines[it].bounds }.reduce(Box::union),
            List(offset) { null } + characters.toList().subList(0, end), offset + start,
            selection = box.selection, cursor = box.cursor,
        ) to placed
    }

    /** [text]'s letters ([letters]) and where each is in it ([at]) */
    private class Letters(text: String) {
        val letters: String
        val at: IntArray

        init {
            val found = StringBuilder()
            val at = mutableListOf<Int>()
            for ((i, c) in text.withIndex()) {
                for (n in letters(c.toString())) {
                    found.append(n)
                    at += i
                }
            }
            letters = found.toString()
            this.at = at.toIntArray()
        }
    }

    /**
     * Where in [text] [part] is, give or take what OCR misreads: the start and end (exclusive) of
     * the stretch that takes the fewest characters changed, left out or added to be [part].
     * Kept to two rows, as [text] may be a long note.
     */
    private fun find(part: String, text: String): Pair<Int, Int> {
        var cost = IntArray(text.length + 1)
        var start = IntArray(text.length + 1) { it }
        var nextCost = IntArray(text.length + 1)
        var nextStart = IntArray(text.length + 1)
        for (i in part.indices) {
            nextCost[0] = i + 1
            nextStart[0] = 0
            for (j in text.indices) {
                val changed = cost[j] + if (part[i] == text[j]) 0 else 1
                val leftOut = cost[j + 1] + 1
                val added = nextCost[j] + 1
                when (minOf(changed, leftOut, added)) {
                    changed -> { nextCost[j + 1] = changed; nextStart[j + 1] = start[j] }
                    leftOut -> { nextCost[j + 1] = leftOut; nextStart[j + 1] = start[j + 1] }
                    else -> { nextCost[j + 1] = added; nextStart[j + 1] = nextStart[j] }
                }
            }
            cost = nextCost.also { nextCost = cost }
            start = nextStart.also { nextStart = start }
        }
        val end = cost.indices.minBy { cost[it] }
        return start[end] to end
    }

    /**
     * [part]'s characters paired with those of [text] they are, in the stretch of [text] that's
     * most like it ([find]): the same character, or the one OCR misread there. Empty if none are.
     */
    private fun align(part: String, text: String): List<Pair<Int, Int>> {
        val cost = Array(part.length + 1) { IntArray(text.length + 1) }
        for (i in 1..part.length) cost[i][0] = i
        for (i in 1..part.length) for (j in 1..text.length) {
            cost[i][j] = minOf(cost[i - 1][j - 1] + if (part[i - 1] == text[j - 1]) 0 else 1, cost[i - 1][j] + 1, cost[i][j - 1] + 1)
        }
        var j = (0..text.length).minBy { cost[part.length][it] }
        var i = part.length
        val pairs = mutableListOf<Pair<Int, Int>>()
        while (i > 0 && j > 0) {
            when (cost[i][j]) {
                cost[i - 1][j - 1] + if (part[i - 1] == text[j - 1]) 0 else 1 -> { pairs += (i - 1) to (j - 1); i--; j-- }
                cost[i - 1][j] + 1 -> i--
                else -> j--
            }
        }
        return pairs.reversed()
    }

    /**
     * Whether OCR's [line] is furigana over text of [others] (the app's boxes, OCR's other
     * lines), not text of its own: kana only, right over kanji of one of them (or on their right,
     * in a column of vertical text), and either how the app says they're read (a web page's
     * <ruby>, which OCR reads as lines of their own: あな over 穴) or at most [FURIGANA_SIZE] as
     * tall (as wide, beside a column) as they are.
     */
    fun isFurigana(line: ScreenBlock, others: List<ScreenBlock>): Boolean {
        val text = letters(line.text)
        if (text.isEmpty() || !Japanese.isKanaOnly(text)) return false
        val box = line.bounds
        val column = box.height >= box.width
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
            // In a column, the same on their left: furigana are on the right of vertical text
            val beside = if (under.isNotEmpty() || !column) emptyList() else other.text.indices.filter { i ->
                val c = characters.getOrNull(other.textOffset + i) ?: return@filter false
                Japanese.isKanji(other.text[i]) && c.centerY >= box.top && c.centerY <= box.bottom &&
                    c.left <= box.left - box.width / 2f && c.right >= box.left - box.width
            }
            val kanji = under.ifEmpty { beside }
            if (kanji.isEmpty()) continue
            val readings = other.rubies.filter { ruby -> kanji.any { it in ruby.start until ruby.end } }.joinToString("") { it.reading }
            if (readings.isNotEmpty() && Japanese.toHiragana(letters(readings)) == Japanese.toHiragana(text)) return true
            val size = kanji.map { characters[other.textOffset + it]!!.let { c -> if (under.isEmpty()) c.width else c.height } }.sorted()[kanji.size / 2]
            if ((if (under.isEmpty()) box.width else box.height) <= size * FURIGANA_SIZE) return true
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

    /** How many letters OCR must read in a box for the part it shows to be found in its text */
    private const val MIN_SHOWN = 8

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
