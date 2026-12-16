package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.Ruby
import io.github.kvth.hiroi.japanese.Japanese

/** Readings for the kanji parts of a word, like Yomitan's distributeFurigana. */
object Furigana {
    /** A run of text with its reading; [reading] is null for kana (no ruby needed). */
    data class Segment(val text: String, val reading: String?)

    /** 食べる + たべる -> 食(た) べる; falls back to one ruby over the whole word. */
    fun distribute(expression: String, reading: String): List<Segment> {
        if (reading.isEmpty() || reading == expression) return listOf(Segment(expression, null))
        val runs = runs(expression)
        if (runs.all { it.second }) return listOf(Segment(expression, null)) // kana only (e.g. katakana word)
        val pattern = runs.joinToString("") { (text, kana) -> if (kana) Regex.escape(Japanese.toHiragana(text)) else "(.+?)" }
        val match = Regex("^$pattern$").matchEntire(Japanese.toHiragana(reading))
            ?: return listOf(Segment(expression, reading))
        var group = 1
        return runs.map { (text, kana) -> if (kana) Segment(text, null) else Segment(text, match.groupValues[group++]) }
    }

    /**
     * Furigana for [source], an inflected form of [expression] (食べた of 食べる): the part shared
     * with the dictionary form keeps its readings, the inflected tail is kana anyway.
     */
    fun forSource(source: String, expression: String, reading: String): List<Segment> {
        val out = mutableListOf<Segment>()
        var position = 0
        for (segment in distribute(expression, reading)) {
            if (!source.startsWith(segment.text, position)) break
            out += segment
            position += segment.text.length
        }
        if (position < source.length) out += Segment(source.substring(position), null)
        return out
    }

    /**
     * Running text (a sentence) split into words with readings, as Yomitan's scanning parser
     * splits it, for sentence furigana and the search page: [lookUp] gives the dictionary word at a
     * position, as the overlay finds it. Words are looked up at every character, kana too, so a
     * word with a kana prefix is one word (ご飯, not ご + 飯 read めし). Text no word starts in is
     * one segment until the next word; a word of one character only counts if it's Japanese.
     */
    fun forText(text: String, lookUp: (String, Int) -> TermGroupLike?): List<List<Segment>> {
        val out = mutableListOf<List<Segment>>()
        val unmatched = StringBuilder()
        fun flush() {
            if (unmatched.isEmpty()) return
            out += listOf(Segment(unmatched.toString(), null))
            unmatched.clear()
        }
        var i = 0
        while (i < text.length) {
            val term = lookUp(text, i)
            val length = term?.source?.length ?: 0
            if (term != null && length > 0 && i + length <= text.length && (length > 1 || Japanese.isJapanese(text[i]))) {
                flush()
                out += forSource(text.substring(i, i + length), term.expression, term.reading)
                i += length
            } else {
                unmatched.append(text[i])
                i++
            }
        }
        flush()
        return out
    }

    /** The parts of a looked-up word [forText] needs. */
    data class TermGroupLike(val source: String, val expression: String, val reading: String)

    /**
     * [words] of [text] (as [forText] splits it) with the furigana a web page wrote over the text
     * ([rubies], over [text]) in place of the readings found: characters a ruby is over are read
     * as it says (one segment, as the page wrote it, so 出会 read でく stays so), a word's
     * segments no ruby is over keep their readings, and what's left of a segment a ruby cuts into
     * goes without one. Words a ruby runs across are one word. [words] as they are if they aren't
     * [text]'s.
     */
    fun withRubies(text: String, words: List<List<Segment>>, rubies: List<Ruby>): List<List<Segment>> {
        val over = rubies.filter { it.start >= 0 && it.start < it.end && it.end <= text.length && it.reading.isNotBlank() }.sortedBy { it.start }
        if (over.isEmpty() || words.joinToString("") { word -> word.joinToString("") { it.text } } != text) return words
        val starts = words.runningFold(0) { at, word -> at + word.sumOf { it.text.length } }
        // The words a ruby runs across, together
        val groups = mutableListOf<MutableList<Int>>()
        for (i in words.indices) {
            val start = starts[i]
            if (groups.isNotEmpty() && over.any { it.start < start && it.end > start }) groups.last() += i else groups += mutableListOf(i)
        }
        return groups.map { group ->
            val from = starts[group.first()]
            val to = starts[group.last() + 1]
            val rubiesHere = over.filter { it.start < to && it.end > from }
            if (rubiesHere.isEmpty()) return@map group.flatMap(words::get)
            // Each segment with where it starts and ends in the text
            val segments = group.flatMap { i ->
                var at = starts[i]
                words[i].map { segment -> Triple(at, at + segment.text.length, segment).also { at += segment.text.length } }
            }
            val out = mutableListOf<Segment>()
            fun add(segment: Segment) {
                val last = out.lastOrNull()
                if (last != null && last.reading == null && segment.reading == null) out[out.lastIndex] = Segment(last.text + segment.text, null) else out += segment
            }
            var i = from
            while (i < to) {
                val ruby = rubiesHere.firstOrNull { it.start == i }
                if (ruby != null) {
                    add(Segment(text.substring(ruby.start, ruby.end), ruby.reading))
                    i = ruby.end
                    continue
                }
                val next = rubiesHere.filter { it.start > i }.minOfOrNull { it.start } ?: to
                val (start, end, segment) = segments.first { i >= it.first && i < it.second }
                val until = minOf(end, next)
                add(if (start == i && end == until) segment else Segment(text.substring(i, until), null))
                i = until
            }
            out
        }
    }

    /** <ruby>食<rt>た</rt></ruby>べる */
    fun html(segments: List<Segment>): String = segments.joinToString("") {
        if (it.reading == null) Html.escape(it.text) else "<ruby>${Html.escape(it.text)}<rt>${Html.escape(it.reading)}</rt></ruby>"
    }

    /** Anki's furigana syntax: 食[た]べる, a space before each reading group but the first */
    fun plain(segments: List<Segment>): String = buildString {
        for (segment in segments) {
            if (segment.reading == null) append(segment.text) else append(' ').append(segment.text).append('[').append(segment.reading).append(']')
        }
    }.trimStart()

    fun kana(segments: List<Segment>): String = segments.joinToString("") { it.reading ?: it.text }

    private fun isKana(c: Char) = c in '぀'..'ヿ' && c != '・'

    private fun runs(text: String): List<Pair<String, Boolean>> {
        val runs = mutableListOf<Pair<String, Boolean>>()
        for (c in text) {
            val kana = isKana(c)
            if (runs.isNotEmpty() && runs.last().second == kana) runs[runs.lastIndex] = (runs.last().first + c) to kana
            else runs += c.toString() to kana
        }
        return runs
    }
}

object Html {
    fun escape(text: String): String = buildString(text.length) {
        for (c in text) when (c) {
            '&' -> append("&amp;")
            '<' -> append("&lt;")
            '>' -> append("&gt;")
            '"' -> append("&quot;")
            else -> append(c)
        }
    }

    /** Text from HTML: without its tags (a line break a space), the entities [escape] makes and Anki's &nbsp; decoded */
    fun text(html: String): String = html
        .replace(Regex("<br\\s*/?>", RegexOption.IGNORE_CASE), " ")
        .replace(Regex("<[^>]*>"), "")
        .replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'")
        .replace("&amp;", "&")
}
