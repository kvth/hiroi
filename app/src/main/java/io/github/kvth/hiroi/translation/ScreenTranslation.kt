package io.github.kvth.hiroi.translation

import kotlin.math.abs

/**
 * The overlay's Translate, as Google Lens has it: every box's text translated and drawn where it
 * is. What's sent of a box, and a translation shared out over boxes joined by hand that are apart.
 */
object ScreenTranslation {
    /**
     * [text] as one piece to translate: its lines run on, as a paragraph or speech bubble does,
     * with a space between only where a side isn't Japanese or Chinese (which have none), and
     * runs of spaces as one.
     */
    fun source(text: String): String {
        val out = StringBuilder()
        for (line in text.lines().map { it.trim().replace(SPACES, " ") }.filter { it.isNotEmpty() }) {
            if (out.isNotEmpty() && !(unspaced(out.last()) && unspaced(line.first()))) out.append(' ')
            out.append(line)
        }
        return out.toString()
    }

    /**
     * [translation] in as many pieces as there are [weights], each about its weight's share of it
     * (boxes joined by hand that are apart: each gets as much as its text is of theirs). Cut
     * between words, or between characters in Chinese, which has no spaces; no piece is empty
     * while there are words enough, and none has spaces at its ends.
     */
    fun split(translation: String, weights: List<Int>): List<String> {
        val text = translation.trim()
        if (weights.size <= 1) return listOf(text)
        val cuts = if (text.any(::unspaced)) {
            (1 until text.length).filter { !text[it].isLowSurrogate() }
        } else {
            text.indices.filter { it > 0 && text[it - 1] == ' ' && text[it] != ' ' }
        }
        val total = weights.sumOf { maxOf(it, 0) }
        val pieces = mutableListOf<String>()
        var start = 0
        var share = 0
        for (k in 0 until weights.lastIndex) {
            share += maxOf(weights[k], 0)
            val target = if (total > 0) text.length * share.toFloat() / total else text.length * (k + 1f) / weights.size
            // Leaving a cut for each piece still to come, where there are enough
            val after = cuts.filter { it > start }
            val toCome = weights.lastIndex - k - 1
            val usable = if (after.size > toCome) after.dropLast(toCome) else after
            val cut = usable.minByOrNull { abs(it - target) } ?: text.length
            pieces += text.substring(start, cut).trim()
            start = cut
        }
        pieces += text.substring(start).trim()
        return pieces
    }

    /** Written without spaces between words: CJK's scripts and punctuation, and full-width forms */
    private fun unspaced(c: Char) = c.code in 0x2E80..0x9FFF || c.code in 0xF900..0xFAFF || c.code in 0xFF00..0xFFEF

    private val SPACES = Regex("\\s+")
}
