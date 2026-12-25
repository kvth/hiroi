package io.github.kvth.hiroi.dictionary

/**
 * How a dictionary writes its own word in its definitions, to keep them short: 和独大辞典 has
 * ～義務 under 記帳 (記帳義務), 大辞泉 「―義務」 under 納税. Yomitan's index.json doesn't say, so
 * it's [detected][detect] from the title, and can be set by hand ([DictionarySettings.setHeadwordMark]).
 * The results and cards show the word there, in bold (the Rust core fills it in), so that it reads
 * as written and a lookup from it in the results finds the whole word (記帳義務, not 義務).
 */
enum class HeadwordMark(val id: String, val marks: String) {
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
    }
}
