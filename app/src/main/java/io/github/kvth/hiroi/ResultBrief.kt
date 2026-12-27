package io.github.kvth.hiroi

/**
 * A lookup's first result in a line or two, for the panel while a finger slides over the text (the
 * Rust core's ResultBrief): its [headword], its [reading] (empty when it's the headword's own, or
 * none), and its first [meanings] in each language, or of its kanji when only kanji were found;
 * its frequency [rank], if a list ranks it, and its [kanaRank], if one ranks it written in kana.
 */
data class ResultBrief(val headword: String, val reading: String, val meanings: List<Meaning>, val rank: Int? = null, val kanaRank: Int? = null) {
    /**
     * A line of meanings: the first glosses of the first entry in a [language] (its code: en, de),
     * null where it isn't known or doesn't need saying (definitions in Japanese, a kanji's)
     */
    data class Meaning(val text: String, val language: String? = null) {
        /** What goes before the line: nothing for English, the language's [flag] (🇩🇪) if it has one, else its code (DE) */
        fun label(flag: Boolean): String? {
            val code = language?.takeUnless { it == "en" }?.uppercase() ?: return null
            return if (flag) RustSetup.tabFlags(listOf(code))[code] ?: code else code
        }
    }
}
