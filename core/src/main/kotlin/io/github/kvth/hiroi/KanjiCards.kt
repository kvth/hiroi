package io.github.kvth.hiroi

import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.japanese.KanjiParts
import org.json.JSONObject

/** What a word's kanji cards have, in the results (the Kanji ▸ tag) and on Anki cards ({kanji-glossary}) */
object KanjiCards {
    /** How many kanji built with a kanji its card shows before the others are folded */
    const val USED_IN = 24

    /**
     * The label of the notes that say what a kanji is built from (JPDB's "漢字分解:"), which its
     * parts say too, or that it's a part of its own (子, which JPDB splits into its strokes 乛 亅 一)
     */
    const val PARTS_NOTE = "漢字分解"

    const val ON = "on"
    const val KUN = "kun"

    /** Readings a kanji has in words, as JPDB lists them (そん(68%) そこ(29%) ぞん(1%)…), on and kun alike */
    const val USAGE = "usage"

    /** How many readings only words have [Combined.inWords] shows, if no dictionary says how often they're used */
    private const val IN_WORDS = 5

    /**
     * The kanji of [term]'s word that get a card, in its order: those a kanji dictionary has, and
     * the others whose [parts] are known, which get a card with just those.
     */
    fun characters(term: TermGroup, parts: KanjiParts?): List<String> {
        val inDictionaries = term.kanji.mapTo(HashSet()) { it.character }
        return term.expression.filter(Japanese::isKanji).map { it.toString() }.distinct()
            .filter { it in inDictionaries || parts?.has(it) == true }
    }

    /** What a kanji dictionary's stats say that's worth a glance, as text: strokes, grade, JLPT level, frequency, Kanken level */
    fun numbers(kanji: KanjiEntry): List<String> = stats(kanji).map { it.second }

    /** [numbers] with the stat each is ("strokes", "grade"…), so that two dictionaries' same one is seen to be */
    fun stats(kanji: KanjiEntry): List<Pair<String, String>> {
        val stats = runCatching { JSONObject(kanji.stats) }.getOrNull() ?: return emptyList()
        return listOf("strokes" to "%s strokes", "grade" to "grade %s", "jlpt" to "old JLPT %s", "freq" to "frequency %s", "漢字検定" to "Kanken %s")
            .mapNotNull { (key, format) -> stats.optString(key).takeIf { it.isNotEmpty() }?.let { key to format.format(it) } }
    }

    /**
     * A reading of a kanji as a dictionary writes it ([text]): [ON], [KUN], or [USAGE] with its
     * [share] of the words in percent. [key] makes it the same reading as another dictionary's:
     * in hiragana, without the dashes of prefixes and suffixes, and a kun reading without its
     * okurigana (そこ.なう → そこ).
     */
    data class Reading(val text: String, val kind: String, val share: Double? = null) {
        val key: String get() = Japanese.toHiragana(text.trim('-')).substringBefore('.')

        /** [share] as it's shown: "68%" */
        val shareText: String? get() = share?.let { (if (it % 1.0 == 0.0) it.toLong().toString() else it.toString()) + "%" }
    }

    /**
     * What one kanji dictionary says of a kanji, sorted out: its [meanings]; the [words] written
     * with it, which some list in place of meanings (JPDB Kanji); its [readings]; its [stats]; and
     * its labelled [notes] ("漢字分解" to "扌 員").
     */
    class Info(
        val dictionary: String,
        val meanings: List<String>,
        val words: List<String>,
        val readings: List<Reading>,
        val stats: List<Pair<String, String>>,
        val notes: List<Pair<String, String>>,
    )

    private val SHARE = Regex("^(.+?)\\((\\d+(?:\\.\\d+)?)%\\)$")

    fun info(kanji: KanjiEntry): Info {
        val meanings = ArrayList<String>()
        val words = ArrayList<String>()
        val notes = ArrayList<Pair<String, String>>()
        // A label ("漢字分解:") names the item after it
        var label: String? = null
        for (item in kanji.meanings.map { it.trim() }.filter { it.isNotEmpty() }) {
            val named = label
            when {
                named != null -> {
                    notes += named to item
                    label = null
                }
                item.endsWith(":") || item.endsWith("：") -> label = item.dropLast(1).trim()
                isWord(item, kanji.character) -> words += item
                else -> meanings += item
            }
        }
        label?.let { notes += it to "" }
        return Info(kanji.dictionary, meanings, words, readings(kanji.onyomi, ON) + readings(kanji.kunyomi, KUN), stats(kanji), notes)
    }

    /** A word written with [character] (損ねる), not a meaning: short, and kanji and kana only */
    private fun isWord(item: String, character: String): Boolean =
        character in item && item.length <= 12 && item.all { Japanese.isKanji(it) || it in '぀'..'ヿ' || it in "々〆ヶ" }

    /** The readings of a dictionary's on or kun field; if some have their share of words (そん(68%)), all are readings in words */
    private fun readings(field: String, kind: String): List<Reading> {
        val tokens = field.split(Regex("\\s+")).filter { it.isNotEmpty() }
        val usage = tokens.any { SHARE.matches(it) }
        return tokens.map { token ->
            val share = SHARE.find(token)
            if (share != null) Reading(share.groupValues[1], USAGE, share.groupValues[2].toDouble())
            else Reading(token, if (usage) USAGE else kind)
        }
    }

    /** The ways dictionaries write one reading ([texts]), and its share of the words, if one says */
    data class Readings(val texts: List<String>, val share: String?)

    /**
     * Kanji dictionaries' [infos] of one kanji as one: the [meanings] of each that has some; the
     * [on] and [kun] readings each once, with their share of the words where a dictionary says;
     * the readings only words have ([inWords]: ぞん of 大損), the commonest first; the [numbers]
     * and the [words] each once; and the [notes], without the parts ([PARTS_NOTE]) if Hiroi
     * knows what the kanji is built from or with ([knownParts]).
     */
    class Combined(
        val meanings: List<Pair<String, List<String>>>,
        val on: List<Readings>,
        val kun: List<Readings>,
        val inWords: List<Readings>,
        val numbers: List<String>,
        val words: List<String>,
        val notes: List<Pair<String, String>>,
    )

    fun combine(infos: List<Info>, character: String, knownParts: Boolean): Combined {
        val readings = infos.flatMap { it.readings }
        val usage = readings.filter { it.kind == USAGE }
        fun grouped(kind: String) = readings.filter { it.kind == kind }.groupBy { it.key }.map { (key, same) ->
            val texts = same.map { it.text }.distinct()
            // A prefix or suffix (-そこ.なう) only if no dictionary has it plain
            Readings(texts.filter { it == it.trim('-') || it.trim('-') !in texts }, usage.firstOrNull { it.key == key && it.share != null }?.shareText)
        }
        val on = grouped(ON)
        val kun = grouped(KUN)
        val known = readings.filter { it.kind != USAGE }.mapTo(HashSet()) { it.key }
        val rest = usage.filter { it.key !in known }.distinctBy { it.key }
        val inWords = when {
            on.isEmpty() && kun.isEmpty() -> rest
            rest.any { it.share != null } -> rest.filter { it.share != null }.sortedByDescending { it.share }
            else -> rest.take(IN_WORDS)
        }
        return Combined(
            meanings = infos.filter { it.meanings.isNotEmpty() }.map { it.dictionary to it.meanings },
            on = on,
            kun = kun,
            inWords = inWords.map { Readings(listOf(it.text), it.shareText) },
            numbers = infos.flatMap { it.stats }.distinctBy { it.first }.map { it.second },
            words = infos.flatMap { it.words }.filter { it != character }.distinct(),
            notes = infos.flatMap { it.notes }.filter { !(knownParts && it.first == PARTS_NOTE) }.distinct(),
        )
    }
}
