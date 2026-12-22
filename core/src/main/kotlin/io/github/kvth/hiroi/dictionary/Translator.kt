package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.japanese.Deinflection
import io.github.kvth.hiroi.japanese.Deinflector
import io.github.kvth.hiroi.japanese.Fuseji
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.japanese.Mazegaki
import io.github.kvth.hiroi.japanese.Romaji
import io.github.kvth.hiroi.japanese.TextVariants

interface DictionaryStore {
    /** Entries whose expression or reading is one of [forms]; their glossaries may be left out ([withGlossaries]). */
    fun findTerms(forms: Collection<String>): List<TermEntry>

    /**
     * [entries], in the same order, with their glossaries. The searches can leave those out
     * (empty), so that only the results that are shown read theirs: they're the big part of a
     * dictionary, and most entries a lookup finds don't make it into the results.
     */
    fun withGlossaries(entries: List<TermEntry>): List<TermEntry> = entries

    fun findTermMeta(expressions: Collection<String>): List<TermMeta>

    /**
     * The dictionaries turned on that have forms of other words among their terms
     * ([Yomitan.FormOf]): only their entries' glossaries are read to tell those apart.
     */
    fun dictionariesWithForms(): Set<String> = emptySet()

    /**
     * The dictionaries turned on whose sequence numbers don't tell words apart, all their terms
     * having the same one ([DictionaryFile.numbered]): an entry's isn't its word's.
     */
    fun unnumberedDictionaries(): Set<String> = emptySet()

    /** The term dictionaries lookups search (turned on), by title, in their order */
    fun termDictionaryTitles(): List<String> = emptyList()

    fun findKanji(character: String): List<KanjiEntry>

    /** Kanji meta bank rows (frequencies) for [character]; [TermMeta.expression] is the character. */
    fun findKanjiMeta(character: String): List<TermMeta> = emptyList()

    /** Image [path] of [dictionary], if the dictionary came with it. */
    fun findMedia(dictionary: String, path: String): DictionaryMedia? = null

    /** What the tags [names] of [dictionary] mean, from its tag bank; unknown tags are left out. */
    fun findTags(dictionary: String, names: Collection<String>): List<TagInfo> = emptyList()

    /** [dictionary]'s entries with one of [sequences] (its related terms, for "Group related terms"). */
    fun findTermsBySequence(dictionary: String, sequences: Collection<Long>): List<TermEntry> = emptyList()

    /**
     * Up to [limit] entries of the dictionaries turned on whose expression or reading starts
     * with [affix], or ends with it if [suffix]; the shortest first.
     */
    fun findTermsByAffix(affix: String, suffix: Boolean, limit: Int): List<TermEntry> = emptyList()

    /**
     * The keys (expressions and readings) of the dictionaries turned on that start with [affix],
     * or end with it if [suffix], and that [accepts], up to [limit] of each. A suffix search only searches
     * dictionaries that are ready for one ([findTermsByAffix] makes them so): it's for lookups,
     * which mustn't wait for that.
     */
    fun findKeys(affix: String, suffix: Boolean, limit: Int, accepts: (String) -> Boolean): List<String> = emptyList()

    /**
     * Up to [limit] entries of the dictionaries turned on whose expression or reading
     * [wildcard] matches ([Wildcard.matches]); the shortest first. Without text at the start
     * or the end of the pattern, every key is looked at.
     */
    fun findTermsMatching(wildcard: Wildcard, limit: Int): List<TermEntry> = emptyList()

    /**
     * Up to [limit] entries of the dictionaries turned on whose definitions have the words of
     * [query] ([Meanings.words]), the last as the start of a word too; each with how well it fits,
     * lower fitting better. Only dictionaries with definitions in Latin letters have them.
     */
    fun findTermsByMeaning(query: String, limit: Int): List<Pair<TermEntry, Int>> = emptyList()

    /** How many terms' definitions have each of [words] in the dictionaries turned on, those that any have */
    fun meaningWordCounts(words: Collection<String>): Map<String, Int> = emptyMap()

    /** Those of [forms] that are a term's expression or reading in a dictionary turned on */
    fun existingForms(forms: Collection<String>): Set<String> = emptySet()
}

/**
 * A wildcard search, as Akebi's: * (or ＊) stands for any number of characters, a run of n of
 * them for at least n - 1 (** for one or more), and ? (or ？) for exactly one, anywhere in
 * [query]: 食べ* finds the words starting with 食べ, *べる those ending in べる, *感謝* those
 * with 感謝 in them, 食?る 食べる and 食える, without deinflecting. Without [questionMarks] (text
 * from another app, which can be a question: 本当？), only asterisks are wildcards.
 */
data class Wildcard(val query: String, val questionMarks: Boolean = true) {
    private sealed interface Part
    private data class Text(val text: String) : Part
    /** Any characters, at least [min] */
    private data class Any(val min: Int) : Part
    private data object One : Part

    private val parts: List<Part> = buildList {
        var i = 0
        while (i < query.length) {
            val c = query[i]
            when {
                isStar(c) -> {
                    var n = 0
                    while (i < query.length && isStar(query[i])) { n++; i++ }
                    add(Any(n - 1))
                }
                isQuestion(c) -> { add(One); i++ }
                else -> {
                    val start = i
                    while (i < query.length && !isStar(query[i]) && !isQuestion(query[i])) i++
                    add(Text(query.substring(start, i)))
                }
            }
        }
    }

    private fun isQuestion(c: Char) = questionMarks && (c == '?' || c == '？')

    /** The text before the first wildcard, which a word has to start with; empty if the query starts with one */
    val prefix: String get() = (parts.firstOrNull() as? Text)?.text.orEmpty()

    /** The text after the last wildcard, which a word has to end with; empty if the query ends with one */
    val suffix: String get() = (parts.lastOrNull() as? Text)?.text.orEmpty()

    /** The longest text without wildcards (the first of them), which the result spans; empty if there's none */
    val literal: String get() = parts.filterIsInstance<Text>().maxByOrNull { it.text.length }?.text.orEmpty()

    /** Where [literal] starts in [query] */
    val start: Int get() = if (literal.isEmpty()) 0 else query.indexOf(literal)

    /** Words starting with [prefix] and nothing more asked for: Yomitan's own wildcard search, the dictionaries' keys in order */
    val prefixOnly: Boolean get() = parts.size == 2 && parts[0] is Text && parts[1] == Any(0)

    /** Words ending with [suffix] and nothing more asked for */
    val suffixOnly: Boolean get() = parts.size == 2 && parts[0] == Any(0) && parts[1] is Text

    private val regex: Regex by lazy {
        // A character is one code point: 𠮟 is two chars
        val char = "(?:[\\uD800-\\uDBFF][\\uDC00-\\uDFFF]|.)"
        Regex(parts.joinToString("") { part ->
            when (part) {
                is Text -> Regex.escape(part.text)
                is Any -> "$char{${part.min},}"
                One -> char
            }
        }, RegexOption.DOT_MATCHES_ALL)
    }

    /** Whether [text] (a word or its reading) is what [query] asks for */
    fun matches(text: String): Boolean = regex.matches(text)

    companion object {
        /** The wildcard search [query] asks for; null if it has no wildcard (or, without [questionMarks], no asterisk). */
        fun parse(query: String, questionMarks: Boolean = true): Wildcard? {
            val wildcard = Wildcard(query, questionMarks)
            return wildcard.takeIf { it.parts.any { p -> p !is Text } }
        }

        private fun isStar(c: Char) = c == '*' || c == '＊'
    }
}

/**
 * How results are grouped, as Yomitan's "Result grouping mode": [mode] "split" (every definition
 * on its own), "group" (term-reading pairs), "term" (by term, whatever the reading) or "merge"
 * (related terms: entries of [mainDictionary] with the same sequence number, with the
 * definitions of the [secondary] dictionaries for their headwords).
 */
data class Grouping(val mode: String = "group", val mainDictionary: String = "", val secondary: Set<String> = emptySet()) {
    companion object {
        val MODES = listOf("split", "group", "term", "merge")
    }
}

/** A result's headword; [primary]: the scanned text matched it (not only related to it, when grouping related terms). */
data class Headword(val expression: String, val reading: String, val primary: Boolean = true)

/** A definition to show: an entry with the headwords it's for, as indices into [TermGroup.headwords]. */
data class Definition(val entry: TermEntry, val headwordIndices: List<Int>)

/**
 * Sorting results by frequency: by one frequency dictionary, as Yomitan's "Frequency sorting
 * dictionary" ([ascending] for ranks); or, as the [average] of the lists of ranks in
 * [dictionaries], by the harmonic mean of each one's lowest value, as the average frequency tag
 * shows it (lower first). [kanaInWordLists]: lists of words (a kanji card's, "Words with"…)
 * count a word's ranks in kana (㋕) too, not only its spelling's.
 */
data class FrequencySort(val dictionaries: List<String>, val ascending: Boolean, val average: Boolean = false, val kanaInWordLists: Boolean = false) {
    constructor(dictionary: String, ascending: Boolean) : this(listOf(dictionary), ascending)

    /**
     * A word's number by this sorting, from its frequency [meta] for [reading] (any reading if
     * null): one list's lowest value for ranks, its highest for occurrence counts; for the
     * [average], the harmonic mean of the lowest ranks of the lists that have the word. With
     * [written], a word with kanji has only its spelling's values, not its ranks in kana
     * ([Yomitan.Frequency.inKana]: 上手い's 740㋕, how common うまい is). Null if none has it.
     */
    fun rank(meta: List<TermMeta>, reading: String?, written: Boolean = false): Int? {
        val byList = meta.filter { it.dictionary in dictionaries }.groupBy({ it.dictionary }) { m ->
            Yomitan.frequency(m, reading)?.takeUnless { written && it.inKana && m.expression.any(Japanese::isKanji) }?.value
        }
        if (average) {
            val ranks = byList.values.mapNotNull { values -> values.mapNotNull { it?.takeIf { v -> v > 0 } }.minOrNull() }
            return if (ranks.isEmpty()) null else Yomitan.harmonicMean(ranks)
        }
        val values = byList.values.flatten().filterNotNull()
        return if (ascending) values.minOrNull() else values.maxOrNull()
    }

    /** A word's place by this sorting ([rank]), the commonest lowest; null if no list has it */
    fun order(meta: List<TermMeta>, reading: String?, written: Boolean = false): Long? =
        rank(meta, reading, written)?.let { if (ascending) it.toLong() else -it.toLong() }

    companion object {
        /**
         * Whether a result found for [source] is ranked by its spelling's values only
         * ([rank]'s written): text with kanji is that spelling; text in kana is the word in kana
         * too, as common as the better of the two.
         */
        fun written(source: String): Boolean = source.any(Japanese::isKanji)
    }
}

/**
 * A result: entries from one or more dictionaries, by default sharing a headword and reading
 * ([expression], [reading]); grouped otherwise ([Grouping]), they can have several [headwords],
 * the first being [expression] and [reading]. [source] is the scanned text they matched;
 * [inflections] the transforms from the headword to [source] (empty if it matched as written);
 * [deinflected] the form that was looked up (the headword, or its reading), and [transformed]
 * [source] as it was read for that ([TextVariants]: as hiragana, iteration marks spelled out…).
 */
data class TermGroup(
    val expression: String,
    val reading: String,
    val source: String,
    val inflections: List<String>,
    val entries: List<TermEntry>,
    val meta: List<TermMeta>,
    val deinflected: String = expression,
    val transformed: String = source,
    val headwords: List<Headword> = listOf(Headword(expression, reading)),
    /** The kanji of [expression], each as the kanji dictionaries have it, in their order */
    val kanji: List<KanjiEntry> = emptyList(),
    /** The headword of the result before this one that this is another spelling of (いつ for 何時), if it is */
    val spellingOf: Headword? = null,
    /**
     * Found by meaning: its headwords' other entries, that the meaning isn't in (other
     * dictionaries, other senses), which the result shows folded under [entries] ([full]).
     */
    val more: List<TermEntry> = emptyList(),
) {
    /** The whole entry: [entries] followed by [more], as a lookup of the word would have them, for a card */
    fun full(): TermGroup = if (more.isEmpty()) this else copy(entries = entries + more, more = emptyList())

    /** The headword of [entry] in [headwords]; for one without a reading (Bunpro's ざるを得ない), its term's */
    fun headwordIndex(entry: TermEntry): Int =
        headwords.indexOfFirst { it.expression == entry.expression && it.reading == entry.reading }.takeIf { it >= 0 }
            ?: headwords.indexOfFirst { it.expression == entry.expression }.coerceAtLeast(0)

    /** [entries] with their headwords; one that's the same as another (dictionary, tags, glossary) comes once, for both. */
    val definitions: List<Definition> by lazy {
        val out = LinkedHashMap<Triple<String, String, String>, Pair<TermEntry, MutableList<Int>>>()
        for (entry in entries) {
            val definition = out.getOrPut(Triple(entry.dictionary, entry.definitionTags, entry.glossary)) { entry to mutableListOf() }
            val index = headwordIndex(entry)
            if (index !in definition.second) definition.second += index
        }
        out.values.map { (entry, indices) -> Definition(entry, indices.sorted()) }
    }
}

/** [start]..[end] is the longest matched text. */
data class LookupResult(
    val start: Int,
    val end: Int,
    val terms: List<TermGroup>,
    val kanji: List<KanjiEntry>,
    /** Headings of groups of [terms], for a search that finds them in several ways ([ResultSection]) */
    val sections: List<ResultSection> = emptyList(),
) {
    /**
     * The other forms of result [index]'s word, as spelled: its other headwords (related terms
     * grouped), and the results that are its other spellings ([TermGroup.spellingOf]), or the
     * word and its other spellings when it's one. Not its own spelling, which another reading has too.
     */
    fun otherForms(index: Int): List<String> {
        val term = terms.getOrNull(index) ?: return emptyList()
        fun word(t: TermGroup) = t.spellingOf?.let { it.expression to it.reading } ?: (t.expression to t.reading)
        val word = word(term)
        val spellings = terms.filter { word(it) == word }.map { it.expression }
        return (term.headwords.map { it.expression } + spellings).distinct() - term.expression
    }
}

/**
 * A heading ([title], none if empty) over [terms][LookupResult.terms] from [first] on, [count] of them (-1: up to the next
 * section's, or the end); [words]: what its definitions were searched for, if they were. Shown as small [tiles] that open
 * into the whole result (or search its word, on the search page), or else as results are (only the last section can be,
 * its results first in the terms). Tiles can begin with [results], those of the results listed as such (by index) that
 * are what was searched itself, which take you to their entry.
 */
data class ResultSection(
    val first: Int,
    val title: String,
    val words: List<String> = emptyList(),
    val count: Int = -1,
    val tiles: Boolean = true,
    val results: List<Int> = emptyList(),
)

/** The words with a word in them ([Translator.wordsWith]): those [starting] with it, [ending] with it, and with it [inside] */
data class WordsWith(val starting: List<Headword>, val ending: List<Headword>, val inside: List<Headword>) {
    companion object {
        /** Whether other words are searched for with [word] in them: kanji and kana, more than one kana (too many words have one) */
        fun searched(word: String): Boolean =
            word.isNotEmpty() && word.all { Japanese.isKanji(it) || Japanese.isKanaOnly(it.toString()) } &&
                (word.length > 1 || Japanese.isKanji(word[0]))
    }
}

/**
 * Yomitan-style lookup: the longest dictionary word, as written or deinflected, starting at a
 * position. [frequencySort] gives the frequency dictionary to sort by, if any.
 */
class Translator(
    private val store: DictionaryStore,
    private val frequencySort: () -> FrequencySort? = { null },
    private val grouping: () -> Grouping = { Grouping() },
    /** Each dictionary's kind, by title ([DictionaryKind]): words if it isn't there */
    private val kinds: () -> Map<String, DictionaryKind> = { emptyMap() },
    /** Lookups' options: "Part of speech filtering" and "Use deinflections" per dictionary, the scan length and the number of results */
    private val options: () -> DictionaryOptions = { DictionaryOptions() },
) {

    /**
     * [transformed]: [source] as it was read to find [form] ([TextVariants]), with [steps] changes;
     * [fit]: how well a search by meaning fits it, lower fitting better (0 for others); [fits]:
     * whether an entry of [form] is one it finds (all, if null).
     */
    private class Candidate(
        val form: String,
        val source: String,
        val conditions: Int,
        val inflections: List<String>,
        val transformed: String = source,
        val steps: Int = 0,
        val fit: Int = 0,
        val fits: ((TermEntry) -> Boolean)? = null,
    )

    /** [definitions]: read the results' glossaries (not needed for furigana, say). [until]: no word reaches past it (a selection's end). */
    fun lookUp(text: String, start: Int, definitions: Boolean = true, until: Int = text.length): LookupResult? {
        if (start !in text.indices || !TextVariants.scans(text[start]) && !Fuseji.isFuseji(text[start])) return null
        // From a Latin letter or digit (Ｔシャツ, ＣＤ, １日) or a censored character (○ね), as Yomitan's
        // popup: only with Japanese text near, and only a word
        val latin = TextVariants.isLatin(text[start]) || Fuseji.isFuseji(text[start])
        // As many characters as Yomitan's "Text scan length" says
        val length = options().scanLength
        if (latin && text.substring(start, minOf(text.length, start + length)).none(Japanese::isJapanese)) return null
        var end = start
        while (end < minOf(until, text.length) && end - start < length && (TextVariants.scans(text[end]) || Fuseji.isFuseji(text[end]))) end++

        // Longest source first; within one, as written before its variants, deinflected after both.
        val candidates = mutableListOf<Candidate>()
        for (length in end - start downTo 1) {
            val source = text.substring(start, start + length)
            for (variant in TextVariants.of(source)) {
                Deinflector.deinflect(variant.text).mapTo(candidates) { Candidate(it.text, source, it.conditions, it.inflections, variant.text, variant.steps) }
            }
        }

        candidates += censored(text.substring(start, end))

        val terms = match(candidates, definitions) { longest -> mixed(text.substring(start, end), longest) }
        if (latin && terms.isEmpty()) return null

        val kanji = if (!Japanese.isKanji(text[start])) emptyList() else kanjiEntries(text[start].toString())
        val matched = terms.firstOrNull()?.source?.length ?: 1
        return LookupResult(start, start + matched, terms, kanji)
    }

    /** [character] in the kanji dictionaries, with its frequencies */
    private fun kanjiEntries(character: String): List<KanjiEntry> {
        val frequencies = store.findKanjiMeta(character).mapNotNull { m -> Yomitan.frequency(m, null)?.let { m.dictionary to it } }
        return store.findKanji(character).map { it.copy(frequencies = frequencies) }
    }

    /** Kanji [character] alone: what the kanji dictionaries have for it, no words (a kanji's part, or one built with it) */
    fun lookUpKanji(character: String): LookupResult = LookupResult(0, character.length, emptyList(), kanjiEntries(character))

    /**
     * The results for [candidates], the best first: the entries of their forms that their
     * conjugation fits. An entry that's a form of another word ([Yomitan.FormOf]: 痛く of 痛い,
     * "adverbial") finds that word, its rules added to the inflections, as Yomitan's
     * "Use deinflections"; after all the others, as Yomitan has them.
     */
    private fun match(candidates: List<Candidate>, definitions: Boolean = true, more: ((longest: Int) -> List<Candidate>)? = null): List<TermGroup> {
        val options = options()
        val matched = LinkedHashMap<TermEntry, Candidate>()
        val viaForms = ArrayList<Candidate>()
        match(candidates, options, matched, viaForms)
        // More candidates, if the longest text these matched calls for them
        val extra = more?.invoke(matched.values.maxOfOrNull { it.source.length } ?: 0).orEmpty()
        if (extra.isNotEmpty()) match(extra, options, matched, viaForms)
        if (viaForms.isNotEmpty()) match(viaForms, options, matched, null)
        return results(matched, (candidates + extra + viaForms).withIndex().associate { (i, c) -> c to i }, definitions, otherSpellings = definitions)
    }

    /**
     * Candidates for the words [text] starts with that have censored characters in it ([Fuseji]):
     * the dictionaries' keys it (or a dictionary form of it) can be with them as any character,
     * searched for by the text before them, or after them if they come first (only if suffix
     * search is ready). After the others of the same length ([Candidate.steps]).
     */
    private fun censored(text: String): List<Candidate> {
        if (text.none(Fuseji::isFuseji)) return emptyList()
        class Pattern(val source: String, val form: Deinflection, val variant: String)
        val patterns = ArrayList<Pattern>()
        for (length in text.length downTo 2) {
            val source = text.substring(0, length)
            for (variant in listOf(source, Japanese.toHiragana(source)).distinct()) {
                for (form in Deinflector.deinflect(variant)) if (Fuseji.isCensored(form.text)) patterns += Pattern(source, form, variant)
            }
        }
        val out = ArrayList<Candidate>()
        for ((affix, group) in patterns.groupBy { p ->
            val prefix = p.form.text.takeWhile { !Fuseji.isFuseji(it) }
            if (prefix.isNotEmpty()) prefix to false else p.form.text.takeLastWhile { !Fuseji.isFuseji(it) } to true
        }) {
            val keys = store.findKeys(affix.first, affix.second, MAX_KEYS) { key -> group.any { Fuseji.matches(it.form.text, key) } }
            for (p in group) for (key in keys) {
                if (Fuseji.matches(p.form.text, key)) out += Candidate(key, p.source, p.form.conditions, p.form.inflections, p.variant, CHANGED_SPELLING)
            }
        }
        return out
    }

    /**
     * Candidates for the words [text] starts with that it writes with some kanji in kana
     * ([Mazegaki]: 改ざん, ぼう大), if the [longest] text other candidates matched doesn't go past its
     * first run of kanji or of kana (two or more): the spellings starting with its kanji, or the
     * readings starting with its kana, whose entries it fits. After the others of the same length.
     */
    private fun mixed(text: String, longest: Int): List<Candidate> {
        if (text.isEmpty()) return emptyList()
        val kanaFirst = Mazegaki.isKana(text[0])
        val lead = text.takeWhile { Mazegaki.isKana(it) == kanaFirst && (kanaFirst || Japanese.isKanji(it)) }
        if (longest > lead.length || lead.length == text.length || kanaFirst && lead.length < 2) return emptyList()
        // A particle after a kanji is no kana for another (本を, 日に): the lookup found the word
        if (!kanaFirst && text[lead.length] in PARTICLES) return emptyList()
        class Form(val source: String, val form: Deinflection)
        val forms = ArrayList<Form>()
        for (length in text.length downTo lead.length + 1) {
            val source = text.substring(0, length)
            for (form in Deinflector.deinflect(source)) {
                val f = form.text
                if (f.startsWith(lead) && f.any(Japanese::isKanji) && f.any(Mazegaki::isKana)) forms += Form(source, form)
            }
        }
        if (forms.isEmpty()) return emptyList()
        // A spelling has a kanji for each of the text's kana it doesn't have, so it's shorter; a reading longer
        fun fits(key: String, form: String) = if (kanaFirst) {
            key.length > form.length && key.length <= form.length + MAX_READING * form.count(Japanese::isKanji)
        } else {
            key.length < form.length && key.any(Japanese::isKanji)
        }
        val keys = store.findKeys(if (kanaFirst) Japanese.toHiragana(lead) else lead, false, MAX_KEYS) { key -> forms.any { fits(key, it.form.text) } }
        return forms.flatMap { f ->
            keys.filter { fits(it, f.form.text) }.map { key ->
                Candidate(key, f.source, f.form.conditions, f.form.inflections, f.form.text, CHANGED_SPELLING, fits = { Mazegaki.matches(f.form.text, it.expression, it.reading) })
            }
        }
    }

    /**
     * Puts each entry of [candidates]' forms that the candidate's conjugation fits into [matched],
     * with the first (best) candidate that found it (any, if its dictionary takes any part of
     * speech). Entries that are forms of other words go in with their other definitions only, if
     * they have any; the words they're forms of go to [viaForms] as candidates (unless null).
     */
    private fun match(candidates: List<Candidate>, options: DictionaryOptions, matched: MutableMap<TermEntry, Candidate>, viaForms: MutableList<Candidate>?) {
        val byForm = HashMap<String, MutableList<TermEntry>>()
        val found = store.findTerms(candidates.mapTo(LinkedHashSet()) { it.form })
        val forms = forms(found)
        for (entry in found) {
            byForm.getOrPut(entry.expression) { mutableListOf() } += entry
            if (entry.reading != entry.expression) byForm.getOrPut(entry.reading) { mutableListOf() } += entry
        }
        for (candidate in candidates) {
            for (entry in byForm[candidate.form].orEmpty()) {
                if (candidate.fits?.invoke(entry) == false) continue
                if (entry.dictionary !in options.partsOfSpeechFilterOff && !Deinflector.accepts(candidate.conditions, entry.rules, entry.expression, entry.reading, "${entry.termTags} ${entry.definitionTags}")) continue
                val split = forms[entry]
                if (split == null) {
                    matched.putIfAbsent(entry, candidate)
                    continue
                }
                split.rest?.let { matched.putIfAbsent(entry.copy(glossary = it), candidate) }
                if (viaForms == null || entry.dictionary in options.deinflectionsOff) continue
                for (form in split.forms) viaForms += Candidate(form.term, candidate.source, formConditions(candidate.form, form.term), candidate.inflections + form.rules, candidate.transformed, candidate.steps)
            }
        }
    }

    /**
     * What the word [term] that a dictionary says [text] is a form of must be: what the
     * deinflector takes [text] back to it as, so that only that word fits, not every word read the
     * same (Wiktionary's して is a form of する, not of 刷る, a godan verb). Any word if the rules
     * don't take [text] back to [term] (国 for 國), as Yomitan lets any word fit.
     */
    private fun formConditions(text: String, term: String): Int =
        Deinflector.deinflect(text).filter { it.text == term }.fold(0) { conditions, d -> if (d.conditions == 0) return 0 else conditions or d.conditions }

    /**
     * Of [entries], those of dictionaries with forms of other words ([DictionaryStore.dictionariesWithForms]),
     * their glossaries read and split ([Yomitan.forms]).
     */
    private fun forms(entries: Collection<TermEntry>): Map<TermEntry, Yomitan.Forms> {
        val dictionaries = store.dictionariesWithForms()
        if (dictionaries.isEmpty()) return emptyMap()
        val some = entries.filter { it.dictionary in dictionaries }.distinct()
        if (some.isEmpty()) return emptyMap()
        return some.zip(store.withGlossaries(some)).associate { (entry, full) -> entry to Yomitan.forms(full.glossary) }
    }

    /**
     * [matched] without the forms of other words: an entry that's only such forms is left out,
     * one with other definitions too keeps those. (Lookups ([match]) have done this already.)
     */
    private fun withoutForms(matched: Map<TermEntry, Candidate>): Map<TermEntry, Candidate> {
        val forms = forms(matched.keys.filter { it.glossary.isEmpty() })
        if (forms.isEmpty()) return matched
        val out = LinkedHashMap<TermEntry, Candidate>()
        for ((entry, candidate) in matched) {
            val split = forms[entry]
            if (split == null) out[entry] = candidate else split.rest?.let { out.putIfAbsent(entry.copy(glossary = it), candidate) }
        }
        return out
    }

    /** A section of [lookUpLatin]'s result, and the words its definitions were searched for if they were */
    private class Section(val title: String, val terms: List<TermGroup>, val words: List<String> = emptyList())

    /** What [lookUpLatin]'s sections are called: the romaji read as kana, by meaning, a spelling meant instead */
    class SectionTitles(val japanese: (kana: String) -> String, val meaning: String, val didYouMean: (spelling: String) -> String)

    /**
     * A search of text in Latin letters, in sections as Akebi's: the word [kana] is all of, if it's
     * the text typed as romaji; the words of [query]'s meaning; and if neither finds anything, the
     * words of spellings one edit away ([correctMeaning]) and, if [correctRomaji], of romaji one
     * edit away ([romajiCorrections]), the romaji first if the text reads as kana. Failing all that,
     * the words [kana] starts with. The result spans [query].
     */
    fun lookUpLatin(query: String, kana: String?, correctRomaji: Boolean, titles: SectionTitles): LookupResult {
        val sections = ArrayList<Section>()
        var partial = emptyList<TermGroup>()
        var japanese: Section? = null
        if (kana != null) {
            val found = lookUp(kana, 0)?.terms.orEmpty()
            val whole = found.filter { it.source.length == kana.length }
            if (whole.isNotEmpty()) japanese = Section(titles.japanese(kana), whole.take(MAX_SECTION)) else partial = found
        }
        val meaning = lookUpMeaning(query).terms.takeIf { it.isNotEmpty() }?.let { Section(titles.meaning, it, Meanings.words(query)) }
        // Japanese first if it's a common word (taberu, neko), else what the meaning finds (house, not 法施)
        sections += listOfNotNull(japanese, meaning).sortedBy { if (it === japanese && common(it.terms)) 0 else if (it === meaning) 1 else 2 }
        if (sections.isEmpty()) {
            val byMeaning = correctMeaning(query)?.let { spelling ->
                lookUpMeaning(spelling).terms.takeIf { it.isNotEmpty() }?.let { Section(titles.didYouMean(spelling), it.take(MAX_SECTION), Meanings.words(spelling)) }
            }
            val byRomaji = if (!correctRomaji) null else lookUpForms(romajiCorrections(query), query).takeIf { it.isNotEmpty() }?.let {
                Section(titles.didYouMean(it.first().reading), it.take(MAX_SECTION))
            }
            // The same for what it might have been meant as: tbaemono as 食べ物, but hosue as house, not ホセ
            sections += listOfNotNull(byRomaji, byMeaning).sortedBy { if (it === byRomaji && (kana != null && common(it.terms) || byMeaning == null)) 0 else if (it === byMeaning) 1 else 2 }
        }
        if (sections.isEmpty() && partial.isNotEmpty()) sections += Section(titles.japanese(kana!!), partial)
        val terms = ArrayList<TermGroup>()
        val headings = ArrayList<ResultSection>()
        for (section in sections) {
            headings += ResultSection(terms.size, section.title, section.words)
            terms += section.terms
        }
        return LookupResult(0, query.length, terms, emptyList(), headings)
    }

    /**
     * [expression] read [reading] (any reading if null) alone, as a link to one word asks for: a
     * lookup of it, without the other words it finds (other readings, shorter words); all of
     * them if none is that word (a link to a word the dictionaries have no more).
     */
    fun lookUpWord(expression: String, reading: String?): LookupResult? {
        val found = lookUp(expression, 0) ?: return null
        val wanted = reading?.let(Japanese::toHiragana)
        val exact = found.terms.filter { term ->
            term.headwords.any { it.expression == expression && (wanted == null || Japanese.toHiragana(it.reading) == wanted) }
        }
        return if (exact.isEmpty()) found else found.copy(terms = exact)
    }

    /**
     * A lookup of [text] from [start] for the search page, as Akebi's search: if the text from
     * there is a short word or the start of one ([completes]), the words it's the start of come
     * first as tiles under [title] (up to [MAX_COMPLETIONS] of them, the commonest first, without
     * the results' own: by the frequency list results are sorted by, else by the dictionaries'
     * scores and how much they say), then the results as usual. The tiles begin with the results
     * that are all of the text from there ([ResultSection.results]), so the words typed show
     * among them, not only below. The results are first in the result's terms, so what takes the
     * first result (the history, auto-played audio) takes theirs. [title] is told whether there
     * are such results.
     */
    fun lookUpCompleting(text: String, start: Int, title: (typed: String, itself: Boolean) -> String): LookupResult? {
        val found = lookUp(text, start)
        val typed = text.substring(start)
        if (!completes(typed)) return found
        val shown = found?.terms.orEmpty().mapTo(HashSet()) { it.expression to it.reading }
        // The commonest by the frequency list results are sorted by, else by the dictionaries' scores (★), then the
        // one with the most to say (十分 before 十一, both ★ in JMdict), then the shortest
        val completions = lookUpWildcard(typed, suffix = false).terms
            .filter { (it.expression to it.reading) !in shown && it.expression != typed && it.reading != typed }
            .sortedWith(commonestFirst())
            .take(MAX_COMPLETIONS)
        if (completions.isEmpty()) return found
        val base = found ?: LookupResult(start, text.length, emptyList(), emptyList())
        val itself = base.terms.indices.filter { base.terms[it].source == typed }
        return base.copy(
            terms = base.terms + completions,
            sections = listOf(
                ResultSection(base.terms.size, title(typed, itself.isNotEmpty()), count = completions.size, results = itself),
                ResultSection(0, "", count = base.terms.size, tiles = false),
            ),
        )
    }

    /**
     * Words the commonest first: by frequency as results are sorted (by their spellings' ranks,
     * not in kana, unless [FrequencySort.kanaInWordLists]), else by the dictionaries' scores (★),
     * then the one with the most to say (十分 before 十一, both ★ in JMdict), then the shortest
     */
    private fun commonestFirst(): Comparator<TermGroup> {
        val sort = frequencySort()
        val written = sort?.kanaInWordLists != true
        return compareBy<TermGroup> { frequencyOrder(it, sort, written) }.thenByDescending { t -> t.entries.maxOf { it.score } }
            .thenByDescending { t -> t.entries.sumOf { it.glossary.length } }.thenBy { it.expression.length }
    }

    /**
     * The other words with [word] in them, as written (by reading, する would have 鋭い), for a result's "Words with" row:
     * those that start with it, end with it and have it inside (neither at the start nor the end),
     * up to [limit] each (one more if there are more), the commonest first ([commonestFirst]) of
     * those a wildcard search finds; each word once, in the first of these it's in. None for a
     * word of one kana, which too many words have ([WordsWith.searched]).
     */
    fun wordsWith(word: String, limit: Int): WordsWith {
        if (!WordsWith.searched(word)) return WordsWith(emptyList(), emptyList(), emptyList())
        val seen = HashSet<String>()
        fun words(terms: List<TermGroup>, fits: (String) -> Boolean): List<Headword> = terms
            .filter { t -> t.expression != word && fits(t.expression) }
            .sortedWith(commonestFirst())
            .filter { it.expression !in seen }
            .distinctBy { it.expression }
            .take(limit + 1)
            .onEach { seen += it.expression }
            .map { Headword(it.expression, it.reading) }
        val starting = words(lookUpWildcard(word, suffix = false).terms) { it.startsWith(word) }
        val ending = words(lookUpWildcard(word, suffix = true).terms) { it.endsWith(word) }
        val inside = words(lookUpWildcard(Wildcard("**$word**")).terms) { it.indexOf(word, 1).let { i -> i > 0 && i + word.length < it.length } }
        return WordsWith(starting, ending, inside)
    }

    /**
     * Whether [typed] is what a word may be the start of: kanji and kana, not too long (a
     * sentence is no word's start), and more than one kana (too many words start with one).
     */
    private fun completes(typed: String): Boolean = typed.length <= MAX_COMPLETED && WordsWith.searched(typed)

    /**
     * Common words written with [kanji], for a kanji's row on the kanji page: those it starts or
     * ends, the commonest first ([commonestFirst]) of those a wildcard search finds, [limit] at
     * most, each word once; not [kanji] itself. Words that only have it in the middle aren't
     * searched for (the dictionaries' keys are found by their start or end).
     */
    fun commonWordsWith(kanji: String, limit: Int): List<Headword> =
        (lookUpWildcard(kanji, suffix = false).terms + lookUpWildcard(kanji, suffix = true).terms)
            .filter { it.expression != kanji && kanji in it.expression }
            .sortedWith(commonestFirst())
            .distinctBy { it.expression }
            .take(limit)
            .map { Headword(it.expression, it.reading) }

    /**
     * [words] the commonest first, as results are sorted (by one frequency list or the lists'
     * average), whichever reading of a word ranks best, by their spellings' ranks (not in kana,
     * unless [FrequencySort.kanaInWordLists]); those no list ranks after them, as they were. As
     * they are without a frequency list.
     */
    fun commonestFirst(words: List<String>): List<String> {
        if (words.size < 2) return words
        val sort = frequencySort() ?: return words
        val order = store.findTermMeta(words.toSet()).groupBy { it.expression }
            .mapNotNull { (word, meta) -> sort.order(meta, null, written = !sort.kanaInWordLists)?.let { word to it } }.toMap()
        if (order.isEmpty()) return words
        return words.sortedBy { order[it] ?: Long.MAX_VALUE }
    }

    /**
     * Whether the first of [terms] is a common word, as the frequency dictionary results are
     * sorted by ranks it ([COMMON_RANK]); without one (or with occurrence counts) it counts as one.
     */
    private fun common(terms: List<TermGroup>): Boolean {
        val sort = frequencySort() ?: return true
        if (!sort.ascending) return true
        return frequencyOrder(terms.first(), sort, FrequencySort.written(terms.first().source)) <= COMMON_RANK
    }

    /**
     * [query] with each of its words ([Meanings.words]) that no definition has spelled as the
     * most common spelling one edit away that some have (wter → water); null if none is changed.
     */
    fun correctMeaning(query: String): String? {
        val words = Meanings.words(query)
        if (words.isEmpty()) return null
        val known = store.meaningWordCounts(words)
        var changed = false
        val corrected = words.map { word ->
            if (word in known || word.length < SHORTEST_CORRECTED) word
            else store.meaningWordCounts(Spelling.edits(word)).maxByOrNull { it.value }?.key?.also { changed = true } ?: word
        }
        return if (changed) corrected.joinToString(" ") else null
    }

    /**
     * The kana of the romaji one edit away from [romaji] (tbaeru → たべる) that are a word, or
     * a conjugation of one, in a dictionary: hiragana, and katakana for words written in it.
     */
    fun romajiCorrections(romaji: String): List<String> {
        val word = romaji.lowercase()
        if (word.length < SHORTEST_CORRECTED || word.any { it !in 'a'..'z' }) return emptyList()
        val kana = Spelling.edits(word).map(Romaji::toKana).filter { k -> k.isNotEmpty() && k.none { it in 'a'..'z' } }
            .flatMap { listOf(it, Japanese.toKatakana(it)) }.distinct()
        val forms = kana.associateWith { k -> Deinflector.deinflect(k).map { it.text } }
        val existing = store.existingForms(forms.values.flatten().toSet())
        return kana.filter { k -> forms.getValue(k).any { it in existing } }
    }

    /** The words [forms] are, or conjugations of, sorted as other results; [source] is what was searched */
    private fun lookUpForms(forms: List<String>, source: String): List<TermGroup> {
        if (forms.isEmpty()) return emptyList()
        return match(forms.flatMap { form -> Deinflector.deinflect(form).map { Candidate(it.text, source, it.conditions, it.inflections) } })
    }

    /**
     * A wildcard search ([Wildcard]): the words starting with [affix], or ending with it if
     * [suffix], as written (not deinflected), the shortest first, then sorted as other results.
     * The result spans [affix].
     */
    fun lookUpWildcard(affix: String, suffix: Boolean): LookupResult {
        fun matches(form: String) = if (suffix) form.endsWith(affix) else form.startsWith(affix)
        val matched = LinkedHashMap<TermEntry, Candidate>()
        val candidates = LinkedHashMap<String, Candidate>()
        for (entry in store.findTermsByAffix(affix, suffix, MAX_WILDCARD_ENTRIES)) {
            val form = if (matches(entry.expression)) entry.expression else entry.reading
            matched[entry] = candidates.getOrPut(form) { Candidate(form, affix, 0, emptyList()) }
        }
        val terms = results(matched, candidates.values.withIndex().associate { (i, c) -> c to i }, shortestFirst = true)
        return LookupResult(0, affix.length, terms, emptyList())
    }

    /**
     * A wildcard search ([Wildcard]): the words, or their readings, the pattern matches, as
     * written (not deinflected), the shortest first, then sorted as other results. The result
     * spans the pattern's [Wildcard.literal], which the results' source is.
     */
    fun lookUpWildcard(wildcard: Wildcard): LookupResult {
        if (wildcard.prefixOnly) return lookUpWildcard(wildcard.prefix, suffix = false)
        if (wildcard.suffixOnly) return lookUpWildcard(wildcard.suffix, suffix = true)
        val literal = wildcard.literal
        val matched = LinkedHashMap<TermEntry, Candidate>()
        val candidates = LinkedHashMap<String, Candidate>()
        for (entry in store.findTermsMatching(wildcard, MAX_WILDCARD_ENTRIES)) {
            val form = if (wildcard.matches(entry.expression)) entry.expression else entry.reading
            matched[entry] = candidates.getOrPut(form) { Candidate(form, literal, 0, emptyList()) }
        }
        val terms = results(matched, candidates.values.withIndex().associate { (i, c) -> c to i }, shortestFirst = true)
        return LookupResult(0, literal.length, terms, emptyList())
    }

    /**
     * A search by meaning: the words whose definitions have the words of [query] (English,
     * German…), those whose definition is more nearly just those words first, then sorted as
     * other results. The result spans [query].
     */
    fun lookUpMeaning(query: String): LookupResult {
        val matched = LinkedHashMap<TermEntry, Candidate>()
        for ((entry, fit) in store.findTermsByMeaning(query, MAX_MEANING_ENTRIES)) {
            matched[entry] = Candidate(entry.expression, query, 0, emptyList(), fit = fit)
        }
        val rank = matched.values.sortedBy { it.fit }.withIndex().associate { (i, c) -> c to i }
        return LookupResult(0, query.length, results(matched, rank, more = true), emptyList())
    }

    /**
     * The results for the [matched] entries, each with the candidate that found it; [rank]: the
     * candidates' order, best first. [definitions]: with their glossaries; [more]: with their
     * headwords' other entries too ([TermGroup.more]); [otherSpellings]: with the words' spellings
     * the text didn't match ([withOtherSpellings]).
     */
    private fun results(
        found: Map<TermEntry, Candidate>,
        rank: Map<Candidate, Int>,
        definitions: Boolean = true,
        more: Boolean = false,
        shortestFirst: Boolean = false,
        otherSpellings: Boolean = false,
    ): List<TermGroup> {
        val matched = withoutNames(withoutForms(found))
        val groups = group(matched.keys, grouping())
        val expressions = groups.flatMapTo(HashSet()) { entries -> entries.map { it.expression } }
        val meta = if (expressions.isEmpty()) emptyList() else store.findTermMeta(expressions)
        val sort = frequencySort()
        val sorted = groups.mapNotNull { entries ->
            // The best candidate of the entries the text matched (related ones it didn't)
            val candidate = entries.mapNotNull { matched[it] }.minByOrNull { rank.getValue(it) } ?: return@mapNotNull null
            val headwords = withReadings(foldedKanaReadings(entries.map { Headword(it.expression, it.reading, it in matched) }
                .groupBy { it.expression to it.reading }
                .map { (_, same) -> same.firstOrNull { it.primary } ?: same.first() }, entries), entries)
                .sortedBy { !it.primary }
            val first = headwords.first()
            val names = headwords.mapTo(HashSet()) { it.expression }
            val term = TermGroup(
                expression = first.expression,
                reading = first.reading,
                source = candidate.source,
                inflections = candidate.inflections,
                entries = entries.sortedWith(compareBy<TermEntry> { it.priority }.thenByDescending { it.score }),
                meta = meta.filter { it.expression in names }.sortedBy { it.priority },
                deinflected = candidate.form,
                transformed = candidate.transformed,
                headwords = headwords,
            )
            // Found by meaning, any spelling is as good (食べる and 喰べる)
            val exact = candidate.fit > 0 || candidate.form == first.expression
            Sortable(term, candidate.steps, exact, frequencyOrder(term, sort, FrequencySort.written(term.source)), agreed(entries, matched, candidate.fit), candidate.form.codePointCount(0, candidate.form.length))
        }.sortedWith(if (shortestFirst) SHORTEST_FIRST else ORDER)
        val words = sorted.map { it.term }
        val shown = spellingsAfterWords(if (otherSpellings) withOtherSpellings(words) else words).let { terms ->
            // As many words as there can be results, each with its spellings
            var count = 0
            terms.takeWhile { it.spellingOf != null || ++count <= options().maxResults }
        }
        if (!definitions) return shown
        val others = if (more) otherEntries(shown) else emptyList()
        val entries = (shown.flatMapTo(LinkedHashSet()) { it.entries } + others.flatten()).toList()
        // Related entries (grouped by sequence) can be forms of other words too: only their other definitions show.
        val withForms = store.dictionariesWithForms()
        val full = entries.zip(store.withGlossaries(entries)).associate { (entry, read) ->
            entry to (if (read.dictionary in withForms) Yomitan.forms(read.glossary).rest?.let { read.copy(glossary = it) } else read)
        }
        val kanji = HashMap<Char, List<KanjiEntry>>()
        fun kanjiOf(word: String) = word.filter(Japanese::isKanji).toSet().flatMap { c ->
            kanji.getOrPut(c) {
                val frequencies = store.findKanjiMeta(c.toString()).mapNotNull { m -> Yomitan.frequency(m, null)?.let { m.dictionary to it } }
                store.findKanji(c.toString()).map { it.copy(frequencies = frequencies) }
            }
        }
        return shown.withIndex().mapNotNull { (i, term) ->
            val read = term.entries.mapNotNull { full[it] }
            val folded = others.getOrNull(i).orEmpty().mapNotNull { full[it] }
            if (read.isEmpty()) null else term.copy(entries = read, kanji = kanjiOf(term.expression), more = folded)
        }
    }

    /**
     * For each of [terms] (found by meaning), the entries of its headwords that it doesn't have:
     * those of other dictionaries, and other senses, sorted as its own. Not those of names and
     * encyclopedias ([DictionaryKind.onlyWithoutWords]), as a lookup of the word leaves them out.
     */
    private fun otherEntries(terms: List<TermGroup>): List<List<TermEntry>> {
        if (terms.isEmpty()) return emptyList()
        val kinds = kinds()
        val found = store.findTerms(terms.flatMapTo(LinkedHashSet()) { term -> term.headwords.map { it.expression } })
            .filter { kinds[it.dictionary]?.onlyWithoutWords != true }
        return terms.map { term ->
            val headwords = term.headwords.mapTo(HashSet()) { it.expression to it.reading }
            // Those without a reading for a term it has one reading of
            val oneReading = term.headwords.groupBy { it.expression }.filterValues { it.size == 1 }.keys
            val have = term.entries.toHashSet()
            found.filter { ((it.expression to it.reading) in headwords || withoutReading(it) && it.expression in oneReading) && it !in have }.distinct()
                .sortedWith(compareBy<TermEntry> { it.priority }.thenByDescending { it.score })
        }
    }

    /**
     * [matched] without the entries of names and encyclopedias ([DictionaryKind.onlyWithoutWords])
     * for text a word of another dictionary matches as much of: 春 is a word, not the name Haru,
     * but 田中 is a name if no word is 田中.
     */
    private fun withoutNames(matched: Map<TermEntry, Candidate>): Map<TermEntry, Candidate> {
        val kinds = kinds()
        fun named(entry: TermEntry) = kinds[entry.dictionary]?.onlyWithoutWords == true
        if (matched.keys.none(::named)) return matched
        val longestWord = matched.filterKeys { !named(it) }.values.maxOfOrNull { it.source.length } ?: return matched
        return matched.filter { (entry, candidate) -> !named(entry) || candidate.source.length > longestWord }
    }

    /**
     * [terms] with each one that's another spelling of an earlier one ([spellingsDictionary]'s entries
     * of the same sequence, read the same: 何時 of いつ, 逼る of 迫る) moved to follow it, marked as such
     * ([TermGroup.spellingOf]), in their order. Among homophones they'd be hard to find.
     */
    private fun spellingsAfterWords(terms: List<TermGroup>): List<TermGroup> {
        val dictionary = spellingsDictionary() ?: return terms
        fun keys(term: TermGroup) = term.entries.filter { it.dictionary == dictionary && it.sequence >= 0 }.mapTo(HashSet()) { it.sequence to Japanese.toHiragana(it.reading) }
        val words = ArrayList<Pair<TermGroup, MutableList<TermGroup>>>()
        val wordOf = HashMap<Pair<Long, String>, Int>()
        for (term in terms) {
            val keys = keys(term)
            val word = keys.firstNotNullOfOrNull { wordOf[it] }
            if (word != null) {
                val (main, spellings) = words[word]
                spellings += term.copy(spellingOf = Headword(main.expression, main.reading))
                continue
            }
            for (key in keys) wordOf.putIfAbsent(key, words.size)
            words += term to mutableListOf()
        }
        return words.flatMap { (word, spellings) -> listOf(word) + spellings }
    }

    /**
     * The dictionary whose sequences tell a word's spellings ([withOtherSpellings], [spellingsAfterWords]):
     * the main dictionary ([Grouping.mainDictionary]) if one is set, else the first word dictionary
     * that numbers its entries, Jitendex's or JMdict's, whose sequence is a word's entry, the forms its
     * forms table lists. Only its: 漢検漢字辞典 gives 撒く, 巻く, 蒔く… one sequence as homophones, which
     * aren't spellings of one word, and 和独辞典 numbers all its terms 0 ([DictionaryStore.unnumberedDictionaries]).
     */
    private fun spellingsDictionary(): String? {
        val titles = store.termDictionaryTitles()
        val unnumbered = store.unnumberedDictionaries()
        val main = grouping().mainDictionary
        if (main in titles && main !in unnumbered) return main
        val kinds = kinds()
        return titles.firstOrNull { it !in unnumbered && (kinds[it] ?: DictionaryKind.WORDS) == DictionaryKind.WORDS }
    }

    /**
     * [words] followed by the other spellings of those that can show that the text didn't match
     * (足が付く of 足がつく, 逼る of 迫る): [spellingsDictionary]'s entries of the same sequence, read the
     * same, as it lists them, each spelling's entries in all dictionaries, as found the way its word
     * was. [spellingsAfterWords] puts them after their words. Not when grouping related terms, which
     * makes them the results' headwords.
     */
    private fun withOtherSpellings(words: List<TermGroup>): List<TermGroup> {
        val grouping = grouping()
        if (grouping.mode == "merge" || words.isEmpty()) return words
        val dictionary = spellingsDictionary() ?: return words
        fun key(expression: String, reading: String) = expression to Japanese.toHiragana(reading)
        val shown = words.take(options().maxResults)
        // Each word by its entries' sequence and reading, the first word for each
        val wordOf = HashMap<Pair<Long, String>, TermGroup>()
        for (word in shown) for (entry in word.entries) {
            if (entry.dictionary == dictionary && entry.sequence >= 0) wordOf.putIfAbsent(entry.sequence to Japanese.toHiragana(entry.reading), word)
        }
        if (wordOf.isEmpty()) return words
        // The results' headwords, and their entries (one without a reading isn't a spelling of its own)
        val have = words.flatMapTo(HashSet()) { word -> word.headwords.map { key(it.expression, it.reading) } + word.entries.map { key(it.expression, it.reading) } }
        val spellingOf = LinkedHashMap<Pair<String, String>, TermGroup>()
        for (entry in store.findTermsBySequence(dictionary, wordOf.keys.mapTo(HashSet()) { it.first })) {
            val word = wordOf[entry.sequence to Japanese.toHiragana(entry.reading)] ?: continue
            val spelling = key(entry.expression, entry.reading)
            if (spelling !in have) spellingOf.putIfAbsent(spelling, word)
        }
        if (spellingOf.isEmpty()) return words
        val kinds = kinds()
        val entries = store.findTerms(spellingOf.keys.mapTo(HashSet()) { it.first })
            .filter { key(it.expression, it.reading) in spellingOf && kinds[it.dictionary]?.onlyWithoutWords != true }
        if (entries.isEmpty()) return words
        val meta = store.findTermMeta(entries.mapTo(HashSet()) { it.expression })
        // Not one of another dictionary's entries alone (without grouping), which wouldn't be a spelling of the word
        val spellings = group(entries, grouping).filter { group ->
            group.any { it.dictionary == dictionary && wordOf.containsKey(it.sequence to Japanese.toHiragana(it.reading)) }
        }.map { group ->
            val first = group.first()
            val word = spellingOf.getValue(key(first.expression, first.reading))
            val names = group.mapTo(HashSet()) { it.expression }
            TermGroup(
                expression = first.expression,
                reading = first.reading,
                source = word.source,
                inflections = word.inflections,
                entries = group.sortedWith(compareBy<TermEntry> { it.priority }.thenByDescending { it.score }),
                meta = meta.filter { it.expression in names }.sortedBy { it.priority },
                deinflected = word.deinflected,
                transformed = word.transformed,
            )
        }
        // In the order of their words, and of the spellings in the dictionary
        val order = spellingOf.keys.withIndex().associate { (i, key) -> key to i }
        return words + spellings.sortedBy { order.getValue(key(it.expression, it.reading)) }
    }

    /**
     * How well a result found by meaning fits, [best] being its best fitting entry's fit: better
     * for every other dictionary that defines it about as well (食べる, "to eat" in three of them),
     * as much as a word less in its gloss each, up to [MOST_AGREEING]. 0 for other results.
     */
    private fun agreed(entries: List<TermEntry>, matched: Map<TermEntry, Candidate>, best: Int): Int {
        if (best <= 0) return 0
        val fit = lenient(best)
        val agreeing = entries.mapNotNull { e -> matched[e]?.takeIf { it.fit > 0 && lenient(it.fit) <= fit + AGREEING_FIT }?.let { e.dictionary } }.distinct().size
        return fit - minOf(agreeing - 1, MOST_AGREEING) * AGREEING_WORTH
    }

    /** A fit with a gloss of one word as good as one of two: "eat" as "to eat" */
    private fun lenient(fit: Int): Int = (fit and 0xff.inv()) or (maxOf((fit shr 4) and 0xf, 2) shl 4) or (fit and 0xf)

    /** The matched [entries] in groups, one per result, as Yomitan's result grouping mode groups them. */
    private fun group(entries: Collection<TermEntry>, grouping: Grouping): List<List<TermEntry>> = when (grouping.mode) {
        "split" -> entries.map { listOf(it) }
        "term" -> entries.groupBy { it.expression }.values.toList()
        "merge" -> joinedWithoutReading(joinedKanaReadings(related(entries, grouping)))
        else -> joinedWithoutReading(joinedKanaReadings(entries.groupBy { it.expression to it.reading }.values.toList()))
    }

    /**
     * Whether a headword read [reading] goes into one of the same term read [other], the same
     * kana in the other script (スシ, すし): unless [spellingsDictionary] lists it ([listed]), if
     * it lists the other, else if the other is hiragana. Jitendex's readings stay apart (煙草's
     * たばこ and タバコ); another dictionary's that Jitendex doesn't have join them (Babylon's 寿司
     * read スシ joins すし).
     */
    private fun foldsInto(reading: String, other: String, listed: (String) -> Boolean): Boolean =
        reading != other && Japanese.toHiragana(reading) == Japanese.toHiragana(other) && !listed(reading) &&
            (listed(other) || other == Japanese.toHiragana(other))

    /**
     * [groups] with each group of one term and reading joined to a group with that term read the
     * same in the other script ([foldsInto]): Babylon's 寿司 read スシ, which Jitendex reads すし.
     */
    private fun joinedKanaReadings(groups: List<List<TermEntry>>): List<List<TermEntry>> {
        fun kana(reading: String) = Japanese.toHiragana(reading)
        // The groups by the terms they have, with the readings as hiragana
        val withTerm = HashMap<Pair<String, String>, MutableList<Int>>()
        for ((i, group) in groups.withIndex()) {
            for (entry in group) if (!withoutReading(entry)) withTerm.getOrPut(entry.expression to kana(entry.reading)) { mutableListOf() }.let { if (i !in it) it += i }
        }
        if (withTerm.values.none { it.size > 1 }) return groups
        val dictionary = spellingsDictionary()
        val joined = groups.map { it.toMutableList() }
        val gone = HashSet<Int>()
        for ((i, group) in groups.withIndex()) {
            val first = group.first()
            if (withoutReading(first) || group.any { it.expression != first.expression || it.reading != first.reading }) continue
            fun listedIn(g: List<TermEntry>, reading: String) = g.any { it.dictionary == dictionary && it.expression == first.expression && it.reading == reading }
            val target = withTerm.getValue(first.expression to kana(first.reading)).filter { it != i && it !in gone }.firstNotNullOfOrNull { t ->
                val other = groups[t].firstOrNull { it.expression == first.expression && kana(it.reading) == kana(first.reading) && it.reading != first.reading }?.reading
                    ?: return@firstNotNullOfOrNull null
                t.takeIf { foldsInto(first.reading, other) { listedIn(if (it == first.reading) group else groups[t], it) } }
            } ?: continue
            joined[target] += group
            gone += i
        }
        return joined.filterIndexed { i, _ -> i !in gone }
    }

    /** [headwords] without those that went into another of the same term ([foldsInto]: 寿司 read スシ into すし); that one is primary if they were */
    private fun foldedKanaReadings(headwords: List<Headword>, entries: List<TermEntry>): List<Headword> {
        if (headwords.size < 2) return headwords
        val folded = HashMap<Headword, Headword>()
        val dictionary by lazy { spellingsDictionary() }
        for (h in headwords) {
            val into = headwords.firstOrNull { o ->
                o.expression == h.expression && o.reading != h.reading && Japanese.toHiragana(o.reading) == Japanese.toHiragana(h.reading) &&
                    foldsInto(h.reading, o.reading) { r -> entries.any { it.dictionary == dictionary && it.expression == h.expression && it.reading == r } }
            } ?: continue
            folded[h] = into
        }
        if (folded.isEmpty()) return headwords
        val primary = folded.filterKeys { it.primary }.values.toHashSet()
        return headwords.mapNotNull { h -> if (h in folded) null else if (h in primary) h.copy(primary = true) else h }
    }

    /**
     * [groups] with each group of entries without a reading ([withoutReading]: Bunpro's
     * ざるを得ない) joined to the group with a reading for that term (Jitendex's ざるを得ない,
     * ざるをえない), the word they're of. If several groups have the term with a reading, the one
     * the entries' definitions give ([Yomitan.readingHints]: Babylon's 迫る says "Hira=せまる", not せる), else
     * only if they're readings of one word ([oneWord]: 以下, いか and いげ), the one the dictionary scores
     * highest; not for different words (上: うえ, かみ, じょう), as which of them it is can't be told.
     */
    private fun joinedWithoutReading(groups: List<List<TermEntry>>): List<List<TermEntry>> {
        fun term(group: List<TermEntry>) = group.first().expression.takeIf { t -> group.all { withoutReading(it) && it.expression == t } }
        if (groups.none { term(it) != null }) return groups
        // The groups with a reading by their terms
        val withReading = HashMap<String, MutableList<Int>>()
        for ((i, group) in groups.withIndex()) {
            for (term in group.filterNot(::withoutReading).mapTo(LinkedHashSet()) { it.expression }) withReading.getOrPut(term) { mutableListOf() } += i
        }
        val unnumbered by lazy { store.unnumberedDictionaries() }
        val joined = groups.map { it.toMutableList() }
        val gone = HashSet<Int>()
        for ((i, group) in groups.withIndex()) {
            val term = term(group) ?: continue
            val targets = withReading[term] ?: continue
            val target = if (targets.size == 1) targets.single() else {
                val readings = targets.map { t -> groups[t].filter { it.expression == term && !withoutReading(it) } }
                val hints = store.withGlossaries(group).flatMapTo(HashSet()) { Yomitan.readingHints(it.glossary) }
                val hinted = readings.indices.filter { r -> Japanese.toHiragana(readings[r].first().reading) in hints }
                when {
                    hinted.size == 1 -> targets[hinted.single()]
                    !oneWord(readings, unnumbered) -> continue
                    else -> targets[readings.indices.maxBy { r -> readings[r].maxOf { it.score } }]
                }
            }
            joined[target] += group
            gone += i
        }
        return joined.filterIndexed { i, _ -> i !in gone }
    }

    /**
     * Whether [readings] (each the entries of a reading of one term) are one word: one dictionary
     * has them all in an entry of one sequence, unless it numbers all its entries alike ([unnumbered]).
     */
    private fun oneWord(readings: List<List<TermEntry>>, unnumbered: Set<String>): Boolean {
        fun words(entries: List<TermEntry>) = entries.filter { it.sequence >= 0 && it.dictionary !in unnumbered }.mapTo(HashSet()) { it.dictionary to it.sequence }
        return readings.drop(1).fold(words(readings.first())) { common, entries -> common.apply { retainAll(words(entries)) } }.isNotEmpty()
    }

    /**
     * [headwords] without those without a reading ([withoutReading]) whose term other headwords
     * have with a reading: one, or readings of one word ([oneWord]) in [entries]; the first of
     * them is primary if they were.
     */
    private fun withReadings(headwords: List<Headword>, entries: List<TermEntry>): List<Headword> {
        fun readingLess(h: Headword) = withoutReading(h.expression, h.reading)
        if (headwords.none(::readingLess)) return headwords
        val unnumbered by lazy { store.unnumberedDictionaries() }
        val withReading = headwords.filterNot(::readingLess).groupBy { it.expression }.filterValues { same ->
            same.size == 1 || oneWord(same.map { h -> entries.filter { it.expression == h.expression && it.reading == h.reading } }, unnumbered)
        }.mapValues { it.value.first() }
        val primary = headwords.filter { readingLess(it) && it.primary }.mapNotNullTo(HashSet()) { withReading[it.expression] }
        return headwords.mapNotNull {
            when {
                readingLess(it) -> it.takeIf { it.expression !in withReading }
                it in primary -> it.copy(primary = true)
                else -> it
            }
        }
    }

    /**
     * Yomitan's "Group related terms" (translator.js, _getRelatedDictionaryEntries): the main
     * dictionary's entries grouped by sequence number, with its other entries of that sequence
     * (other spellings and readings); entries of other dictionaries join a group with the same
     * headword (term and reading), and the secondary dictionaries are searched for its headwords
     * too. What's left is grouped by term and reading.
     */
    private fun related(entries: Collection<TermEntry>, grouping: Grouping): List<List<TermEntry>> {
        val bySequence = LinkedHashMap<Long, MutableList<TermEntry>>()
        val ungrouped = LinkedHashSet<TermEntry>()
        for (entry in entries) {
            if (entry.dictionary == grouping.mainDictionary && entry.sequence >= 0) bySequence.getOrPut(entry.sequence) { mutableListOf() } += entry
            else ungrouped += entry
        }
        if (bySequence.isNotEmpty()) {
            for (entry in store.findTermsBySequence(grouping.mainDictionary, bySequence.keys)) {
                val group = bySequence[entry.sequence] ?: continue
                if (entry !in group) group += entry
                ungrouped -= entry
            }
            // The groups by headword (Yomitan compares readings as hiragana)
            fun key(entry: TermEntry) = entry.expression to Japanese.toHiragana(entry.reading)
            val targets = HashMap<Pair<String, String>, MutableList<MutableList<TermEntry>>>()
            for (group in bySequence.values) {
                for (entry in group.toList()) {
                    val list = targets.getOrPut(key(entry)) { mutableListOf() }
                    if (list.none { it === group }) list += group
                }
            }
            fun join(entry: TermEntry): Boolean {
                val groups = targets[key(entry)] ?: return false
                for (group in groups) if (entry !in group) group += entry
                return true
            }
            ungrouped.removeAll { join(it) }
            if (grouping.secondary.isNotEmpty()) {
                val terms = targets.keys.mapTo(HashSet()) { it.first }
                for (entry in store.findTerms(terms)) {
                    if (entry.dictionary in grouping.secondary && join(entry)) ungrouped -= entry
                }
            }
        }
        return bySequence.values.toList() + ungrouped.groupBy { it.expression to it.reading }.values
    }

    /** A result with what it's sorted by besides itself; [exact]: the headword is spelled as it was matched. */
    private class Sortable(val term: TermGroup, val steps: Int, val exact: Boolean, val frequencyOrder: Long, val fit: Int = 0, val length: Int = 0)

    /**
     * The term's place by the sorting ([FrequencySort.order]), as Yomitan computes it for one
     * frequency dictionary: its lowest value for ranks, its highest (negated) for occurrence
     * counts; or the lists' average rank; [written]: by its spelling's values only, not its ranks
     * in kana. Without a value, after all others. 0 for every term when there's no sorting.
     */
    private fun frequencyOrder(term: TermGroup, sort: FrequencySort?, written: Boolean): Long {
        if (sort == null) return 0
        return sort.order(term.meta, term.reading, written) ?: if (sort.ascending) Long.MAX_VALUE else 0
    }

    private companion object {
        /** The entries a wildcard search sorts its results from, the shortest that match */
        const val MAX_WILDCARD_ENTRIES = 500

        /** The words a search's text may be the start of that it shows ([lookUpCompleting]), and the longest text that has them */
        const val MAX_COMPLETIONS = 6
        const val MAX_COMPLETED = 8

        /** The keys searched for a censored or mixed spelling's words, in each dictionary */
        const val MAX_KEYS = 200

        /** Particles and the copula, which after a kanji aren't a mixed spelling's kana (本を, 車だ, 変な) */
        const val PARTICLES = "をはがにでともへやかのだなねよ"

        /** How many kana a kanji of a mixed spelling may read, at most */
        const val MAX_READING = 5

        /** A censored or mixed spelling's steps: after the text as written and the usual variants of the same length */
        const val CHANGED_SPELLING = 4

        /** The entries a search by meaning sorts its results from, those fitting best */
        const val MAX_MEANING_ENTRIES = 300

        /** The results a section other than the search by meaning shows ([lookUpLatin]) */
        const val MAX_SECTION = 8

        /** Shorter words aren't corrected: too much is one edit away from them */
        const val SHORTEST_CORRECTED = 3

        /** Up to which frequency rank a word counts as common, for which way of reading Latin text comes first */
        const val COMMON_RANK = 10_000L

        /**
         * A dictionary agrees with a result found by meaning if its gloss has at most a word more
         * than the best ([AGREEING_FIT]); each agreeing is worth a word less ([AGREEING_WORTH]).
         */
        const val AGREEING_FIT = 1 shl 4
        const val AGREEING_WORTH = 1 shl 4
        const val MOST_AGREEING = 3

        /**
         * An entry the dictionary gives no reading: none (imported as its term) or its term again
         * (Bunpro's ざるを得ない, ざるを得ない). A term of kana is its own reading.
         */
        fun withoutReading(expression: String, reading: String) = reading == expression && !Japanese.isKanaOnly(expression)
        fun withoutReading(entry: TermEntry) = withoutReading(entry.expression, entry.reading)

        /** A wildcard search's order: the words (or readings) matched shortest first, then as [ORDER] */
        val SHORTEST_FIRST: Comparator<Sortable> by lazy { compareBy<Sortable> { it.length }.then(ORDER) }

        /** Yomitan's order (translator.js, _sortTermDictionaryEntries). */
        val ORDER: Comparator<Sortable> = compareByDescending<Sortable> { it.term.source.length }
            .thenBy { it.steps }
            .thenBy { it.term.inflections.size }
            .thenByDescending { it.exact }
            .thenBy { it.fit }
            .thenBy { it.frequencyOrder }
            .thenBy { s -> s.term.entries.minOf { it.priority } }
            .thenByDescending { s -> s.term.entries.maxOf { it.score } }
            .thenByDescending { it.term.expression.length }
            .thenBy { it.term.expression }
            .thenByDescending { it.term.entries.size }
    }
}
