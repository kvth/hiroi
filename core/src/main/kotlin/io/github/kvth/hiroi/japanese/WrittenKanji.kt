package io.github.kvth.hiroi.japanese

import java.text.Normalizer

/**
 * What handwriting recognition's candidates are as kanji, for writing one to look up: a single
 * kanji, radical or stroke, nothing else. Kangxi radicals (⼝) become their kanji (口), and kana
 * that look like a part (ロ, ハ, ノ) become it, since the recognizer prefers kana.
 */
object WrittenKanji {
    /** Kana and the long-vowel mark, as the kanji or radical they look like */
    private val lookAlikes = mapOf(
        "ロ" to "口", "エ" to "工", "カ" to "力", "タ" to "夕", "ト" to "卜", "ニ" to "二", "ハ" to "八",
        "ノ" to "丿", "ム" to "厶", "ヨ" to "彐", "ヒ" to "匕", "メ" to "乂", "ー" to "一", "へ" to "乀", "ヘ" to "乀",
    )

    /** The kanji or radical [candidate] is, or null if it's none (kana, Latin letters, punctuation, several characters) */
    fun of(candidate: String): String? {
        val text = candidate.trim()
        lookAlikes[text]?.let { return it }
        // NFKC makes a Kangxi radical (⼈) the kanji the dictionaries have (人)
        val character = Normalizer.normalize(text, Normalizer.Form.NFKC).takeIf { it.codePointCount(0, it.length) == 1 }
            ?: text.takeIf { it.codePointCount(0, it.length) == 1 } ?: return null
        return character.takeIf { isKanjiOrPart(it.codePointAt(0)) }
    }

    /** [candidates] as kanji ([of]), the likeliest first, without repeats */
    fun of(candidates: List<String>): List<String> = candidates.mapNotNull { of(it) }.distinct()

    private fun isKanjiOrPart(c: Int): Boolean =
        c == '々'.code || c == '〆'.code || c == '〇'.code ||
            c in 0x2E80..0x2FDF || // CJK radicals supplement, Kangxi radicals
            c in 0x31C0..0x31EF || // CJK strokes
            c in 0x3400..0x4DBF || // extension A
            c in 0x4E00..0x9FFF ||
            c in 0xF900..0xFAFF || // compatibility ideographs
            c in 0x20000..0x3FFFF // extensions B and on
}
