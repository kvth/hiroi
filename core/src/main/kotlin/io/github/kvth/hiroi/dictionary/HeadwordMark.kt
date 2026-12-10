package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.japanese.Deinflector
import io.github.kvth.hiroi.japanese.Japanese
import org.json.JSONArray
import org.json.JSONObject
import java.net.URLEncoder

/**
 * How a dictionary writes its own word in its definitions, to keep them short: 和独大辞典 has
 * ～義務 under 記帳 (記帳義務), 大辞泉 「―義務」 under 納税. Yomitan's index.json doesn't say, so
 * it's [detected][detect] from the title, and can be set by hand ([DictionarySettings.setHeadwordMark]).
 * The results and cards show the word there, in bold ([fill]), so that it reads as written and
 * a lookup from it in the results finds the whole word (記帳義務, not 義務).
 */
enum class HeadwordMark(val id: String, private val marks: String) {
    NONE("none", ""),

    /** ～ (or 〜) is the whole word, anywhere: 和独大辞典's ～義務 and 温かい's ～もの, 新和英's 〜する */
    WORD("word", "～〜"),

    /**
     * ― in examples (in 「」) is the word, or the part of it before the kana written after it:
     * 漢検漢字辞典's 「―い」 under 高い and 「―ていく」 under 食べる, 大辞泉's 「―・べてみる」
     * (the ・ says where the kana start).
     */
    STEM("stem", "―"),
    ;

    companion object {
        fun of(id: String?): HeadwordMark? = entries.firstOrNull { it.id == id }

        private val WORD_TITLES = listOf("和独大辞典", "新和英")
        private val STEM_TITLES = listOf("大辞泉", "漢検漢字辞典")

        /** How a dictionary titled [title] writes its word: those known by their title, else [NONE] (実用日本語表現辞典's ～ is any word) */
        fun detect(title: String): HeadwordMark = when {
            WORD_TITLES.any { it in title } -> WORD
            STEM_TITLES.any { it in title } -> STEM
            else -> NONE
        }

        /**
         * Whether a word of these word classes (Yomitan's rules, as Jitendex's v5k, adj-i)
         * conjugates by its last kana, so that 「―いて」 under 歩く is 歩いて.
         */
        fun inflects(rules: Iterable<String>): Boolean =
            rules.any { it == "v1" || it.startsWith("v5") || it == "vk" || it == "vz" || it == "adj-i" }

        /** Whether [term]'s word [expression] conjugates by its last kana, as its entries' word classes say */
        fun inflects(term: TermGroup, expression: String): Boolean =
            inflects((term.entries + term.more).filter { it.expression == expression }.flatMap { it.rules.split(' ') })

        /** Kana a word that conjugates can end in: 高い, 歩く, 食べる, and older Japanese's けがらふ */
        private const val ENDINGS = "いうくぐすずつぬふぶむる"

        /** How many characters before a mark a word with it can start at: 複式～ */
        private const val BEFORE = 3

        /** How many characters after a mark a word with it is looked for in */
        private const val AFTER = 10

        /** Prefixes written in kana that go before a word: お～, ご～ */
        private const val PREFIXES = "おご"

        /** Numerals on both sides of a ～ make it a range (二～三, 一五六二～一六一一) */
        private const val NUMERALS = "0123456789０１２３４５６７８９〇一二三四五六七八九十百千万"
    }

    /**
     * [glossary] (a definition's JSON array of items) with each of its marks the [word] it
     * stands for, or the part of it before the kana that follow ([STEM]; [inflects]: the word
     * conjugates, [HeadwordMark.inflects]), in a bold span. An item of plain text that has one
     * becomes structured content, its line breaks <br>. The glossary itself if it has none.
     *
     * With [existing], where the word there and the Japanese written around it are a word of its
     * own (和独大辞典's ～義務 under 記帳: 記帳義務, 複式～ 複式記帳), that is a link to it, as a
     * dictionary's links to other words are, so the results show which have an entry. [existing]
     * says which of some forms are a dictionary's words ([DictionaryStore.existingForms]).
     */
    fun fill(glossary: String, word: String, inflects: Boolean = false, existing: ((Collection<String>) -> Set<String>)? = null): String {
        if (this == NONE || word.isEmpty() || marks.none { it in glossary || glossary.contains(escaped(it), ignoreCase = true) }) return glossary
        val items = runCatching { JSONArray(glossary) }.getOrNull() ?: return glossary
        val filler = Filler(word, inflects, existing)
        val out = JSONArray()
        for (i in 0 until items.length()) {
            val item = items.get(i)
            filler.next()
            val text = when {
                item is String -> item
                item is JSONObject && item.optString("type") == "text" -> item.optString("text")
                else -> null
            }
            out.put(
                when {
                    text != null -> filler.text(text, lines = true)?.let { JSONObject().put("type", "structured-content").put("content", it) } ?: item
                    item is JSONObject && item.optString("type") == "structured-content" ->
                        filler.node(item.opt("content"))?.let { content -> JSONObject(item.toString()).put("content", content) } ?: item
                    else -> item
                },
            )
        }
        return if (filler.filled) out.toString() else glossary
    }

    /** [mark] as JSON can have it written (― as \u2015, ～ as \uFF5E or \uff5e) */
    private fun escaped(mark: Char) = "\\u%04x".format(mark.code)

    /** Fills a glossary's text in the order it reads, knowing whether it's in 「」 or 〔〕 so far */
    private inner class Filler(private val word: String, private val inflects: Boolean, private val existing: ((Collection<String>) -> Set<String>)?) {
        var filled = false
        private var quotes = 0
        private var brackets = 0

        /** Starts a glossary item: what one leaves open doesn't go on into the next */
        fun next() {
            quotes = 0
            brackets = 0
        }

        /** [node] (structured content) with its marks filled; null if it has none */
        fun node(node: Any?): Any? = when (node) {
            is String -> text(node, lines = false)
            is JSONArray -> {
                val children = (0 until node.length()).map { node.get(it) }
                val changed = children.map { node(it) }
                if (changed.all { it == null }) {
                    null
                } else {
                    JSONArray().also { out ->
                        for ((child, new) in children.zip(changed)) {
                            // A string that became several nodes goes in as they are, not as a list in the list
                            if (child is String && new is JSONArray) for (j in 0 until new.length()) out.put(new.get(j)) else out.put(new ?: child)
                        }
                    }
                }
            }
            is JSONObject -> node(node.opt("content"))?.let { content -> JSONObject(node.toString()).put("content", content) }
            else -> null
        }

        /**
         * [text]'s nodes, the marks in it replaced by bold spans, and with [lines] its line breaks
         * <br> (it was plain text); null if it has no mark to fill.
         */
        fun text(text: String, lines: Boolean): JSONArray? {
            val out = JSONArray()
            val plain = StringBuilder()
            fun flush() {
                if (plain.isEmpty()) return
                if (lines) {
                    plain.split('\n').forEachIndexed { k, line ->
                        if (k > 0) out.put(JSONObject().put("tag", "br"))
                        if (line.isNotEmpty()) out.put(line)
                    }
                } else {
                    out.put(plain.toString())
                }
                plain.clear()
            }
            var any = false
            var i = 0
            // Where the text in plain starts
            var from = 0
            while (i < text.length) {
                val c = text[i]
                when (c) {
                    '「', '『' -> quotes++
                    '」', '』' -> quotes = (quotes - 1).coerceAtLeast(0)
                    '〔' -> brackets++
                    '〕' -> brackets = (brackets - 1).coerceAtLeast(0)
                }
                val replaced = if (c in marks) replacement(text, i) else null
                if (replaced == null) {
                    plain.append(c)
                    i++
                    continue
                }
                val (shown, length) = replaced
                val bold = JSONObject().put("tag", "span").put("style", JSONObject().put("fontWeight", "bold")).put("content", shown)
                val found = existing?.let { compound(it, text, from, i, shown, i + length) }
                if (found == null) {
                    flush()
                    out.put(bold)
                    i += length
                } else {
                    // The word's characters before the mark come out of plain, into the link
                    val (before, after) = found
                    plain.setLength(plain.length - before.length)
                    flush()
                    val content = JSONArray()
                    if (before.isNotEmpty()) content.put(before)
                    content.put(bold)
                    if (after.isNotEmpty()) content.put(after)
                    val query = URLEncoder.encode(before + shown + after, "UTF-8").replace("+", "%20")
                    out.put(JSONObject().put("tag", "a").put("href", "?query=$query&wildcards=off").put("content", content))
                    i += length + after.length
                }
                any = true
                from = i
            }
            if (!any) return null
            flush()
            filled = true
            return out
        }

        /**
         * The Japanese around the mark at [at] in [text] (from [from] on, up to [end]), [shown]
         * in its place, that is a word with an entry of its own, as [existing] says: what of it
         * comes before the mark and after it; null if there's no such word, or only the [word]
         * itself (歩いて under 歩く). The one that starts farthest back, the longest from there.
         * Kana before the mark aren't part of it (の～, を～), but for a prefix (お～).
         */
        private fun compound(existing: (Collection<String>) -> Set<String>, text: String, from: Int, at: Int, shown: String, end: Int): Pair<String, String>? {
            var start = at
            while (start > from && at - start < BEFORE && (prefixes(text[start - 1]) || start == at && text[start - 1] in PREFIXES)) start--
            var stop = end
            while (stop < text.length && stop - end < AFTER && Japanese.isJapanese(text[stop]) && text[stop] !in marks) stop++
            val before = text.substring(start, at)
            val filled = before + shown + text.substring(end, stop)
            val marked = before.length + shown.length
            for (s in 0..before.length) {
                // From the mark on, it has to take more than the word; from before it, all of it
                val sources = (filled.length downTo marked + if (s == before.length) 1 else 0).map { filled.substring(s, it) }
                // Text that can be the word conjugated is that (食べてみる 食べて, 歩き), not another word
                val forms = sources.associateWith { source -> Deinflector.deinflect(source).map { it.text }.takeIf { word !in it }.orEmpty() }
                val found = existing(forms.values.flatten().toSet())
                val source = sources.firstOrNull { source -> forms.getValue(source).any { it in found } } ?: continue
                return before.substring(s) to filled.substring(marked, s + source.length)
            }
            return null
        }

        /** Whether [c] can start a word with the word before its mark: kanji or katakana (複式～, オフィス～) */
        private fun prefixes(c: Char) = Japanese.isKanji(c) || c in 'ァ'..'ヺ' || c == 'ー' || c == '々'

        /** What the mark at [at] in [text] stands for, and how many characters it takes there (with 大辞泉's ・); null if it isn't the word */
        private fun replacement(text: String, at: Int): Pair<String, Int>? {
            val before = text.getOrNull(at - 1)
            val after = text.getOrNull(at + 1)
            // ―― and ～～ are dashes, a mark in 〔〕 part of a reading (大辞泉's 〔しづ―〕), one between numbers a range
            if (before != null && before in marks || after != null && after in marks) return null
            if (brackets > 0) return null
            if (before != null && after != null && before in NUMERALS && after in NUMERALS) return null
            if (this@HeadwordMark == WORD) {
                // 新和英's 《pl. 〜s》 is the English word
                return if (after != null && (after in 'a'..'z' || after in 'A'..'Z')) null else word to 1
            }
            // ― is a dash outside examples (大辞泉's titles: 白さと想像力―アメリカ文学の黒人像)
            if (quotes == 0) return null
            val dotted = after == '・'
            val start = at + if (dotted) 2 else 1
            return stem(text.substring(start.coerceAtMost(text.length), (start + word.length + 1).coerceAtMost(text.length)), dotted) to start - at
        }

        /**
         * The part of the word ― stands for before [after], the text after it (as long as the word): all of it (孤立 「―無援」,
         * 静か 「―な宿」), or, for a word that conjugates, what comes before the kana written after
         * it: 高い 「―い」, 食べる 「―・べてみる」 (its ending changed in 鄙びる 「―びた」), 歩く 「―いて」.
         */
        private fun stem(after: String, dotted: Boolean): String {
            // 大辞泉's older Japanese is in katakana: 「―・シウ果テタ」
            val rest = Japanese.toHiragana(after)
            val first = rest.firstOrNull() ?: return word
            if (first !in 'ぁ'..'ゖ') return word
            // Kana after a word that doesn't end like one that conjugates are another word (かに 「―に挟まれる」)
            if (!dotted && !inflects && word.last() !in ENDINGS) return word
            val kana = word.takeLastWhile { it in 'ぁ'..'ゖ' }.length.coerceAtMost(word.length - 1)
            // The kana of its dictionary form (高い 「―い」, 亜ぐ 「―ぐ」), else with their last changed (企てる 「―てている」)
            for (k in kana downTo 1) if (rest.startsWith(word.takeLast(k))) return word.dropLast(k)
            for (k in kana downTo 2) if (rest.startsWith(word.takeLast(k).dropLast(1))) return word.dropLast(k)
            // Only its last changed: 歩く 「―いて」, 美しい 「―・く響く」
            if ((dotted || inflects) && word.length > 1 && word.last() in ENDINGS) return word.dropLast(1)
            return word
        }
    }
}
