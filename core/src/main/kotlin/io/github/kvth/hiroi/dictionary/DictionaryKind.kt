package io.github.kvth.hiroi.dictionary

/**
 * What a term dictionary's entries are, beyond the language of its definitions: words, names
 * (JMnedict), grammar points (DOJG, Bunpro) or encyclopedia articles (Wikipedia, Pixiv). Yomitan's
 * index.json doesn't say, so it's [detected][detect], and can be set by hand
 * ([DictionarySettings.setKind]). A kind other than words has its own [tab] ([ResultTabs]), and
 * names and encyclopedias show only for text no word matches as much of ([onlyWithoutWords]).
 */
enum class DictionaryKind(val id: String, val tab: String?) {
    WORDS("words", null),
    NAMES("names", "名前"),
    GRAMMAR("grammar", "文法"),
    ENCYCLOPEDIA("encyclopedia", "百科"),
    ;

    /** Its entries show only for text no word of another kind matches as much of: 春 is a word, not the name Haru */
    val onlyWithoutWords: Boolean get() = this == NAMES || this == ENCYCLOPEDIA

    companion object {
        fun of(id: String?): DictionaryKind? = entries.firstOrNull { it.id == id }

        private val NAME_TITLES = listOf("jmnedict", "enamdict", "names", "人名", "地名", "名前")
        private val ENCYCLOPEDIA_TITLES = listOf("wikipedia", "dbpedia", "pixiv", "encyclopedia", "百科")
        private val GRAMMAR_TITLES = listOf("grammar", "文法", "文型", "bunpro", "dojg")
        private val GRAMMAR_DESCRIPTIONS = listOf("grammar", "文法", "文型")

        /**
         * The kind of a dictionary by its [title], its index.json's [description], and [nameShare]:
         * how many of its terms have a name's tag (category "name", as JMnedict's fem, surname,
         * place). The title goes first, as descriptions mention much; words if nothing tells.
         */
        fun detect(title: String, description: String, nameShare: Double): DictionaryKind {
            fun String.hasAny(words: List<String>) = lowercase().let { text -> words.any { it in text } }
            return when {
                title.hasAny(NAME_TITLES) -> NAMES
                title.hasAny(ENCYCLOPEDIA_TITLES) -> ENCYCLOPEDIA
                title.hasAny(GRAMMAR_TITLES) -> GRAMMAR
                nameShare >= NAMES_SHARE -> NAMES
                description.hasAny(GRAMMAR_DESCRIPTIONS) -> GRAMMAR
                else -> WORDS
            }
        }

        /** How many of a dictionary's terms have a name's tag for it to be a name dictionary, at least */
        private const val NAMES_SHARE = 0.5
    }
}
