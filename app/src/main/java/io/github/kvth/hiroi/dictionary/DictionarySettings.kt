package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.SentenceParsing
import io.github.kvth.hiroi.settings.KeyValueStore
import org.json.JSONObject

/**
 * What the settings need to know of the dictionaries installed: [DictionaryDb]'s, or on Android
 * the Rust core's over JNI.
 */
interface DictionaryList {
    /** The dictionaries in the order of the profile in use, with its switches */
    fun dictionaries(): List<DictionaryInfo>

    /** Each term dictionary's tab by the language of its definitions, by title: those turned on, or all */
    fun languageTabs(enabledOnly: Boolean = true): Map<String, String>

    /** Each term dictionary's kind as detected, by title: those turned on, or all */
    fun detectedKinds(enabledOnly: Boolean = true): Map<String, DictionaryKind>

    /** Whether frequency list [title]'s lower values are the more common words; null if it can't tell */
    fun frequencyAscending(title: String): Boolean?
}

/** How lookups use the dictionaries: the frequency dictionary results are sorted by, as Yomitan's "Result sorting". */
class DictionarySettings(private val prefs: KeyValueStore) {

    /** Title of the frequency dictionary to sort by; "" for none, [AVERAGE] for the lists' average, null until chosen (the average). */
    var sortDictionary: String?
        get() = prefs.getString("sort_dictionary", null)
        set(value) = prefs.edit().putString("sort_dictionary", value).apply()

    /** Lower values first (ranks), or higher first (occurrence counts). */
    var sortAscending: Boolean
        get() = prefs.getBoolean("sort_ascending", true)
        set(value) = prefs.edit().putBoolean("sort_ascending", value).apply()

    /**
     * Lists of words (a kanji card's, "Words with", the kanji page's common words, the words a
     * search is the start of) sorted by their ranks in kana (㋕) too, not only their spellings'
     * (off by default: 上手い isn't as common as うまい)
     */
    var kanaRanksInWordLists: Boolean
        get() = prefs.getBoolean("kana_ranks_in_word_lists", false)
        set(value) = prefs.edit().putBoolean("kana_ranks_in_word_lists", value).apply()

    /** One "Average" frequency tag (harmonic mean) instead of one per list, as Yomitan's "Average frequencies"; tapped, it shows them (on by default) */
    var averageFrequencies: Boolean
        get() = prefs.getBoolean("average_frequencies", true)
        set(value) = prefs.edit().putBoolean("average_frequencies", value).apply()

    /** Check the dictionaries for updates once a week, when the dictionaries page opens (on by default) */
    var weeklyUpdateCheck: Boolean
        get() = prefs.getBoolean("weekly_update_check", true)
        set(value) = prefs.edit().putBoolean("weekly_update_check", value).apply()

    /** Pitch accents as the reading with a line over its high part, as Yomitan's "Show downstep notation" (on by default). */
    var pitchAccentText: Boolean
        get() = prefs.getBoolean("pitch_accent_text", true)
        set(value) = prefs.edit().putBoolean("pitch_accent_text", value).apply()

    /** Pitch accents as their downstep position, [2], as Yomitan's "Show position notation" (on by default). */
    var pitchAccentPosition: Boolean
        get() = prefs.getBoolean("pitch_accent_position", true)
        set(value) = prefs.edit().putBoolean("pitch_accent_position", value).apply()

    /** Pitch accents as a graph of high and low dots, as Yomitan's "Show graph" (off by default). */
    var pitchAccentGraph: Boolean
        get() = prefs.getBoolean("pitch_accent_graph", false)
        set(value) = prefs.edit().putBoolean("pitch_accent_graph", value).apply()

    /** The results' text size in CSS pixels, as Yomitan's "Font size" ([FONT_SIZES]) */
    var fontSize: Int
        get() = prefs.getInt("font_size", DEFAULT_FONT_SIZE).coerceIn(FONT_SIZES)
        set(value) = prefs.edit().putInt("font_size", value.coerceIn(FONT_SIZES)).apply()

    /** The user's own CSS for the results, as Yomitan's "Custom popup CSS"; "" for none */
    var customCss: String
        get() = prefs.getString("custom_css", null).orEmpty()
        set(value) = prefs.edit().putString("custom_css", value.takeIf { it.isNotBlank() }).apply()

    /**
     * Whether a word's kanji (its Kanji ▸ tag) show each kanji dictionary on its own, as Yomitan
     * does, instead of what they say combined ([KanjiCards.combine]). Anki's {kanji-glossary}
     * always has each on its own.
     */
    var kanjiByDictionary: Boolean
        get() = prefs.getBoolean("kanji_by_dictionary", false)
        set(value) = prefs.edit().putBoolean("kanji_by_dictionary", value).apply()

    /** How many lines of a long result's definitions show until its "Show more" ([LONG_LINES]); 0 for all */
    var longLines: Int
        get() = prefs.getInt("long_lines", DEFAULT_LONG_LINES).let { if (it == 0) 0 else it.coerceIn(LONG_LINES) }
        set(value) = prefs.edit().putInt("long_lines", if (value == 0) 0 else value.coerceIn(LONG_LINES)).apply()

    /** Yomitan's "Result grouping mode" (see [Grouping]); Yomitan's default groups term-reading pairs. */
    var resultGrouping: String
        get() = prefs.getString("result_grouping", null)?.takeIf { it in Grouping.MODES } ?: "group"
        set(value) = prefs.edit().putString("result_grouping", value).apply()

    /** "Group related terms": the dictionary with related term information (sequences), as Yomitan's "Primary dictionary" */
    var mainDictionary: String
        get() = prefs.getString("main_dictionary", null).orEmpty()
        set(value) = prefs.edit().putString("main_dictionary", value).apply()

    /** "Group related terms": the dictionaries searched for the related terms' definitions, as Yomitan's "Secondary dictionaries" */
    var secondaryDictionaries: Set<String>
        get() = prefs.getStringSet("secondary_dictionaries", null)?.toSet().orEmpty()
        set(value) = prefs.edit().putStringSet("secondary_dictionaries", value).apply()

    /**
     * The dictionaries with Yomitan's "Part of speech filtering" off: a deinflected word finds
     * their entries whatever part of speech those have (or don't say). On for all by default.
     */
    var partsOfSpeechFilterOff: Set<String>
        get() = prefs.getStringSet("parts_of_speech_filter_off", null)?.toSet().orEmpty()
        set(value) = prefs.edit().putStringSet("parts_of_speech_filter_off", value).apply()

    /**
     * The dictionaries with Yomitan's "Use deinflections" off: the forms of other words they list
     * ([Yomitan.FormOf]) don't find those words. On for all by default.
     */
    var deinflectionsOff: Set<String>
        get() = prefs.getStringSet("deinflections_off", null)?.toSet().orEmpty()
        set(value) = prefs.edit().putStringSet("deinflections_off", value).apply()

    /** How many characters from the tapped one a lookup reads, as Yomitan's "Text scan length" */
    var scanLength: Int
        get() = prefs.getInt("scan_length", DEFAULT_SCAN_LENGTH).coerceIn(SCAN_LENGTHS)
        set(value) = prefs.edit().putInt("scan_length", value.coerceIn(SCAN_LENGTHS)).apply()

    /** How many results a lookup shows at most, as Yomitan's "Maximum number of results" */
    var maxResults: Int
        get() = prefs.getInt("max_results", DEFAULT_MAX_RESULTS).coerceIn(MAX_RESULTS)
        set(value) = prefs.edit().putInt("max_results", value.coerceIn(MAX_RESULTS)).apply()

    /**
     * How each dictionary's definitions can be collapsed to their first lines, by title, as
     * Yomitan's per dictionary option ([COLLAPSIBLE]); those not in it aren't collapsible.
     */
    var definitionsCollapsible: Map<String, String>
        get() = prefs.getString("definitions_collapsible", null)?.let { json ->
            runCatching { JSONObject(json).let { o -> o.keys().asSequence().associateWith { o.getString(it) } } }.getOrNull()
        }.orEmpty().filterValues { it in COLLAPSIBLE && it != NOT_COLLAPSIBLE }
        set(value) = prefs.edit().putString("definitions_collapsible", JSONObject(value.filterValues { it != NOT_COLLAPSIBLE }).toString()).apply()

    /** Sets how dictionary [title]'s definitions can be collapsed ([COLLAPSIBLE]) */
    fun setCollapsible(title: String, mode: String) {
        definitionsCollapsible = if (mode == NOT_COLLAPSIBLE || mode !in COLLAPSIBLE) definitionsCollapsible - title else definitionsCollapsible + (title to mode)
    }

    /** How the sentence around a word is cut out, as Yomitan's "Sentence parsing" */
    var sentenceParsing: SentenceParsing
        get() = SentenceParsing.fromJson(prefs.getString("sentence_parsing", null))
        set(value) = prefs.edit().putString("sentence_parsing", value.takeIf { it != SentenceParsing() }?.toJson()?.toString()).apply()

    /** The names dictionaries were given (Yomitan's "Rename…", its alias), by title */
    var aliases: Map<String, String>
        get() = stringMap("aliases")
        set(value) = putStringMap("aliases", value)

    /** What dictionary [title] is called where it's shown: the name it was given, or its title */
    fun name(title: String): String = aliases[title] ?: title

    /** Names dictionary [title] [alias]; its own title, blank or null names it by its title again. */
    fun setAlias(title: String, alias: String?) {
        val name = alias?.trim().orEmpty()
        aliases = if (name.isEmpty() || name == title) aliases - title else aliases + (title to name)
    }

    /** The tabs dictionaries were put in instead of their kind's or language's, by title */
    var tabOverrides: Map<String, String>
        get() = stringMap("tabs")
        set(value) = putStringMap("tabs", value)

    /** Puts dictionary [title] in tab [tab]; its kind's or language's tab ([default]), blank or null puts it back there. */
    fun setTab(title: String, tab: String?, default: String) {
        val name = tab?.filterNot { it.isWhitespace() }?.takeIf { it.isNotEmpty() && it != KANJI_TAB }
        tabOverrides = if (name == null || name == default) tabOverrides - title else tabOverrides + (title to name)
    }

    /**
     * Each term dictionary's tab before any was chosen for it, by title: its kind's ([DictionaryKind.tab]),
     * or its language's ([DictionaryList.languageTabs]); those turned on, or all.
     */
    fun defaultTabs(db: DictionaryList, enabledOnly: Boolean = true): Map<String, String> {
        val kinds = kinds(db, enabledOnly)
        return db.languageTabs(enabledOnly).mapValues { (title, language) -> kinds[title]?.tab ?: language }
    }

    /** Each term dictionary's tab, by title: the one it was put in, or its kind's or language's ([defaultTabs]) */
    fun tabs(db: DictionaryList): Map<String, String> {
        val defaults = defaultTabs(db)
        return defaults + tabOverrides.filterKeys { it in defaults }
    }

    /** The kinds dictionaries were set to instead of the detected ones ([DictionaryKind.id]), by title */
    var kindOverrides: Map<String, String>
        get() = stringMap("kinds")
        set(value) = putStringMap("kinds", value)

    /** Sets dictionary [title]'s kind to [kind]; the one [detected] for it, or null, goes back to detecting it. */
    fun setKind(title: String, kind: DictionaryKind?, detected: DictionaryKind) {
        kindOverrides = if (kind == null || kind == detected) kindOverrides - title else kindOverrides + (title to kind.id)
    }

    /** Each term dictionary's kind, by title: the one it was set to, or the detected one ([DictionaryList.detectedKinds]); those turned on, or all */
    fun kinds(db: DictionaryList, enabledOnly: Boolean = true): Map<String, DictionaryKind> {
        val overrides = kindOverrides
        return db.detectedKinds(enabledOnly).mapValues { (title, detected) -> DictionaryKind.of(overrides[title]) ?: detected }
    }

    /** How dictionaries write their word in their definitions ([HeadwordMark.id]) where it isn't the detected way, by title */
    var headwordMarkOverrides: Map<String, String>
        get() = stringMap("headword_marks")
        set(value) = putStringMap("headword_marks", value)

    /** How dictionary [title] writes its word in its definitions: as it was set, else as detected from its title ([HeadwordMark.detect]) */
    fun headwordMark(title: String): HeadwordMark = HeadwordMark.of(headwordMarkOverrides[title]) ?: HeadwordMark.detect(title)

    /** How dictionaries [titles] write their word in their definitions, those that do ([headwordMark]) */
    fun headwordMarks(titles: Iterable<String>): Map<String, HeadwordMark> =
        titles.associateWith(::headwordMark).filterValues { it != HeadwordMark.NONE }

    /** Sets how dictionary [title] writes its word; the way detected from its title goes back to detecting it. */
    fun setHeadwordMark(title: String, mark: HeadwordMark) {
        headwordMarkOverrides = if (mark == HeadwordMark.detect(title)) headwordMarkOverrides - title else headwordMarkOverrides + (title to mark.id)
    }

    /** The tab results were shown in last ("" for all of them), for the next results that have it */
    var lastTab: String
        get() = prefs.getString("last_tab", null).orEmpty()
        set(value) = prefs.edit().putString("last_tab", value).apply()

    /** Settings that name dictionary [old] name [new] instead (an update can change its title). */
    fun rename(old: String, new: String) {
        if (old == new) return
        if (sortDictionary == old) sortDictionary = new
        if (mainDictionary == old) mainDictionary = new
        if (old in secondaryDictionaries) secondaryDictionaries = secondaryDictionaries - old + new
        if (old in partsOfSpeechFilterOff) partsOfSpeechFilterOff = partsOfSpeechFilterOff - old + new
        if (old in deinflectionsOff) deinflectionsOff = deinflectionsOff - old + new
        aliases[old]?.let { aliases = aliases - old + (new to it) }
        tabOverrides[old]?.let { tabOverrides = tabOverrides - old + (new to it) }
        kindOverrides[old]?.let { kindOverrides = kindOverrides - old + (new to it) }
        headwordMarkOverrides[old]?.let { headwordMarkOverrides = headwordMarkOverrides - old + (new to it) }
        definitionsCollapsible[old]?.let { definitionsCollapsible = definitionsCollapsible - old + (new to it) }
    }


    /**
     * The sorting to use. Until one is chosen, and if the chosen one was removed, it's the
     * average of the enabled lists of ranks ([averageSort]).
     */
    fun frequencySort(db: DictionaryList): FrequencySort? {
        val all = db.dictionaries()
        val dictionaries = all.filter { it.enabled }
        val lists = dictionaries.filter { it.frequencies > 0 }
        averageForPicked(lists)
        val chosen = sortDictionary
        if (chosen == "") return null
        // One that's turned off sorts nothing, but stays chosen for when it's on again.
        if (chosen != null && chosen != AVERAGE && all.any { it.title == chosen }) return FrequencySort(listOf(chosen), sortAscending, kanaInWordLists = kanaRanksInWordLists).takeIf { dictionaries.any { it.title == chosen } }
        return averageSort(lists)?.copy(kanaInWordLists = kanaRanksInWordLists)
    }

    /**
     * The average of [lists]' ranks, as the average frequency tag's (lists of occurrence counts
     * left out); without lists of ranks, the first list's counts, the highest first.
     */
    private fun averageSort(lists: List<DictionaryInfo>): FrequencySort? {
        val ranks = lists.filter { it.frequencyMode != "occurrence-based" }.map { it.title }
        if (ranks.isEmpty()) return lists.firstOrNull()?.let { FrequencySort(it.title, ascending = false) }
        return FrequencySort(ranks, ascending = true, average = true)
    }

    /**
     * Before the average, the first list with frequencies was chosen and kept until you chose
     * another: that sorts by the average instead, once. A list you chose yourself stays chosen,
     * unless it was that one.
     */
    private fun averageForPicked(lists: List<DictionaryInfo>) {
        if (prefs.getBoolean("sort_average_offered", false)) return
        prefs.edit().putBoolean("sort_average_offered", true).apply()
        if (sortDictionary != null && sortDictionary == lists.firstOrNull()?.title) sortDictionary = AVERAGE
    }

    /** Sorts by [title] (null or "" for none, [AVERAGE] for the lists' average), in the order it says or Yomitan's check finds. */
    fun choose(db: DictionaryList, title: String?) {
        sortDictionary = title.orEmpty()
        if (!title.isNullOrEmpty() && title != AVERAGE) sortAscending = db.frequencyAscending(title) ?: true
    }

    /** The map of strings stored as JSON under [key]; empty if there's none */
    private fun stringMap(key: String): Map<String, String> = prefs.getString(key, null)?.let { json ->
        runCatching { JSONObject(json).let { o -> o.keys().asSequence().associateWith { o.getString(it) } } }.getOrNull()
    }.orEmpty()

    private fun putStringMap(key: String, value: Map<String, String>) = prefs.edit().putString(key, JSONObject(value).toString()).apply()

    companion object {
        /** The results' text size and lines of a long result until its "Show more", until chosen (the Rust core's ResultsHtml.Look's) */
        const val DEFAULT_FONT_SIZE = 15
        const val DEFAULT_LONG_LINES = 70

        /** The kanji's tab, which no dictionary can be put in (the Rust core's result_tabs::KANJI) */
        private const val KANJI_TAB = "漢字"

        /** [sortDictionary] for sorting by the average of the lists of ranks, which no dictionary is called */
        const val AVERAGE = "(average)"

        /** The text sizes to choose from, in CSS pixels */
        val FONT_SIZES = 10..30

        /** The lines a long result can show until its "Show more", besides 0 for all */
        val LONG_LINES = 10..200

        /** Yomitan's default "Text scan length", and the lengths to choose from */
        const val DEFAULT_SCAN_LENGTH = 16
        val SCAN_LENGTHS = 1..100

        /** Yomitan's default "Maximum number of results", and the numbers to choose from */
        const val DEFAULT_MAX_RESULTS = 32
        val MAX_RESULTS = 1..200

        /**
         * Yomitan's ways a dictionary's definitions can be collapsed: not at all; to their first
         * lines with a button to show the rest, if they have more, shown "expanded" or "collapsed"
         * at first; or with the button whether they have more or not ("force-…").
         */
        const val NOT_COLLAPSIBLE = "not-collapsible"
        val COLLAPSIBLE = listOf(NOT_COLLAPSIBLE, "expanded", "collapsed", "force-expanded", "force-collapsed")
    }
}

/** Yomitan's "Result grouping mode"s, for [DictionarySettings.resultGrouping] */
object Grouping {
    val MODES = listOf("split", "group", "term", "merge")
}

/**
 * Sorting results by frequency, as the settings say (the Rust core sorts them): by one frequency
 * dictionary, as Yomitan's "Frequency sorting dictionary" ([ascending] for ranks); or, as the
 * [average] of the lists of ranks in [dictionaries].
 */
data class FrequencySort(val dictionaries: List<String>, val ascending: Boolean, val average: Boolean = false, val kanaInWordLists: Boolean = false) {
    constructor(dictionary: String, ascending: Boolean) : this(listOf(dictionary), ascending)
}
