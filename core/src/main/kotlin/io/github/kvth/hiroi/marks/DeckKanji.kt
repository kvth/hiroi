package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.japanese.Japanese

/**
 * The words you have in Anki by their kanji, for the kanji page: which of your words each kanji
 * is in and how well you know them, by the marks' rules ([MarkSettings.rules]: Mature, Learning,
 * New…), whose colours show it. [words]: each word with the rules its notes match, as the marks'
 * sync keeps them, other spellings from the field script too; [fieldWords]: only those in the
 * notes' chosen fields (the expression), which alone colour a kanji; [rules]: the enabled rules'
 * ids, the one that counts most first.
 */
class DeckKanji(words: Map<String, List<RuleNote>>, fieldWords: Map<String, List<RuleNote>>, rules: List<String>) {
    /** A word of yours with a kanji: the [rule] it's marked by (the first of [rules] one of its notes matches) and its [note] */
    data class Word(val word: String, val rule: String, val note: Long)

    /** A kanji's words, the best known first, then the shortest */
    private val byKanji: Map<String, List<Word>>

    /** The kanji in the words of [fieldWords], each with the best known of their rules */
    private val ruleByKanji: Map<String, String>

    private val rank = rules.withIndex().associate { (i, id) -> id to i }

    init {
        byKanji = index(words).mapValues { (_, list) -> list.sortedWith(compareBy({ rank.getValue(it.rule) }, { it.word.length }, { it.word })) }
        ruleByKanji = index(fieldWords).mapValues { (_, list) -> list.minBy { rank.getValue(it.rule) }.rule }
    }

    private fun index(words: Map<String, List<RuleNote>>): Map<String, List<Word>> {
        val index = HashMap<String, MutableList<Word>>()
        for ((word, notes) in words) {
            val best = notes.filter { it.ruleId in rank }.minByOrNull { rank.getValue(it.ruleId) } ?: continue
            val entry = Word(word, best.ruleId, best.noteId)
            for (c in word.filter(Japanese::isKanji).toSet()) index.getOrPut(c.toString()) { ArrayList() } += entry
        }
        return index
    }

    /** The kanji any of your words has */
    val kanji: Set<String> get() = byKanji.keys

    /** Your words with [kanji], the best known first */
    fun words(kanji: String): List<Word> = byKanji[kanji].orEmpty()

    /**
     * The rule [kanji] is coloured by: the best known of the words with it in your notes' chosen
     * fields; null if none has it, even if another spelling of one of them does (擒 of 虜)
     */
    fun rule(kanji: String): String? = ruleByKanji[kanji]
}
