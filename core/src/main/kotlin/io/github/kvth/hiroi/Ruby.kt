package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.japanese.Japanese

/** Characters [start] to [end] (exclusive) of a text, written with [reading] over them: a web page's <ruby> */
data class Ruby(val start: Int, val end: Int, val reading: String)

/**
 * The results with the words read as the furigana in [text] says first, the others after them
 * as they were: 今日 as きょう before こんにち where the page wrote きょう over it. A word fits if
 * its reading starts with the readings of the [rubies] that the text it matched starts with,
 * and the kana between them. As they were where no ruby starts that text, or no word fits.
 */
fun LookupResult.byFurigana(text: String, rubies: List<Ruby>): LookupResult {
    if (rubies.isEmpty() || sections.isNotEmpty()) return this
    val (fit, rest) = terms.partition { term ->
        val reading = furigana(text, rubies, start, start + term.source.length)
        reading != null && Japanese.toHiragana(term.reading).startsWith(reading)
    }
    return if (fit.isEmpty() || rest.isEmpty()) this else copy(terms = fit + rest)
}

/**
 * How [text]'s characters [from] to [to] are read, as far as its [rubies] say: their readings
 * and the kana between them, up to the last ruby (what comes after it may be inflected). Null if
 * none starts at [from], or a ruby's base starts before it.
 */
internal fun furigana(text: String, rubies: List<Ruby>, from: Int, to: Int): String? {
    val out = StringBuilder()
    var known = 0
    var i = from
    while (i < to) {
        val ruby = rubies.firstOrNull { it.start == i }
        if (ruby != null) {
            if (ruby.end > to) break
            out.append(Japanese.toHiragana(ruby.reading))
            known = out.length
            i = ruby.end
            continue
        }
        // Inside a ruby's base, or a character without one: the rest isn't known
        if (rubies.any { i in it.start until it.end } || !Japanese.isKanaOnly(text[i].toString())) break
        out.append(Japanese.toHiragana(text[i].toString()))
        i++
    }
    return out.substring(0, known).takeIf { it.isNotEmpty() }
}
