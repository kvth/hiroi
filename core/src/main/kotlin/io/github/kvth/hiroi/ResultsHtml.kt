package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.Example
import io.github.kvth.hiroi.anki.ExampleCorpus
import io.github.kvth.hiroi.anki.ExampleSentences
import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.anki.Html
import io.github.kvth.hiroi.anki.Pronunciations
import io.github.kvth.hiroi.anki.StructuredHtml
import io.github.kvth.hiroi.dictionary.DictionaryMedia
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.DictionarySummary
import io.github.kvth.hiroi.dictionary.Headword
import io.github.kvth.hiroi.dictionary.HeadwordMark
import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.Meanings
import io.github.kvth.hiroi.dictionary.ResultTabs
import io.github.kvth.hiroi.dictionary.TagInfo
import io.github.kvth.hiroi.dictionary.Tags
import io.github.kvth.hiroi.marks.NoteMemory
import io.github.kvth.hiroi.stats.LookupHistory
import io.github.kvth.hiroi.stats.WordStats
import io.github.kvth.hiroi.dictionary.TermEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.WordsWith
import io.github.kvth.hiroi.dictionary.Yomitan
import io.github.kvth.hiroi.japanese.Deinflector
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.japanese.KanjiLevels
import io.github.kvth.hiroi.japanese.KanjiParts
import io.github.kvth.hiroi.japanese.KanjiStrokes
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale

/** The looked-up words' notes in the chosen Anki deck, by word; [error] if Anki couldn't be asked. */
class AnkiStatus(val notes: Map<String, List<Long>>, val error: String? = null) {
    companion object {
        /** Anki is asked once the results show: their Anki tags wait, hidden, for the page's ankiChecked() */
        val ASKING = AnkiStatus(emptyMap())
    }
}

/**
 * The mark rule a word's note in Anki matches first (Mature, Learning…): its name, colour and
 * search; [note], the note's spelling when that's the word in the other kana (ゴミ for ごみ);
 * [memory], how well the note is known as of the last sync, if it's shown; [formOf], the note's
 * own word when the word is only one of its other spellings (ほぐす of 解す, by the field script).
 */
class WordRule(val name: String, val color: Int, val query: String, val note: String? = null, val memory: NoteMemory? = null, val formOf: String? = null) {
    /** For the word in short: the rule's name, with the note's word for another spelling of it (Learning · 解す); null without a name */
    val shortName get() = listOfNotNull(name.takeIf { it.isNotBlank() }, formOf).joinToString(" · ").ifEmpty { null }
}

/** The colour of Open in Anki's icon, a word already in Anki: green, apart from ＋'s accent (the results, the word in short) */
const val IN_ANKI_COLOR = "#2E9D4F"

/**
 * A lookup result as HTML, laid out like Yomitan's popup: the headword with furigana and its tags,
 * the inflections, a row of tags for Anki, lookups and frequency and the first pronunciation (pitch accent, IPA), then the numbered definitions with their dictionary,
 * styled by the dictionary's own styles.css. What's tapped goes to Hiroi as a message ([SCRIPT]'s
 * hiroi(), which [LookupSession.handle] takes): "＋ Anki" buttons send {type: "addCard", index}.
 */
class ResultsHtml(
    private val colors: Colors,
    /** The names dictionaries were given (their aliases, Yomitan's "Rename…") by title, read for each page */
    private val aliases: () -> Map<String, String> = { emptyMap() },
    /** What kanji are built from, for their cards' "Parts" and "Used in"; null without */
    private val kanjiParts: () -> KanjiParts? = { null },
    /** Kanji's strokes and trees of parts, for their cards' "Strokes" ([kanjiStrokes]); null without */
    private val kanjiStrokes: () -> KanjiStrokes? = { null },
    /** What the dictionaries' tags say about them when tapped, by title, read for each page */
    private val summaries: () -> Map<String, DictionarySummary> = { emptyMap() },
    /** The text size and the user's own CSS, read for each page */
    private val look: () -> Look = { Look() },
    /** How each dictionary's definitions can be collapsed, by title ([DictionarySettings.COLLAPSIBLE]), read for each page */
    private val collapsible: () -> Map<String, String> = { emptyMap() },
    /** Whether a word's kanji show each kanji dictionary on its own ([DictionarySettings.kanjiByDictionary]), read for each page */
    private val kanjiByDictionary: () -> Boolean = { false },
    /** How dictionaries write their word in their definitions, those that do ([DictionarySettings.headwordMarks]), read for each page */
    private val headwordMarks: () -> Map<String, HeadwordMark> = { emptyMap() },
    /**
     * Which of some forms are the dictionaries' words ([io.github.kvth.hiroi.dictionary.DictionaryStore.existingForms]): where a
     * dictionary's mark and the text around it are a word with an entry of its own, that's a link to it ([HeadwordMark.fill])
     */
    private val existingForms: ((Collection<String>) -> Set<String>)? = null,
    /** The example sentence sources a result's "Examples" asks ([examples]); none: no such row */
    private val exampleSources: () -> List<String> = { emptyList() },
    /** Your words in Anki with a kanji, each with its marks' colour, for its card's "In your deck" ([deckWordsRow]) */
    private val deckWords: (String) -> List<Pair<String, Int>> = { emptyList() },
    /** The rule a kanji is coloured by on the kanji page (Mature, Learning…), its name and colour, for its card's "Kanji page" ([kanjiPageRow]) */
    private val kanjiRule: (String) -> Pair<String, Int>? = { null },
    /** The mark rule a word's note matches, for its Anki tag ([ruleTag]) */
    private val wordRule: (String) -> WordRule? = { null },
    /** Words the commonest first ([io.github.kvth.hiroi.dictionary.Translator.commonestFirst]), for a kanji card's "Words" */
    private val commonestFirst: (List<String>) -> List<String> = { it },
) {
    /** The names of the page being made ([Page]) */
    @Volatile
    private var names: Map<String, String> = emptyMap()

    /** The dictionaries' summaries for the page being made */
    @Volatile
    private var summaryOf: Map<String, DictionarySummary> = emptyMap()

    /** How the definitions of each dictionary of the page being made can be collapsed */
    @Volatile
    private var collapsibleOf: Map<String, String> = emptyMap()

    /** Whether the page being made shows each kanji dictionary on its own */
    @Volatile
    private var kanjiEach: Boolean = false

    /** How the dictionaries of the page being made write their word in their definitions */
    @Volatile
    private var marksOf: Map<String, HeadwordMark> = emptyMap()

    /** What dictionary [title] is called on the page */
    private fun name(title: String) = names[title] ?: title

    /**
     * What a definition's dictionary tag says when tapped, as Yomitan's: the dictionary's title,
     * revision, author, description, address and number of terms; or, for a kanji's ([kanji]),
     * all but the revision and the number of kanji instead. Just the title if it isn't known.
     */
    private fun dictionaryDetails(title: String, kanji: Boolean = false): String {
        val summary = summaryOf[title] ?: return title
        return listOfNotNull(
            summary.title,
            "rev.${summary.revision}".takeIf { !kanji },
            summary.author.ifEmpty { null }?.let { "Author: $it" },
            summary.description.ifEmpty { null }?.let { "Description: $it" },
            summary.url.ifEmpty { null }?.let { "URL: $it" },
            if (kanji) summary.kanji.takeIf { it > 0 }?.let { "Kanji Count: $it" } else summary.terms.takeIf { it > 0 }?.let { "Term Count: $it" },
        ).joinToString("\n")
    }

    /** What a frequency list's tag says when tapped, as Yomitan's: its title and how many values it has */
    private fun frequencyDetails(title: String, kanji: Boolean): String {
        val summary = summaryOf[title] ?: return title
        return "$title\nDictionary size: ${summary.frequencies} ${if (kanji) "kanji" else "terms"}"
    }

    /**
     * How the results look besides the theme: [fontSize] the text's size in CSS pixels (the
     * headword and tags in proportion), [css] the user's own CSS, which comes after the
     * dictionaries' styles, so it can change theirs too (as Yomitan's "Custom popup CSS").
     * [longLines]: how many lines of a result's definitions show until its "Show more", if it
     * has more; 0 for all of them.
     */
    data class Look(val fontSize: Int = DEFAULT_FONT_SIZE, val css: String = "", val longLines: Int = DEFAULT_LONG_LINES) {
        /** As a style sheet; a "</" in the CSS can't end the page's style element */
        fun sheet() = ":root { font-size: ${fontSize}px; --long-lines: $longLines; }\n" + css.replace("</", "<\\/")

        companion object {
            /** The results' text size in CSS pixels, unless chosen otherwise */
            const val DEFAULT_FONT_SIZE = 15

            /** The lines of a result's definitions shown until its "Show more", unless chosen otherwise */
            const val DEFAULT_LONG_LINES = 70
        }
    }

    /** The look the page that stays loaded ([shell]) has, or is on its way to it ([Page.show]); null before there's one */
    @Volatile
    private var pageLook: Look? = null

    /** CSS colours from the app theme, so the results match the panel; [background] behind the tabs, which stay at the top. */
    data class Colors(val text: String, val secondary: String, val accent: String, val background: String = "transparent")

    /**
     * The tabs ([ResultTabs]) to show the results in: each term dictionary's, by title
     * ([byDictionary]), in [order]; and 漢字 if a kanji dictionary is on ([kanji]).
     */
    data class Tabs(val byDictionary: Map<String, String>, val order: List<String>, val kanji: Boolean) {
        /** Whether there's more than one, so choosing one shows less */
        val shown: Boolean get() = order.size + (if (kanji) 1 else 0) > 1
    }

    /**
     * [average]: one rank tag with the harmonic mean instead of a tag per frequency list,
     * as Yomitan's "Average frequencies" option; lists of [occurrenceBased] counts stay out of it.
     */
    data class Frequencies(val average: Boolean = false, val occurrenceBased: Set<String> = emptySet())

    /** [result] as a whole page; see [Page]. */
    fun document(
        result: LookupResult,
        anki: AnkiStatus?,
        styles: Map<String, String>,
        cards: Boolean,
        frequencies: Frequencies = Frequencies(),
        media: (dictionary: String, path: String) -> DictionaryMedia? = { _, _ -> null },
        audio: Boolean = false,
        tabs: Tabs? = null,
        pitchAccents: Pronunciations.PitchForms = Pronunciations.PitchForms(),
        tags: (dictionary: String, names: Collection<String>) -> List<TagInfo> = { _, _ -> emptyList() },
        compactTags: Boolean = false,
        lookups: (word: String) -> WordStats? = { null },
        comments: ((word: String, reading: String) -> String?)? = null,
        tilesSearch: Boolean = false,
        tabPicker: Boolean = false,
    ): String = Page(
        result, anki, styles, cards, frequencies, media, audio, tabs = tabs, pitchAccents = pitchAccents, findTags = tags, compactTags = compactTags, lookups = lookups,
        comments = comments, tilesSearch = tilesSearch, tabPicker = tabPicker,
    ).first()

    /**
     * An empty results page that stays loaded: [Page.show] shows each result in it, so a lookup
     * needn't load a page, and each dictionary's styles are only parsed the first time.
     */
    fun shell(): String = look().let { look ->
        pageLook = look
        page("", "", look)
    }

    private fun page(styles: String, body: String, look: Look = look()) = buildString {
        append("<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">")
        // The dictionaries' styles added later (addStyles) go before the look's, which stays last
        append("<style>").append(css()).append(styles).append("</style><style id=\"look\">").append(look.sheet()).append("</style><script>").append(SCRIPT)
        append("</script></head><body>").append(body).append("</body></html>")
    }

    /**
     * [result] as a page made in two parts, so that its beginning shows sooner: [first] or
     * [show], the page with the definitions that fit a budget, then [rest], a script that adds
     * the others to it.
     */
    inner class Page(
        private val result: LookupResult,
        private val anki: AnkiStatus?,
        private val styles: Map<String, String>,
        private val cards: Boolean,
        private val frequencies: Frequencies = Frequencies(),
        /** A dictionary's image by its path, for the definitions that show one */
        private val media: (dictionary: String, path: String) -> DictionaryMedia? = { _, _ -> null },
        /** A 🔊 button per result: playAudio, long-pressed audioMenu */
        private val audio: Boolean = false,
        /** Whether the page that stays loaded ([shell]) has a dictionary's styles already */
        private val hasStyles: (String) -> Boolean = { false },
        /** The tabs to choose from, if there's more than one ([Tabs.shown]) */
        tabs: Tabs? = null,
        /** The forms pitch accents are shown in */
        private val pitchAccents: Pronunciations.PitchForms = Pronunciations.PitchForms(),
        /** What a dictionary's tags mean, from its tag bank ([io.github.kvth.hiroi.dictionary.DictionaryStore.findTags]) */
        private val findTags: (dictionary: String, names: Collection<String>) -> List<TagInfo> = { _, _ -> emptyList() },
        /** Yomitan's "Compact tags": tags that repeat the previous definition's left out ([Tags.flagRedundant]) */
        private val compactTags: Boolean = false,
        /** How often a word was looked up ([LookupHistory]); words looked up more than once get a tag saying so */
        private val lookups: (word: String) -> WordStats? = { null },
        /** Each word's comment ([io.github.kvth.hiroi.stats.WordComments]), shown under its header; null: no comments, nor a ✎ button to write one */
        private val comments: ((word: String, reading: String) -> String?)? = null,
        /** Whether Anki is asked for the notes each card would duplicate: the card buttons wait for its answer, hidden, until the page's cardsChecked() */
        private val checkingCards: Boolean = false,
        /** Whether a tile's tap searches its word (the search page's, [LookupSession.onTileSearch]) rather than opening it in place */
        private val tilesSearch: Boolean = false,
        /** Whether the tabs are chosen from outside the page ([LookupSession.onTabs]): its bar is hidden, and tells applyTab() what to send */
        private val tabPicker: Boolean = false,
    ) {
        private val tabs = tabs?.takeIf { it.shown }

        /** A dictionary's tab */
        private fun tabOf(dictionary: String) = tabs?.byDictionary?.get(dictionary)

        /** The kanji of the results' words */
        private val wordKanji = result.terms.flatMapTo(LinkedHashSet()) { term -> cardKanji(term) }

        /** The tabs [term] is in: those of its definitions' dictionaries, and 漢字 if its word has kanji */
        private fun tabsOf(term: TermGroup): List<String> =
            term.definitions.mapNotNull { tabOf(it.entry.dictionary) }.distinct() + listOfNotNull(ResultTabs.KANJI.takeIf { cardKanji(term).isNotEmpty() })

        init {
            names = aliases()
            summaryOf = summaries()
            collapsibleOf = collapsible()
            kanjiEach = kanjiByDictionary()
            marksOf = headwordMarks()
        }

        /** The tags of the definitions of the result being made, marked where they repeat the previous definition's */
        private var definitionTags: Pair<TermGroup, List<List<Tags.Tag>>>? = null

        private fun definitionTags(term: TermGroup): List<List<Tags.Tag>> = definitionTags?.takeIf { it.first === term }?.second
            ?: Tags.flagRedundant(term.definitions.map { (entry, _) -> entry.dictionary to Tags.expand(findTags, entry.dictionary, entry.definitionTags.split(' ')) })
                .also { definitionTags = term to it }

        /** The section of tiles ([ResultSection.tiles]) each result shown as a tile is in, by its index */
        private val tileSection: Map<Int, Int> = buildMap {
            for ((s, section) in result.sections.withIndex()) if (section.tiles) for (i in section.first until sectionEnd(s)) put(i, s)
        }

        /**
         * The results that are one word's spellings, by the index of each: the word's, then those
         * of its other spellings after it ([TermGroup.spellingOf]), in one section.
         */
        private val spellingGroups: Map<Int, List<Int>> = buildMap {
            var word = -1
            val group = ArrayList<Int>()
            fun close() { if (group.size > 1) group.toList().let { g -> g.forEach { put(it, g) } }; group.clear() }
            result.terms.forEachIndexed { i, term ->
                val of = term.spellingOf
                if (of != null && word >= 0 && tileSection[word] == tileSection[i] && result.terms[word].let { it.expression == of.expression && it.reading == of.reading }) {
                    group += i
                } else {
                    close()
                    word = i
                    group += i
                }
            }
            close()
        }

        /** The [spellingGroups] of results listed as such: one of them shows at a time */
        private val spellings: Map<Int, List<Int>> = spellingGroups.filterKeys { it !in tileSection }

        /** The [spellingGroups] of tiles: each is a tile of its own, whose result's choices open the others' */
        private val tileSpellings: Map<Int, List<Int>> = spellingGroups.filterKeys { it in tileSection }

        /** Where the results of the section at [index] end: the next section's start, or the last result's */
        private fun sectionEnd(index: Int): Int {
            val section = result.sections[index]
            return if (section.count >= 0) section.first + section.count else result.sections.getOrNull(index + 1)?.first ?: result.terms.size
        }

        /** The result made next, and its next definition (0: the result isn't begun) */
        private var term = 0
        private var definition = 0

        /** Where the results shown as such end: the others are a section's tiles ([ResultSection.tiles]) */
        private var end = result.terms.size

        /** Whether the page has all of the results */
        private var complete = false

        /** The dictionaries the page has definitions of, and those whose styles it was given */
        private val used = LinkedHashSet<String>()
        private val styled = HashSet<String>()

        /** The dictionaries whose styles [first], [show] and [rest] have given the page so far */
        val styledSoFar: Set<String> get() = styled.toSet()

        /**
         * The page, with the results' definitions in order until they take about [budget]
         * characters (at least one); a search in sections (Latin text) all of it.
         */
        fun first(budget: Int = Int.MAX_VALUE): String {
            val body = body(budget)
            return page(StringBuilder().apply { styles() }.toString(), body)
        }

        /**
         * As [first], a script that shows it in the [shell] page instead, in place of what it
         * showed; with the look first if it changed since the page got it.
         */
        fun show(budget: Int = Int.MAX_VALUE): String {
            val body = body(budget)
            val look = look()
            val restyle = if ((pageLook ?: look) == look) "" else "setLook(" + JSONObject.quote(look.sheet()) + ");"
            if (pageLook != null) pageLook = look
            return restyle + "showResults(" + sheets() + "," + JSONObject.quote(body) + ");"
        }

        private fun body(budget: Int): String {
            val body = StringBuilder()
            body.tabBar()
            anki?.error?.let { body.append("<div class=\"error\">").append(Html.escape(it)).append("</div>") }
            if (result.sections.isEmpty()) {
                body.results(budget)
            } else {
                // Each section a grid of small tiles, as Akebi shows them, that open into the whole result; the last can be results as usual
                var listed = false
                for ((s, section) in result.sections.withIndex()) {
                    val last = sectionEnd(s)
                    if (section.title.isNotEmpty()) body.append("<div class=\"section\">").append(Html.escape(section.title)).append("</div>")
                    if (!section.tiles) {
                        term = section.first
                        end = last
                        definition = 0
                        body.results(budget)
                        listed = true
                        break
                    }
                    body.append("<div class=\"tiles\">")
                    body.typedTiles(section.results)
                    for (i in section.first until last) {
                        if (tilesSearch) {
                            // Its result isn't in the page: a tap searches its word instead
                            body.tileHead(i, result.terms[i], frequencies, section.words, "hiroi({type: 'searchTile', index: $i})", tabs = tabs?.let { tabsOf(result.terms[i]) })
                            body.append("</div>")
                            continue
                        }
                        body.tile(i, result.terms[i], frequencies, section.words)
                        definition = 0
                        body.term(i, result.terms[i])
                        body.append("</div></div>")
                    }
                    body.append("</div>")
                }
                if (!listed) {
                    term = result.terms.size
                    definition = 0
                    body.results(Int.MAX_VALUE)
                }
            }
            return body.toString()
        }

        /**
         * The tiles of [results], what was searched itself, outlined, before a section's tiles: a
         * word's other spellings not on their own, up to [MAX_TYPED_TILES], then one for the rest.
         * Each takes you to its entry below (jumpTo()), the rest's to the first of them.
         */
        private fun StringBuilder.typedTiles(results: List<Int>) {
            val words = results.filter { i -> spellings[i]?.first().let { it == null || it == i } }
            val shown = if (words.size > MAX_TYPED_TILES) words.take(MAX_TYPED_TILES - 1) else words
            for (i in shown) {
                val term = result.terms[i]
                val form = term.inflections.takeIf { it.isNotEmpty() }?.joinToString(" « ", "« ")
                tileHead(i, term, frequencies, emptyList(), "jumpTo($i)", typed = true, note = form)
                append("</div>")
            }
            val rest = words.drop(shown.size).ifEmpty { return }
            append("<div class=\"tile typed more\"><div class=\"tile-head\" onclick=\"jumpTo(").append(rest.first()).append(")\">")
            append("+").append(rest.size).append(" more ↓</div></div>")
        }

        /**
         * The tabs, each with how many results it has (漢字: how many kanji), without the empty
         * ones; none if only All has any. The page shows All until [show]'s script chooses one.
         */
        private fun StringBuilder.tabBar() {
            val tabs = tabs ?: return
            val counts = LinkedHashMap<String, Int>()
            // A word's other spellings ([spellings]) aren't results of their own
            val words = result.terms.filterIndexed { i, _ -> spellings[i]?.first().let { it == null || it == i } }
            for (tab in tabs.order) counts[tab] = words.count { term -> term.definitions.any { tabOf(it.entry.dictionary) == tab } }
            if (tabs.kanji) counts[ResultTabs.KANJI] = (wordKanji + result.kanji.map { it.character }).size
            counts.values.removeAll { it == 0 }
            if (counts.isEmpty()) return
            append("<div class=\"tabs").append(if (tabPicker) " picked" else "").append("\" id=\"tabs\" data-selected=\"\" role=\"tablist\">")
            tab("", "All", words.size + result.kanji.map { it.character }.distinct().count { it !in wordKanji })
            for ((tab, count) in counts) tab(tab, tab, count)
            append("</div>")
        }

        private fun StringBuilder.tab(tab: String, label: String, count: Int) {
            append("<button class=\"tab\" role=\"tab\" data-tab=\"").append(Html.escape(tab)).append("\" onclick=\"selectTab(this)\">")
            // A language's as its flag, which takes less room than EN or 国語
            val flag = ResultTabs.flag(label)
            if (flag != null) append("<span class=\"flag\" role=\"img\" aria-label=\"").append(flag.language).append("\">").append(flag.emoji).append("</span>")
            else append(Html.escape(label))
            append(" <span class=\"count\">").append(count).append("</span></button>")
        }

        /** A script that adds the rest of the results to the page [first] or [show] made, and their styles; null if it has them all. */
        fun rest(): String? {
            if (complete) return null
            val content = StringBuilder()
            if (definition > 0) {
                // The result the page ends in the middle of: its other definitions
                val items = StringBuilder().apply { definitions(result.terms[term]) }
                content.append("addDefinitions(").append(term).append(',').append(JSONObject.quote(items.toString())).append(");")
                term++
                definition = 0
            }
            val more = StringBuilder().apply { results(Int.MAX_VALUE) }
            if (more.isNotEmpty()) content.append("addResults(").append(JSONObject.quote(more.toString())).append(");")
            // The styles first, so the definitions never show without them; what's added shown as the chosen tab says
            return "addStyles(" + sheets() + ");" + content + "applyTab();"
        }

        /** Each dictionary's styles that the page needs and wasn't given, only for its own definitions (CSS nesting, as Jitendex itself uses) */
        private fun StringBuilder.styles() {
            for ((_, sheet) in newSheets()) append(sheet)
        }

        /** [styles] as a script's object of each dictionary's styles; the page keeps those it has, so it only parses them once. */
        private fun sheets(): String = JSONObject(newSheets().toMap()).toString()

        private fun newSheets(): List<Pair<String, String>> = used.filter { !hasStyles(it) && styled.add(it) }.mapNotNull { dictionary ->
            styles[dictionary]?.let { dictionary to ".glossary[data-dictionary=\"${cssString(dictionary)}\"] {\n$it\n}\n" }
        }

        /** The results from [term] on, until their definitions take [budget] characters, then the kanji results. */
        private fun StringBuilder.results(budget: Int) {
            val start = length
            while (term < end) {
                if (definition == 0 && length - start >= budget) return
                if (!term(term, result.terms[term], start, budget)) return
                term++
                definition = 0
            }
            // The kanji of the text, each once with all its dictionaries': in 漢字 too, unless a word's kanji there show it already
            for ((character, entries) in result.kanji.groupBy { it.character }) {
                val tags = Tags.expand(findTags, entries.associate { it.dictionary to it.tags.split(' ') })
                kanji(character, entries, tags, frequencies, if (tabs?.kanji == true && character !in wordKanji) ResultTabs.KANJI else "")
            }
            complete = true
        }

        /**
         * Result [index] from its [definition] on, until the definitions since [start] take
         * [budget] characters: false if they do, the result then ending there.
         */
        private fun StringBuilder.term(index: Int, term: TermGroup, start: Int = length, budget: Int = Int.MAX_VALUE): Boolean {
            if (definition == 0) header(index, term)
            val whole = definitions(term, start, budget)
            // Shown if the definitions are longer than the look's lines (LONG_RESULTS)
            append("</ol><button class=\"long-toggle\" aria-expanded=\"false\" onclick=\"toggleLong(this)\"></button>")
            if (whole && term.more.isNotEmpty()) more(index, term)
            conjugationsRow(term)
            wordsWithRow(term)
            if (examplesShown) examplesRow(term)
            append("</div>")
            return whole
        }

        /**
         * A closed "Conjugations" row, saying what kind of word it is and which form was looked
         * up ("godan verb · Past, negative"): opening it shows the word's conjugation table
         * ([ConjugationTable]), scrolled to that form, in bold. None for a word that doesn't
         * conjugate.
         */
        private fun StringBuilder.conjugationsRow(term: TermGroup) {
            val tables = ConjugationTable.of(term).ifEmpty { return }
            val found = ConjugationTable.find(tables, term)
            append("<details class=\"conjugations\" ontoggle=\"conjugationsOpened(this)\"><summary><span class=\"kanji-label\">Conjugations</span> ")
            append(Html.escape(tables.joinToString(" · ") { it.kind }))
            found?.let { append(" · <span class=\"form-looked-up\">").append(Html.escape(it.name)).append("</span>") }
            append("</summary>")
            append(ConjugationTable.html(tables, listOfNotNull(found?.text), card = false, pairs = ConjugationTable.pairs(term, tables))).append("</details>")
        }

        /**
         * A closed "Words with 勉強" row: opening it asks Hiroi for the other words with [term]'s
         * word in them (wordsWithOpened), which come as [wordsWith] (setWordsWith). None for a
         * word of one kana ([WordsWith.searched]).
         */
        private fun StringBuilder.wordsWithRow(term: TermGroup) {
            if (!WordsWith.searched(term.expression)) return
            append("<details class=\"words-with\" data-word=\"").append(Html.escape(term.expression)).append("\" ontoggle=\"wordsWithOpened(this)\">")
            append("<summary><span class=\"kanji-label\">Words with</span> <span lang=\"ja\">").append(Html.escape(term.expression))
            append("</span></summary><div class=\"words-with-body\">…</div></details>")
        }

        /** Result [index]'s [comment], which a tap edits as ✎ does; hidden without one, until setComment() gives it one */
        private fun StringBuilder.comment(index: Int, comment: String?) {
            append("<div class=\"comment\" id=\"comment$index\" role=\"button\" onclick=\"hiroi({type: 'comment', index: $index})\"")
            if (comment == null) append(" hidden")
            append('>').append(Html.escape(comment.orEmpty())).append("</div>")
        }

        /** Whether the results have an "Examples" row ([examplesRow]): if there are example sources */
        private val examplesShown by lazy { exampleSources().isNotEmpty() }

        /**
         * An "Examples" row, empty until it's been on screen for a moment: then the page asks
         * Hiroi for example sentences of [term]'s word and reading (watchExamples), which come as [examples]
         * (setExamples). It stays empty, so unseen, if there are none.
         */
        private fun StringBuilder.examplesRow(term: TermGroup) {
            append("<div class=\"examples\" data-word=\"").append(Html.escape(term.expression))
                .append("\" data-reading=\"").append(Html.escape(term.reading)).append("\"></div>")
        }

        /**
         * Found by meaning, [term]'s other entries ([TermGroup.more]): its whole entry, as a lookup
         * of the word shows it, folded under a button saying how many definitions of which
         * dictionaries they are. (Results found by meaning are shown whole, in sections, so the
         * results' rest ([rest]) never ends in one.)
         */
        private fun StringBuilder.more(index: Int, term: TermGroup) {
            val more = term.copy(entries = term.more, more = emptyList())
            val count = more.definitions.size
            if (count == 0) return
            val dictionaries = more.definitions.map { name(it.entry.dictionary) }.distinct().joinToString(", ")
            append("<button class=\"more-toggle\" aria-expanded=\"false\" aria-controls=\"more$index\" onclick=\"toggleMore(this)\">")
            append("Full entry: ").append(count).append(if (count == 1) " more definition" else " more definitions")
            append(" · ").append(Html.escape(dictionaries)).append("</button>")
            append("<ol class=\"definitions more\" id=\"more$index\" start=\"").append(term.definitions.size + 1).append("\" hidden>")
            val shown = definition
            definition = 0
            definitions(more)
            definition = shown
            append("</ol>")
        }

        private fun StringBuilder.header(index: Int, term: TermGroup) {
            val group = spellings[index]
            append("<div class=\"entry")
            if (group != null && group.first() != index) append(" unchosen")
            append('"')
            if (group != null) append(" data-spellings=\"").append(group.first()).append("\" data-index=\"").append(index).append('"')
            if (tabs != null) append(" data-tabs=\"").append(Html.escape(tabsOf(term).joinToString(" "))).append('"')
            append('>')
            if (group != null) spellingChoices(index, group) else tileSpellings[index]?.let { spellingChoices(index, it, tiles = true) }
            append("<div class=\"header\"><span class=\"headword\" lang=\"ja\">")
            // Grouped by term or related terms, a result can have several headwords, as in Yomitan.
            // Each one breaks inside only if it doesn't fit a line of its own, so a narrow panel moves the buttons instead.
            val kanji = cardKanji(term)
            term.headwords.joinTo(this, "<span class=\"separator\">・</span>") {
                "<span class=\"word\">" + headwordHtml(index, it, kanji) + "</span>"
            }
            append("</span><div class=\"actions\">")
            if (audio) {
                append("<button class=\"audio\" id=\"audio$index\" data-index=\"$index\" onclick=\"hiroi({type: 'playAudio', index: $index})\" ")
                append("oncontextmenu=\"hiroi({type: 'audioMenu', index: $index}); return false;\">🔊</button>")
            }
            if (comments != null) append("<button class=\"comment-edit\" aria-label=\"Comment\" onclick=\"hiroi({type: 'comment', index: $index})\">✎</button>")
            // Shown when the word has a note (or once one was added), like Yomitan's "view note" button.
            val hasNote = anki?.notes?.containsKey(term.expression) == true
            // Anki's card, with how many notes if there are several; long-pressed, the card dialog, as ＋'s is (to add it again)
            append("<button class=\"card icon open\" id=\"open$index\" aria-label=\"Open in Anki\" title=\"Open in Anki\" onclick=\"hiroi({type: 'openNote', index: $index})\"")
            if (cards) append(" data-index=\"$index\"")
            if (!hasNote) append(" style=\"display:none\"")
            append(">").append(ANKI_ICON).append("<span class=\"count\"></span></button>")
            if (cards) otherForms(index)
            // Long-pressed, the card's sentence is chosen first; that still works when a tap does nothing (blocked: already in Anki, or added)
            if (cards) append("<button class=\"card icon").append(if (checkingCards) " checking\" disabled" else "\"")
                .append(" id=\"card$index\" data-index=\"$index\" onclick=\"if (!this.classList.contains('blocked')) hiroi({type: 'addCard', index: $index, marks: marks($index)})\" ")
                .append("aria-label=\"＋ Anki\" title=\"＋ Anki\" oncontextmenu=\"if (!this.disabled) hiroi({type: 'editCard', index: $index, marks: marks($index)}); return false;\">")
                .append(ANKI_ADD_ICON).append("</button>")
            append(FOLD_BUTTON).append("</div></div>")
            headwordTags(term)
            if (term.inflections.isNotEmpty()) inflections(index, term.inflections)

            val tags = StringBuilder()
            val rule = wordRule(term.expression)
            if (rule != null) {
                tags.ruleTag(index, rule, term.expression)
            } else if (anki != null && anki.error == null) {
                when {
                    anki === AnkiStatus.ASKING -> tags.tag("not-anki asking", "not in Anki", id = "anki$index")
                    term.expression in anki.notes -> tags.tag("anki", "✓ in Anki", id = "anki$index")
                    else -> tags.tag("not-anki", "not in Anki", id = "anki$index")
                }
            }
            lookups(term.expression)?.takeIf { it.lookups > 1 }?.let { stats ->
                tags.tag("lookups", "${stats.lookups}×", details = "Looked up ${stats.lookups} times, the first on ${LookupHistory.date(stats.first)}")
            }
            tags.frequencyTags(termFrequencies(term), frequencies)
            tags.pronunciations(term)
            if (tags.isNotEmpty()) append("<div class=\"tags\">").append(tags).append("</div>")
            comments?.let { comment(index, it(term.expression, term.reading)) }
            kanjiOf(index, term)
            append("<ol class=\"definitions\" id=\"definitions$index\">")
        }

        /**
         * A ⚠ before the card button of a word with other forms ([LookupResult.otherForms]: 何時 of
         * いつ), shown when one of them is in Anki, which it says when tapped, so the word doesn't get
         * a second note by another spelling. Hidden until then: Anki's answer shows it (otherForms()).
         * Not when this spelling is in Anki itself (or has a rule), which its tag says (inAnki() hides it).
         */
        private fun StringBuilder.otherForms(index: Int) {
            val forms = result.otherForms(index)
            if (forms.isEmpty()) return
            fun inAnki(form: String) = !anki?.notes?.get(form).isNullOrEmpty() || wordRule(form)?.let { it.formOf == null } == true
            val inAnki = if (inAnki(result.terms[index].expression)) emptyList() else forms.filter(::inAnki)
            append("<span class=\"other-form\" id=\"forms$index\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\"")
            if (inAnki.isEmpty()) append(" hidden") else append(" data-details=\"").append(Html.escape(otherFormsDetails(inAnki))).append('"')
            append(">⚠︎</span>")
        }

        /**
         * The word's spellings in the results [group] (one word, written differently: いつ, 何時), the
         * one at [index] chosen; choosing another (spell()) shows its result instead, so its card,
         * audio and Anki note are that spelling's. In [tiles], it opens that spelling's tile instead
         * (spellTile()), which has its result.
         */
        private fun StringBuilder.spellingChoices(index: Int, group: List<Int>, tiles: Boolean = false) {
            append("<div class=\"spellings\" role=\"radiogroup\">")
            for (i in group) {
                append("<span class=\"spelling").append(if (i == index) " chosen" else "").append("\" role=\"radio\" aria-checked=\"").append(i == index)
                append("\" tabindex=\"0\" lang=\"ja\" data-spellings=\"").append(group.first()).append("\" data-index=\"").append(i).append("\" onclick=\"").append(if (tiles) "spellTile" else "spell").append("(this)\">")
                append(Html.escape(result.terms[i].expression)).append("</span>")
            }
            append("</div>")
        }

        /**
         * The tags of [term]'s headwords, from their entries' term tags, as Yomitan groups them
         * (groupTermTags): a tag for only some of the headwords says which they are when tapped.
         */
        private fun StringBuilder.headwordTags(term: TermGroup) {
            val byHeadword = term.headwords.indices.map { i ->
                val names = term.entries.filter { term.headwordIndex(it) == i }.groupBy({ it.dictionary }, { it.termTags })
                Tags.expand(findTags, names.mapValues { (_, tags) -> tags.flatMap { it.split(' ') } })
            }
            val grouped = LinkedHashMap<Tags.Tag, MutableList<Int>>()
            byHeadword.forEachIndexed { i, tags -> for (tag in tags) grouped.getOrPut(tag) { mutableListOf() } += i }
            if (grouped.isEmpty()) return
            append("<div class=\"tags headword-tags\">")
            for ((tag, indices) in grouped) {
                val only = if (indices.size < term.headwords.size) {
                    indices.joinToString("") { "<span class=\"tag-details-disambiguation\">" + Furigana.html(Furigana.distribute(term.headwords[it].expression, term.headwords[it].reading)) + "</span>" }
                } else {
                    null
                }
                tag(tag, only)
            }
            append("</div>")
        }

        /**
         * [term]'s pronunciations of its reading: a line per dictionary, its tag then each
         * pronunciation with its own tags, as Yomitan's pronunciation groups. Pitch accents in the
         * forms [pitchAccents] asks for (none without any), IPA as it is. In the tags' row, only the
         * first shows, in a purple pill without its dictionary or tags (with "+N" saying how many
         * more there are), until tapped it shows them all, a line each under the tags with their
         * dictionaries (morePronunciations()); tapped again, it's back to the one.
         */
        private fun StringBuilder.pronunciations(term: TermGroup) {
            val groups = Pronunciations.groups(term, pitches = pitchAccents.any).ifEmpty { return }
            val more = groups.sumOf { it.pronunciations.size } - 1
            append("<ul class=\"pronunciation-group-list\">")
            for ((g, group) in groups.withIndex()) {
                append("<li class=\"pronunciation-group\">")
                tag("pitch", name(group.dictionary), details = group.dictionary)
                append("<ul class=\"pronunciation-list\">")
                for ((p, pronunciation) in group.pronunciations.withIndex()) {
                    val first = g == 0 && p == 0
                    append(if (first) "<li class=\"pronunciation first\" role=\"button\" tabindex=\"0\" aria-label=\"All pronunciations\" aria-expanded=\"false\" onclick=\"morePronunciations(this)\"" else "<li class=\"pronunciation\"")
                    when (pronunciation) {
                        is Pronunciations.Pitch -> append(" data-pronunciation-type=\"pitch-accent\" lang=\"ja\">")
                        is Pronunciations.Transcription -> append(" data-pronunciation-type=\"phonetic-transcription\">")
                    }
                    for (tag in Tags.expand(findTags, group.dictionary, pronunciation.tags)) tag(tag)
                    when (pronunciation) {
                        is Pronunciations.Pitch -> append(Pronunciations.html(term.reading, pronunciation, pitchAccents))
                        is Pronunciations.Transcription -> append("<span class=\"pronunciation-text-container\">").append(Html.escape(pronunciation.ipa)).append("</span>")
                    }
                    if (first && more > 0) append("<span class=\"more\" data-more=\"+$more\">+$more</span>")
                    append("</li>")
                }
                append("</ul></li>")
            }
            append("</ul>")
        }

        /**
         * [term]'s definitions from [definition] on, until those since [start] take [budget]
         * characters (after at least one): false if they do.
         */
        private fun StringBuilder.definitions(term: TermGroup, start: Int = length, budget: Int = Int.MAX_VALUE): Boolean {
            val all = term.definitions
            while (definition < all.size) {
                if (definition > 0 && length - start >= budget) return false
                val item = all[definition]
                // For some of the headwords only, as Yomitan marks it ("見る only")
                val only = if (term.headwords.size > 1 && item.headwordIndices.size < term.headwords.size) {
                    item.headwordIndices.joinToString("、") { headwordLabel(term, it) } + " only"
                } else {
                    null
                }
                val tags = definitionTags(term)[definition].filter { !(compactTags && it.redundant) }
                // As in Yomitan, the dictionary of a definition after one of its own repeats it
                val dictionaryTag = !compactTags || all.subList(0, definition).none { it.entry.dictionary == item.entry.dictionary }
                definition(item.entry, tags, dictionaryTag, media, only, tabOf(item.entry.dictionary), term)
                used += item.entry.dictionary
                definition++
            }
            return true
        }
    }

    /**
     * The inflections from the dictionary form to the text, as Yomitan shows them (« -て « -いる);
     * tapping one shows what it means under them, as Yomitan describes it.
     */
    private fun StringBuilder.inflections(index: Int, names: List<String>) {
        val boxes = StringBuilder()
        append("<div class=\"inflections\">")
        names.withIndex().joinTo(this, " « ", "« ") { (k, name) ->
            val description = Deinflector.description(name) ?: return@joinTo Html.escape(name)
            val id = "inflection$index-$k"
            boxes.append("<div class=\"inflection-info\" id=\"").append(id).append("\" hidden><div class=\"inflection-name\">")
                .append(Html.escape(name)).append("</div><div class=\"inflection-text\">").append(Html.escape(description)).append("</div></div>")
            "<span class=\"inflection\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" aria-controls=\"$id\" onclick=\"inflection(this, '$id')\">${Html.escape(name)}</span>"
        }
        append("</div>")
        if (boxes.isNotEmpty()) append("<div class=\"inflection-infos\">").append(boxes).append("</div>")
    }

    /** The kanji of [term]'s word that get a card ([KanjiCards.characters]) */
    private fun cardKanji(term: TermGroup): List<String> = KanjiCards.characters(term, kanjiParts())

    /**
     * [headword] of result [index] with furigana, each of its kanji that has a card ([kanji], as
     * [cardKanji] has them) a button that opens that card under the tags ([kanjiOf]) in place of
     * the one open, or closes it.
     */
    private fun headwordHtml(index: Int, headword: Headword, kanji: List<String>): String =
        Furigana.distribute(headword.expression, headword.reading).joinToString("") { segment ->
            val text = buildString {
                var i = 0
                while (i < segment.text.length) {
                    val character = String(Character.toChars(segment.text.codePointAt(i)))
                    i += character.length
                    val card = kanji.indexOf(character)
                    if (card < 0) {
                        append(Html.escape(character))
                    } else {
                        append("<span class=\"kanji-link\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" aria-controls=\"kanji$index-$card\" ")
                        append("onclick=\"toggleKanji(this, event)\">").append(Html.escape(character)).append("</span>")
                    }
                }
            }
            if (segment.reading == null) text else "<ruby>$text<rt>${Html.escape(segment.reading)}</rt></ruby>"
        }

    /**
     * The kanji of [term]'s word ([cardKanji]), one at a time under its tags once it's tapped in the headword ([headwordHtml]):
     * what its kanji dictionaries say of each, as one ([kanjiCombined]) or each on its own
     * ([kanjiDictionary]), the frequency dictionaries' ranks, and its parts
     */
    private fun StringBuilder.kanjiOf(index: Int, term: TermGroup) {
        val characters = cardKanji(term)
        if (characters.isEmpty()) return
        append("<div class=\"kanji-breakdown\" id=\"kanji$index\">")
        for ((k, character) in characters.withIndex()) {
            append("<div class=\"kanji-card\" id=\"kanji$index-$k\" hidden><div class=\"kanji-character\" lang=\"ja\">").append(Html.escape(character)).append("</div><div>")
            val entries = term.kanji.filter { it.character == character }
            val deck = deckWords(character)
            if (entries.isNotEmpty()) {
                if (kanjiEach) for (kanji in entries) kanjiDictionary(KanjiCards.info(kanji), deck)
                else kanjiCombined(character, entries, deck)
                kanjiRanks(entries)
            }
            kanjiParts(character)
            deckWordsRow(character, deck)
            strokesRow(character)
            append("</div></div>")
        }
        append("</div>")
    }

    /**
     * What the kanji dictionaries' [entries] say of [character], as one ([KanjiCards.combine]):
     * each one's meanings, the readings once with their share of words, the numbers, the words
     * written with it (those in your [deck] marked) and the notes
     */
    private fun StringBuilder.kanjiCombined(character: String, entries: List<KanjiEntry>, deck: List<Pair<String, Int>>) {
        val combined = KanjiCards.combine(entries.map(KanjiCards::info), character, kanjiParts()?.has(character) == true)
        for ((dictionary, meanings) in combined.meanings) {
            append("<div class=\"kanji-dictionary\">")
            tag("dictionary", name(dictionary), details = dictionaryDetails(dictionary, kanji = true), title = true)
            append(" ").append(Html.escape(meanings.joinToString(", "))).append("</div>")
        }
        val readings = listOf("On" to combined.on, "Kun" to combined.kun).filter { it.second.isNotEmpty() }
        if (readings.isNotEmpty()) {
            append("<div class=\"kanji-readings\" lang=\"ja\">")
            readings.joinTo(this, " · ") { (label, list) -> "<span class=\"kanji-label\">$label</span> " + kanjiReadings(list) }
            append("</div>")
        }
        if (combined.inWords.isNotEmpty()) {
            append("<div class=\"kanji-readings\" lang=\"ja\"><span class=\"kanji-label\">").append(if (readings.isEmpty()) "Readings" else "Also in words")
            append("</span> ").append(kanjiReadings(combined.inWords)).append("</div>")
        }
        if (combined.numbers.isNotEmpty()) append("<div class=\"kanji-numbers\">").append(combined.numbers.joinToString(" · ") { Html.escape(it) }).append("</div>")
        kanjiWordsAndNotes(combined.words, combined.notes, deck)
    }

    /** What one kanji dictionary ([info]) says of a kanji, as Yomitan shows each: its meanings by its name, readings, numbers, words (those in your [deck] marked) and notes */
    private fun StringBuilder.kanjiDictionary(info: KanjiCards.Info, deck: List<Pair<String, Int>>) {
        append("<div class=\"kanji-dictionary\">")
        tag("dictionary", name(info.dictionary), details = dictionaryDetails(info.dictionary, kanji = true), title = true)
        if (info.meanings.isNotEmpty()) append(" ").append(Html.escape(info.meanings.joinToString(", ")))
        append("</div>")
        // JPDB's readings in words are none of on and kun
        val readings = listOf("On" to KanjiCards.ON, "Kun" to KanjiCards.KUN, "Readings" to KanjiCards.USAGE)
            .map { (label, kind) -> label to info.readings.filter { it.kind == kind } }.filter { it.second.isNotEmpty() }
        if (readings.isNotEmpty()) {
            append("<div class=\"kanji-readings\" lang=\"ja\">")
            readings.joinTo(this, " · ") { (label, list) -> "<span class=\"kanji-label\">$label</span> " + kanjiReadings(list.map { KanjiCards.Readings(listOf(it.text), it.shareText) }) }
            append("</div>")
        }
        if (info.stats.isNotEmpty()) append("<div class=\"kanji-numbers\">").append(info.stats.joinToString(" · ") { Html.escape(it.second) }).append("</div>")
        kanjiWordsAndNotes(info.words, info.notes, deck)
    }

    /**
     * The words written with a kanji, the commonest first ([commonestFirst]), a tap looking the
     * whole word up (not from the letter tapped, as in a definition), those in your [deck]
     * underlined in their marks' colour, as in "In your deck"; and labelled notes ("漢字分解 扌 員")
     */
    private fun StringBuilder.kanjiWordsAndNotes(words: List<String>, notes: List<Pair<String, String>>, deck: List<Pair<String, Int>>) {
        if (words.isNotEmpty()) {
            val colors = deck.toMap()
            append("<div class=\"kanji-words\" lang=\"ja\"><span class=\"kanji-label\">Words</span> ")
            for ((i, word) in commonestFirst(words).withIndex()) {
                if (i > 0) append("、")
                append("<span class=\"kanji-word")
                colors[word]?.let { append(" in-deck\" style=\"border-bottom-color: ").append(String.format("#%06X", it and 0xFFFFFF)) }
                append("\" data-query=\"").append(Html.escape(word)).append("\">").append(Html.escape(word)).append("</span>")
            }
            append("</div>")
        }
        for ((label, text) in notes) {
            append("<div class=\"kanji-numbers\" lang=\"ja\"><span class=\"kanji-label\">").append(Html.escape(label)).append("</span> ").append(Html.escape(text)).append("</div>")
        }
    }

    /** The frequency dictionaries' ranks of a kanji, once: every kanji dictionary's entry ([entries]) has them all */
    private fun StringBuilder.kanjiRanks(entries: List<KanjiEntry>) {
        val ranks = entries.flatMap { it.frequencies }.distinctBy { it.first }
        if (ranks.isNotEmpty()) append("<div class=\"kanji-numbers\">").append(ranks.joinToString(" · ") { (dictionary, f) -> Html.escape("${name(dictionary)} ${f.display}") }).append("</div>")
    }

    /** Readings as a list: one reading's ways of writing it together (そこ.なう・そこ.ねる), then its share of words */
    private fun kanjiReadings(list: List<KanjiCards.Readings>): String = list.joinToString("、") { reading ->
        Html.escape(reading.texts.joinToString("・")) + (reading.share?.let { " <span class=\"kanji-share\">${Html.escape(it)}</span>" } ?: "")
    }

    /**
     * A result as a tile (its reading, its word, its glosses: first the one with [words], what
     * its definitions were searched for, if they were), darker for a common word; what follows,
     * up to two closing divs, is shown in its place once it's tapped.
     */
    private fun StringBuilder.tile(index: Int, term: TermGroup, frequencies: Frequencies, words: List<String>) {
        tileHead(index, term, frequencies, words, "openTile($index)")
        append("<div class=\"tile-full\">")
    }

    /**
     * A tile's top, the part that shows until it's opened, with [onclick]: [term]'s reading,
     * word and glosses ([tile]); outlined if it's what was [typed] itself, with its [note] (the
     * form typed) before the glosses; [tabs]: those it shows in, for a tile without its result,
     * whose result would say. Its tile's div stays open.
     */
    private fun StringBuilder.tileHead(
        index: Int,
        term: TermGroup,
        frequencies: Frequencies,
        words: List<String>,
        onclick: String,
        typed: Boolean = false,
        note: String? = null,
        tabs: List<String>? = null,
    ) {
        val ranks = term.meta.filter { it.dictionary !in frequencies.occurrenceBased }.mapNotNull { Yomitan.frequency(it, term.reading)?.value }
        val common = ranks.isNotEmpty() && ranks.min() <= COMMON_RANK
        val glosses = term.entries.take(TILE_ENTRIES).flatMap { Meanings.glosses(it.glossary) }.distinct()
        val matching = if (words.isEmpty()) null else glosses.firstOrNull { gloss ->
            val its = Meanings.words(gloss)
            words.dropLast(1).all { it in its } && its.any { it.startsWith(words.last()) }
        }
        val gloss = listOfNotNull(note, (listOfNotNull(matching) + glosses.filter { it != matching }).take(2).joinToString("; ")).joinToString(" · ")
        append("<div class=\"tile").append(if (common) " common" else "").append(if (typed) " typed" else "")
        // The typed word's tile has no result inside, which is below; its id is the tile's of a result that has one
        if (!typed) append("\" id=\"tile$index")
        if (tabs != null) append("\" data-tabs=\"").append(Html.escape(tabs.joinToString(" ")))
        append("\"><div class=\"tile-head\" onclick=\"").append(onclick).append("\">")
        append("<div class=\"tile-reading\" lang=\"ja\">").append(if (term.reading != term.expression) Html.escape(term.reading) else "&nbsp;").append("</div>")
        append("<div class=\"tile-word\" lang=\"ja\">").append(Html.escape(term.expression)).append("</div>")
        append("<div class=\"tile-gloss\">").append(Html.escape(gloss)).append("</div></div>")
    }

    /** A headword as it's told apart from the others: its spelling, or its reading where the spellings are the same. */
    private fun headwordLabel(term: TermGroup, index: Int): String {
        val headword = term.headwords[index]
        return if (term.headwords.count { it.expression == headword.expression } > 1) headword.reading else headword.expression
    }

    /** Each headword's frequencies (for its reading); with several headwords, each says which it's for. */
    private fun termFrequencies(term: TermGroup): List<ListFrequency> = term.headwords.indices.flatMap { i ->
        val headword = term.headwords[i]
        // A word written in kana has only ranks in kana: they're its spelling's
        val kanji = headword.expression.any(Japanese::isKanji)
        term.meta.filter { it.expression == headword.expression }.mapNotNull { meta ->
            Yomitan.frequency(meta, headword.reading)?.let { frequency ->
                val shown = if (term.headwords.size > 1) frequency.copy(display = "${headwordLabel(term, i)} ${frequency.display}") else frequency
                ListFrequency(meta.dictionary, shown, kanji && frequency.inKana)
            }
        }
    }

    /** A frequency list's value for a tag; [inKana]: a rank of a word with kanji written in kana (㋕), not of its spelling */
    private class ListFrequency(val dictionary: String, val frequency: Yomitan.Frequency, val inKana: Boolean = false)

    /**
     * A definition of [entry] with its [tags], and its dictionary's if [dictionaryTag]; [tab]: its
     * dictionary's, if the page has tabs. Its word is shown where it writes a mark for it
     * ([HeadwordMark.fill]), which [term]'s word classes help with.
     */
    private fun StringBuilder.definition(
        entry: TermEntry,
        tags: List<Tags.Tag>,
        dictionaryTag: Boolean,
        media: (String, String) -> DictionaryMedia?,
        only: String? = null,
        tab: String? = null,
        term: TermGroup? = null,
    ) {
        // Collapsible as Yomitan's: to its first lines, with a button for the rest; unless forced, only
        // if it has more (the page's checkCollapsible() measures it), so "collapse-check" until then
        val collapse = when (collapsibleOf[entry.dictionary]) {
            "expanded" -> "collapse-check"
            "collapsed" -> "collapse-check collapsed"
            "force-expanded" -> "collapsible"
            "force-collapsed" -> "collapsible collapsed"
            else -> null
        }
        append("<li")
        if (collapse != null) append(" class=\"").append(collapse).append('"')
        if (tab != null) append(" data-tab=\"").append(Html.escape(tab)).append('"')
        append("><div class=\"definition-tags\">")
        if (only != null) tag("only", only)
        for (tag in tags) tag(tag)
        if (dictionaryTag) tag("dictionary", name(entry.dictionary), details = dictionaryDetails(entry.dictionary), title = true)
        append("</div><div class=\"glossary\" lang=\"en\" data-dictionary=\"").append(Html.escape(entry.dictionary)).append("\">")
        // Each item with its place in the glossary, for marking part of it (MARKS)
        val glossary = marksOf[entry.dictionary]?.fill(entry.glossary, entry.expression, term != null && HeadwordMark.inflects(term, entry.expression), existingForms) ?: entry.glossary
        val items = JSONArray(glossary).let { array -> (0 until array.length()).map { it to StructuredHtml.item(array.get(it)) { path -> media(entry.dictionary, path) } } }
            .filter { it.second.isNotEmpty() }
        if (items.size == 1) {
            append("<div class=\"glossary-item\" data-item=\"").append(items.single().first).append("\">").append(items.single().second).append("</div>")
        } else {
            items.joinTo(this, "", "<ul class=\"glossary-items\">", "</ul>") { (i, html) -> "<li class=\"glossary-item\" data-item=\"$i\">$html</li>" }
        }
        append("</div>")
        if (collapse != null) {
            append("<button class=\"expand\" aria-label=\"Show all\" aria-expanded=\"").append(!collapse.endsWith("collapsed")).append("\" onclick=\"toggleCollapsed(this)\"></button>")
        }
        append("</li>")
    }

    /**
     * One tag per dictionary with all its values, as Yomitan groups them; or, with
     * [Frequencies.average] and more than one list of ranks, one rank tag ([RANK_ICON] and the
     * harmonic mean of each list's lowest value), which tapped shows the lists' own tags after it
     * (moreTags()), and a − while they show. A word with kanji has the mean of its spelling's
     * ranks, and beside it that of its ranks in kana if that's lower than its spelling's in the
     * same lists (上手い "1739 · 535㋕": it's mostly written うまい).
     */
    private fun StringBuilder.frequencyTags(list: List<ListFrequency>, frequencies: Frequencies, kanji: Boolean = false) {
        val byDictionary = list.groupBy { it.dictionary }
        val each = buildString {
            for ((dictionary, values) in byDictionary) {
                tag("frequency", name(dictionary), Html.escape(values.map { it.frequency.display }.distinct().joinToString(", ")), details = frequencyDetails(dictionary, kanji))
            }
        }
        if (frequencies.average) {
            val lists = byDictionary.filterKeys { it !in frequencies.occurrenceBased }.values
            fun lowest(values: List<ListFrequency>, inKana: Boolean) = values.filter { it.inKana == inKana }.mapNotNull { it.frequency.value?.takeIf { v -> v > 0 } }.minOrNull()
            fun mean(ranks: List<Int>) = ranks.takeIf { it.isNotEmpty() }?.let(Yomitan::harmonicMean)
            // A mean of one rank would only be that list's
            if (lists.count { values -> values.any { (it.frequency.value ?: 0) > 0 } } > 1) {
                val written = mean(lists.mapNotNull { lowest(it, inKana = false) })
                // Lower than the spelling's in the same lists (only some rank words in kana), it's mostly written in kana
                val kanaLists = lists.filter { lowest(it, inKana = true) != null }
                val inKana = mean(kanaLists.mapNotNull { lowest(it, inKana = true) })
                    ?.takeIf { kana -> mean(kanaLists.mapNotNull { lowest(it, inKana = false) })?.let { kana < it } ?: true }
                append("<span class=\"tag frequency average\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" onclick=\"moreTags(this)\">")
                append("<span class=\"label\" role=\"img\" aria-label=\"Rank\">").append(RANK_ICON).append("</span><span class=\"value\">")
                if (written != null) append(written)
                if (written != null && inKana != null) append("<span class=\"kana-rank\"> · ")
                if (inKana != null) append(inKana).append("<span role=\"img\" aria-label=\" in kana\">").append(Yomitan.KANA_MARK).append("</span>")
                if (written != null && inKana != null) append("</span>")
                append("</span><span class=\"more\">−</span></span>")
                append("<span class=\"more-tags\" hidden>").append(each).append("</span>")
                return
            }
        }
        append(each)
    }

    /**
     * A kanji of the text ([character]), as a word's kanji card has it ([kanjiOf]): what its kanji
     * dictionaries' [entries] say of it as one ([kanjiCombined]), or each on its own if they're
     * shown so ([kanjiEach]); its parts, your words with it and its strokes; then, from several
     * dictionaries, what each says on its own ([kanjiDictionary]). Their [tags] and frequencies
     * once; [tabs]: the tabs it shows in besides All, if the page has tabs.
     */
    private fun StringBuilder.kanji(character: String, entries: List<KanjiEntry>, tags: List<Tags.Tag>, frequencies: Frequencies, tabs: String? = null) {
        append("<div class=\"entry kanji\"")
        if (tabs != null) append(" data-tabs=\"").append(Html.escape(tabs)).append('"')
        append("><div class=\"header\"><span class=\"character\" lang=\"ja\">")
        append(Html.escape(character)).append("</span>").append(FOLD_BUTTON).append("</div><div class=\"tags\">")
        for (tag in tags) tag(tag)
        frequencyTags(entries.flatMap { it.frequencies }.distinct().map { (dictionary, frequency) -> ListFrequency(dictionary, frequency) }, frequencies, kanji = true)
        append("</div>")
        // A kanji no dictionary has (only its parts are known) has no dictionary's entry
        val known = entries.filter { it.dictionary.isNotEmpty() }
        val deck = deckWords(character)
        if (known.isNotEmpty()) {
            append("<div class=\"kanji-summary\">")
            if (kanjiEach) for (kanji in known) kanjiDictionary(KanjiCards.info(kanji), deck)
            else kanjiCombined(character, known, deck)
            append("</div>")
        }
        kanjiParts(character)
        deckWordsRow(character, deck)
        strokesRow(character)
        if (!kanjiEach && known.size > 1) {
            append("<div class=\"kanji-dictionaries\">")
            for (kanji in known) {
                append("<div class=\"kanji-each\">")
                kanjiDictionary(KanjiCards.info(kanji), deck)
                append("</div>")
            }
            append("</div>")
        }
        append("</div>")
    }

    /**
     * "In your deck": your [words] in Anki with [character] ([deckWords]), the best known first,
     * each underlined in its marks' colour; a tap looks one up, as a word in a definition. The
     * first [DECK_WORDS], the rest folded.
     */
    private fun StringBuilder.deckWordsRow(character: String, words: List<Pair<String, Int>>) {
        kanjiPageRow(character, words.isNotEmpty())
        if (words.isEmpty()) return
        fun StringBuilder.word(word: String, color: Int) {
            append("<span class=\"deck-word\" lang=\"ja\" data-query=\"").append(Html.escape(word)).append("\" style=\"border-bottom-color: ")
                .append(String.format("#%06X", color and 0xFFFFFF)).append("\">").append(Html.escape(word)).append("</span> ")
        }
        append("<div class=\"kanji-deck\"><span class=\"kanji-label\">In your deck</span> ").append(words.size).append(" ")
        for ((word, color) in words.take(DECK_WORDS)) word(word, color)
        if (words.size > DECK_WORDS) {
            append("<details class=\"used-in-more\"><summary>+").append(words.size - DECK_WORDS).append("</summary>")
            for ((word, color) in words.drop(DECK_WORDS)) word(word, color)
            append("</details>")
        }
        append("</div>")
    }

    /**
     * "Kanji page N3 · ● Mature": where the kanji page has [character], the section of its grid
     * ([KanjiLevels.sectionOf]; [inDeck]: whether your words have it) and the rule it's coloured
     * by there ([kanjiRule]), in its colour. Nothing if it's in neither.
     */
    private fun StringBuilder.kanjiPageRow(character: String, inDeck: Boolean) {
        val section = KanjiLevels.sectionOf(character, inDeck)
        val rule = kanjiRule(character)
        if (section == null && rule == null) return
        append("<div class=\"kanji-place\"><span class=\"kanji-label\">Kanji page</span> ")
        if (section != null) append(Html.escape(section))
        if (section != null && rule != null) append(" · ")
        if (rule != null) {
            append("<span style=\"color: ").append(String.format("#%06X", rule.second and 0xFFFFFF)).append("\">●</span> ").append(Html.escape(rule.first))
        }
        append("</div>")
    }

    /**
     * What [character] is built from ("Parts 亻(人) + 動") and the kanji built with it ("Used in",
     * the commonest first, the rest folded), each a link to that kanji's card.
     */
    private fun StringBuilder.kanjiParts(character: String) {
        val data = kanjiParts() ?: return
        val parts = data.parts(character)
        val usedIn = data.usedIn(character)
        if (parts.isEmpty() && usedIn.isEmpty()) return
        append("<div class=\"kanji-parts\" lang=\"ja\">")
        if (parts.isNotEmpty()) {
            append("<div><span class=\"kanji-label\">Parts</span> ")
            parts.joinTo(this, " + ") { kanjiLink(it.kanji, it.label) }
            append("</div>")
        }
        if (usedIn.isNotEmpty()) {
            append("<div><span class=\"kanji-label\">Used in</span> ")
            usedIn.take(KanjiCards.USED_IN).joinTo(this, " ") { kanjiLink(it, it) }
            if (usedIn.size > KanjiCards.USED_IN) {
                append(" <details class=\"used-in-more\"><summary>+").append(usedIn.size - KanjiCards.USED_IN).append("</summary>")
                usedIn.drop(KanjiCards.USED_IN).joinTo(this, " ") { kanjiLink(it, it) }
                append("</details>")
            }
            append("</div>")
        }
        append("</div>")
    }

    /**
     * A closed "Strokes 13" row: opening it asks Hiroi for [character]'s stroke order and tree
     * (strokesOpened), which come as [kanjiStrokes] (setStrokes); none if they aren't known.
     */
    private fun StringBuilder.strokesRow(character: String) {
        val kanji = kanjiStrokes()?.get(character) ?: return
        append("<details class=\"kanji-strokes\" data-character=\"").append(Html.escape(character)).append("\" ontoggle=\"strokesOpened(this)\">")
        append("<summary><span class=\"kanji-label\">Strokes</span> ").append(kanji.strokes.size).append("</summary><div class=\"strokes-body\"></div></details>")
    }

    /**
     * What opening [character]'s "Strokes" shows ([strokesRow]), as HTML: its strokes drawn one
     * after another, with their numbers (tapping them draws them again), and the tree of its
     * parts, as Akebi's: the parts without parts of their own in a row at the bottom, each one
     * above the parts it's made of. Tapping a part shows its strokes; tapping it again looks it
     * up. Null if its strokes aren't known.
     */
    fun kanjiStrokes(character: String): String? {
        val kanji = kanjiStrokes()?.get(character) ?: return null
        val tree = kanji.tree.parts.isNotEmpty()
        return KanjiDrawings.strokeOrder(kanji, animated = true) + (if (tree) KanjiDrawings.tree(kanji, interactive = true) else "") +
            "<div class=\"strokes-hint\">" +
            (if (tree) "Tap a part to see its strokes, again to look it up; tap the strokes to draw them again." else "Tap the strokes to draw them again.") +
            "</div>"
    }

    /**
     * What opening [word]'s "Words with" shows ([wordsWithRow]), as HTML: the [words] that start
     * with it (勉強…), end with it (…勉強) and have it inside (…勉強…), in a line each, those
     * without any left out; a tap on one looks it up, as a word in a definition. A line with more
     * than [limit] shows that many and "All ›", which searches them all ([WILDCARDS]).
     */
    fun wordsWith(word: String, words: WordsWith, limit: Int): String {
        val html = StringBuilder()
        for ((pattern, list) in listOf("$word*" to words.starting, "*$word" to words.ending, "**$word**" to words.inside)) {
            if (list.isEmpty()) continue
            html.append("<div class=\"words-with-line\" lang=\"ja\"><span class=\"kanji-label\">")
                .append(Html.escape(pattern.replace("**", "…").replace("*", "…"))).append("</span> ")
            for (headword in list.take(limit)) {
                html.append("<span class=\"word-with\" data-query=\"").append(Html.escape(headword.expression)).append("\">")
                    .append(Html.escape(headword.expression)).append("</span> ")
            }
            if (list.size > limit) html.append("<span class=\"words-with-all\" role=\"button\" lang=\"en\" data-wildcard=\"").append(Html.escape(pattern)).append("\">All ›</span>")
            html.append("</div>")
        }
        return html.ifEmpty { html.append("<div class=\"words-with-line\">No other words have it.</div>") }.toString()
    }

    /**
     * What a result's "Examples" shows, as HTML: Immersion Kit's first example, if it has one,
     * and the others hidden, shown one by one with "More examples" (moreExamples), taking turns
     * between the sources ([results], in order); nothing if no source has one. A source that
     * couldn't be asked is left out, as one without examples. Each with its furigana (else the
     * word in bold), its translation, a 🔊 for its recording, its picture (setExampleImage), and
     * where it's from (without links, which would leave the results).
     */
    fun examples(results: List<Pair<String, Result<List<Example>>>>, corpus: String = ""): String = buildString {
        val lists = results.mapNotNull { (_, result) -> result.getOrNull()?.takeIf { it.isNotEmpty() } }
        val first = lists.firstOrNull { it.first().source == ExampleSentences.IMMERSION_KIT }?.first()
        val others = lists.map { list -> list.filter { it !== first } }
        val rest = (0 until (others.maxOfOrNull { it.size } ?: 0)).flatMap { i -> others.mapNotNull { it.getOrNull(i) } }
        first?.let { example(it, hidden = false) }
        rest.forEach { example(it, hidden = true) }
        if (rest.isNotEmpty()) {
            append("<button class=\"example-more\" onclick=\"moreExamples(this)\">").append(if (first == null && corpus.isEmpty()) "Examples" else "More examples")
            append(" (").append(rest.size).append(")</button>")
        }
        append(corpus)
    }

    /** A way of grouping a word's examples on the phone: by the particle right after it, or [before] it; its [groups], with the [firsts] of each shown */
    class CorpusSide(val before: Boolean, val groups: List<ExampleCorpus.Group>, val firsts: Map<String?, List<Example>>)

    /**
     * A word's examples from the sentences on the phone, for [examples]: a button saying how many
     * there are, which opens them in groups by the particle right after the word (〜は) or,
     * switched, before it (は〜, as Akebi groups them), [sides] in that order. Each group has its
     * share of them all, its first examples and a button for more (moreGroupExamples), which
     * Hiroi adds ten at a time (addExamples).
     */
    fun corpusExamples(sides: List<CorpusSide>): String = buildString {
        val total = sides.firstOrNull()?.groups?.sumOf { it.count } ?: 0
        if (total == 0) return ""
        append("<div class=\"example-corpus\"><button class=\"example-more example-open\" aria-expanded=\"false\" onclick=\"toggleCorpus(this)\">Tatoeba: ")
            .append(total).append(if (total == 1) " sentence" else " sentences").append("</button><div class=\"example-sides\" hidden>")
        if (sides.size > 1) {
            append("<div class=\"example-switch\" role=\"tablist\">")
            for ((i, side) in sides.withIndex()) {
                append("<button role=\"tab\" aria-selected=\"").append(i == 0).append("\" data-side=\"").append(sideName(side.before))
                    .append("\" onclick=\"switchExampleSide(this)\">").append(if (side.before) "Particle before" else "Particle after").append("</button>")
            }
            append("</div>")
        }
        for ((i, side) in sides.withIndex()) {
            append("<div class=\"example-groups\" data-side=\"").append(sideName(side.before)).append("\"").append(if (i > 0) " hidden" else "").append(">")
            for (group in side.groups) {
                val shown = side.firsts[group.particle].orEmpty()
                append("<div class=\"example-group\" data-particle=\"").append(Html.escape(group.particle.orEmpty())).append("\">")
                append("<div class=\"example-group-label\">")
                when {
                    group.particle == null -> append("Other")
                    side.before -> append("<span lang=\"ja\">").append(Html.escape(group.particle)).append("〜</span>")
                    else -> append("<span lang=\"ja\">〜").append(Html.escape(group.particle)).append("</span>")
                }
                append(" <span class=\"example-share\">").append(group.count).append(" · ")
                    .append(String.format(Locale.ROOT, "%.1f%%", group.count * 100.0 / total)).append("</span></div>")
                shown.forEach { example(it, hidden = false) }
                val left = group.count - shown.size
                if (left > 0) append("<button class=\"example-more\" onclick=\"moreGroupExamples(this)\">More (").append(left).append(")</button>")
                append("</div>")
            }
            append("</div>")
        }
        append("</div></div>")
    }

    private fun sideName(before: Boolean) = if (before) "before" else "after"

    /** More examples of a group of [corpusExamples], for addExamples */
    fun examplePage(examples: List<Example>): String = buildString { examples.forEach { example(it, hidden = false) } }

    /** [example] for [examples], [hidden] until "More examples" shows it; its picture a thumbnail beside it, a tap shows it whole (viewExampleImage) */
    private fun StringBuilder.example(example: Example, hidden: Boolean) {
        append("<div class=\"example\"").append(if (hidden) " hidden" else "").append(">")
        example.image?.let {
            append("<div class=\"example-image\" role=\"button\" aria-label=\"Picture\" data-url=\"").append(Html.escape(it)).append("\" onclick=\"viewExampleImage(this)\"></div>")
        }
        append("<div class=\"example-sentence\" lang=\"ja\">")
        append(ExampleSentences.sentenceHtml(example))
        example.audio?.let { append(" <button class=\"example-audio\" data-url=\"").append(Html.escape(it)).append("\" onclick=\"hiroi({type: 'playExample', url: this.dataset.url})\">🔊</button>") }
        append("</div>")
        if (example.translation.isNotEmpty()) append("<div class=\"example-translation\">").append(Html.escape(example.translation)).append("</div>")
        append("<div class=\"example-credit\">").append(example.credit.replace(Regex("</?a\\b[^>]*>"), "")).append("</div></div>")
    }

    /** [label], a link to [kanji]'s card (a part without a character has none) */
    private fun kanjiLink(kanji: String?, label: String): String =
        if (kanji == null) Html.escape(label) else "<span class=\"link\" data-kanji=\"${Html.escape(kanji)}\">${Html.escape(label)}</span>"

    /**
     * A tag like Yomitan's: a coloured label, optionally followed by a value (frequency, pitch).
     * Tapping one with [details] shows them as a tag's notes are shown (showTag); with [title] they're its title too, as Yomitan's dictionary tags have them.
     */
    private fun StringBuilder.tag(kind: String, label: String, valueHtml: String? = null, id: String? = null, details: String? = null, title: Boolean = false) {
        append("<span class=\"tag $kind\"")
        if (id != null) append(" id=\"").append(id).append('"')
        if (details != null) {
            if (title) append(" title=\"").append(Html.escape(details)).append('"')
            append(" data-details=\"").append(Html.escape(details)).append("\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"")
        }
        append("><span class=\"label\">").append(Html.escape(label)).append("</span>")
        if (valueHtml != null) append("<span class=\"value\">").append(valueHtml).append("</span>")
        append("</span>")
    }

    /**
     * The Anki tag of a word whose note a mark rule matches: "✓ Mature" in the rule's colour,
     * with the note's memory level as dots (●●●○○○) and "due" when it is; tapped, the rule's
     * search, the note's spelling if it's the other kana and what's known of its memory. The marks
     * know it from the last sync, so it doesn't wait for Anki, and inAnki() leaves it as it is.
     * A word that's only another spelling of a note's word ([WordRule.formOf]) isn't a note of
     * its own: plainer, "● Learning · 解す", the dot in the rule's colour, and Anki saying the word
     * has a note after all (one added since the sync) makes it "✓ in Anki".
     */
    private fun StringBuilder.ruleTag(index: Int, rule: WordRule, word: String) {
        val name = if (rule.name.length <= RULE_NAME_MAX) rule.name else rule.name.take(RULE_NAME_MAX - 1).trimEnd() + "…"
        val memory = rule.memory
        val details = buildString {
            append("In Anki").append(if (rule.formOf != null) " as ${rule.formOf}" else "").append(", marked ").append(rule.name)
            if (rule.query.isNotBlank()) append(": ").append(rule.query)
            rule.formOf?.let { append("\n").append(word).append(" is one of its other spellings") }
            rule.note?.let { append("\nThe note is ").append(it).append(", in the other kana") }
            if (memory != null) append('\n').append(memory.details())
        }
        val rgb = rule.color and 0xFFFFFF
        if (rule.formOf != null) {
            append("<span class=\"tag anki-form\" id=\"anki").append(index).append("\" data-details=\"").append(Html.escape(details))
            append("\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\"><span class=\"dot\" aria-hidden=\"true\" style=\"color: ")
            append(String.format("#%06X", rgb)).append("\">●</span> ").append(Html.escape(name)).append(" · <span lang=\"ja\">").append(Html.escape(rule.formOf)).append("</span>")
            memoryLevel(memory)
            append("</span></span>")
            return
        }
        // Dark text on a light colour, as on the marks' own swatches
        val light = 0.299 * (rgb shr 16) + 0.587 * (rgb shr 8 and 0xFF) + 0.114 * (rgb and 0xFF) > 160
        append("<span class=\"tag anki rule\" id=\"anki").append(index).append("\" data-details=\"").append(Html.escape(details))
        append("\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\" style=\"background: ")
        append(String.format("#%06X", rgb)).append(if (light) "; color: #000" else "").append("\">✓ ").append(Html.escape(name))
        memoryLevel(memory)
        append("</span></span>")
    }

    /** The note's memory level as dots (●●●○○○) and "due" when it is, in its Anki tag */
    private fun StringBuilder.memoryLevel(memory: NoteMemory?) {
        memory?.level?.let { level ->
            val count = NoteMemory.LEVEL_DAYS.size
            append("<span class=\"level\" role=\"img\" aria-label=\"level ").append(level + 1).append(" of ").append(count).append("\">").append("●".repeat(level + 1)).append("○".repeat(count - level - 1)).append("</span>")
        }
        if (memory?.due == true) append(" · due")
    }

    /**
     * A tag from a tag bank ([Tags]), coloured by its category as Yomitan colours it. Tapping it
     * shows its notes, or its name without any, at the bottom of the page (showTag), as Yomitan's
     * tag notification; with [headwordsHtml], the headwords it's for when it's only for some.
     */
    private fun StringBuilder.tag(tag: Tags.Tag, headwordsHtml: String? = null) {
        val notes = tag.notes.joinToString("\n")
        append("<span class=\"tag label\" data-category=\"").append(Html.escape(tag.category)).append('"')
        if (notes.isNotEmpty()) append(" title=\"").append(Html.escape(notes)).append('"')
        append(" data-details=\"").append(Html.escape(notes.ifEmpty { tag.name })).append('"')
        if (headwordsHtml != null) append(" data-headwords=\"").append(Html.escape(headwordsHtml)).append('"')
        append(" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">").append(Html.escape(tag.name)).append("</span></span>")
    }

    private companion object {
        /** The ▾ at the end of a result's header that folds it to its header ([FOLDING]), as tapping the header does */
        const val FOLD_BUTTON = "<button class=\"fold\" aria-label=\"Entry\" aria-expanded=\"true\"></button>"

        /** What a word's ⚠ says when tapped: its other [forms] in Anki, as the app's text for it does (LookupText.ANKI_OTHER_FORMS) */
        fun otherFormsDetails(forms: List<String>) = "Already in Anki as another form: " + forms.joinToString("、")

        /** How many of your words with a kanji its card shows before the rest are folded */
        const val DECK_WORDS = 12

        /** How much of a rule's name its Anki tag shows, so the tags' row stays short */
        const val RULE_NAME_MAX = 12

        /**
         * A tap in a definition or a kanji's meanings looks up the word starting at the character
         * tapped, in the text of the whole definition (without furigana or hidden parts, a line
         * break between blocks); a tap on a link to another word looks that up. Not while text is selected, nor
         * on buttons, images or the inflections.
         *
         * What a dictionary says about a part of a definition in its title (shown when hovered in
         * Yomitan) is shown at the bottom, as a tag's notes, when that part is tapped somewhere other
         * than on a Japanese letter: Jitendex's ◇ △ ✕ in its table of spellings and readings, its
         * ① and ＊ for the senses they're for, its labels. In that table it's shown wherever it's
         * tapped, since the spellings there are the word's own.
         *
         * A link tapped (a word of "Words with", a kanji) is marked: "tapped" until another lookup
         * from these results, which coming back to them scrolls to (backToTapped, rather than to
         * where they were scrolled, which a definition's button may have moved since), and
         * "visited" for good, so the words of a list already looked at show.
         */
        val NESTED_LOOKUP = """
            document.addEventListener('click', function (e) {
              var t = e.target;
              if (!t.closest || !window.getSelection().isCollapsed) return;
              if (toggleMark(e)) return;
              var g = t.closest('.glossary, .kanji-summary, .kanji-dictionaries, .kanji-card, .kanji-parts, .kanji-deck, .example-sentence, .verb-pair, .words-with-body');
              if (!g || t.closest('button, summary, img, .inflection, .tag, .kanji-strokes, .words-with-all')) return;
              var kanji = t.closest('[data-kanji]');
              if (kanji) { markTapped(kanji); hiroi({type: 'lookUpKanji', character: kanji.dataset.kanji}); return; }
              var link = t.closest('[data-query]');
              if (link) { markTapped(link); hiroi({type: 'lookUpIn', text: link.dataset.query, offset: 0}); return; }
              var titled = t.closest('[title]') || (/^T[DH]$/.test(t.tagName) && t.querySelector(':scope > [title]'));
              if (titled && !g.contains(titled)) titled = null;
              var r = document.caretRangeFromPoint(e.clientX, e.clientY);
              var node = r && r.startContainer, at = r ? r.startOffset : -1;
              function hit(o) {
                if (o < 0 || o >= node.length) return false;
                var q = document.createRange(); q.setStart(node, o); q.setEnd(node, o + 1);
                var b = q.getBoundingClientRect();
                return e.clientX >= b.left && e.clientX <= b.right && e.clientY >= b.top && e.clientY <= b.bottom;
              }
              if (!node || node.nodeType !== 3 || !g.contains(node)) node = null;
              else if (!hit(at)) { if (hit(at - 1)) at--; else node = null; }
              if (titled && (!node || titled.closest('[data-sc-content="forms"]') || !/[々〆ぁ-ヿ㐀-鿿豈-﫿]/.test(node.nodeValue.charAt(at)))) {
                showTag({dataset: {details: titled.title}}); return;
              }
              if (!node) return;
              var text = '', offset = -1;
              (function walk(n) {
                if (n.nodeType === 3) { if (n === node) offset = text.length + at; text += n.nodeValue; return; }
                if (n.nodeType !== 1 || n.tagName === 'RT' || n.tagName === 'RP') return;
                if (n.tagName === 'BR') { text += '\n'; return; }
                var display = n === g ? 'block' : getComputedStyle(n).display;
                if (display === 'none') return;
                var block = n !== g && !/^(inline|ruby|contents)/.test(display);
                if (block) text += '\n';
                for (var c = n.firstChild; c; c = c.nextSibling) walk(c);
                if (block) text += '\n';
              })(g);
              if (offset >= 0) { markTapped(null); hiroi({type: 'lookUpIn', text: text, offset: offset}); }
            });
            function markTapped(el) {
              document.querySelectorAll('.tapped').forEach(function (m) { m.classList.remove('tapped'); });
              if (el) el.classList.add('tapped', 'visited');
            }
            function backToTapped(y) {
              var m = document.querySelector('.tapped');
              if (m && m.offsetParent !== null) m.scrollIntoView({block: 'center'}); else window.scrollTo(0, y);
            }
        """.trimIndent().replace("\n", " ")

        /**
         * Marking definitions for a card's {marked-glossary} ([io.github.kvth.hiroi.anki.MarkedGlossary]):
         * a tap beside a definition, on its number, marks it, and a tap beside a list item in one
         * (a sense, as Jitendex's ① and ②, whose definition is the whole entry) marks that item;
         * a tap again unmarks it. marks() says what's marked of result i, for its card: each
         * definition by its place in the result (the Full entry's after the result's own), its
         * glossary item, and the list item by its place among the item's list items.
         */
        val MARKS = """
            function toggleMark(e) {
              var t = e.target, list = t.tagName === 'LI' ? [t] : (t.tagName === 'OL' || t.tagName === 'UL') ? t.children : [];
              if (!t.closest('ol.definitions')) return false;
              for (var i = 0; i < list.length; i++) {
                var li = list[i];
                if (li.tagName !== 'LI' || getComputedStyle(li).display !== 'list-item') continue;
                var r = li.getBoundingClientRect();
                if (e.clientX < r.left && e.clientY >= r.top && e.clientY < r.bottom) { li.classList.toggle('marked'); return true; }
              }
              return false;
            }
            function marks(i) {
              var list = document.getElementById('definitions' + i), out = [];
              if (!list) return out;
              list.parentNode.querySelectorAll('ol.definitions > li').forEach(function (d, n) {
                if (d.classList.contains('marked')) { out.push({definition: n}); return; }
                d.querySelectorAll('.glossary-item').forEach(function (item) {
                  var all = item.querySelectorAll('li');
                  if (item.classList.contains('marked')) { out.push({definition: n, item: +item.dataset.item}); return; }
                  all.forEach(function (li, k) { if (li.classList.contains('marked')) out.push({definition: n, item: +item.dataset.item, li: k}); });
                });
              });
              return out;
            }
        """.trimIndent().replace("\n", " ")

        /**
         * Tabs ([Tabs]): the one chosen shows the results it has, with only its definitions (漢字:
         * the words' kanji instead of their definitions), as the bar's data-selected says. Choosing
         * one is kept for the next results; useTab() chooses it, or All if the page has no such tab
         * (no results in it).
         */
        val TABS = """
            function applyTab() {
              var bar = document.getElementById('tabs'), tab = bar ? bar.dataset.selected : '';
              document.body.classList.toggle('kanji-tab', tab === '${ResultTabs.KANJI}');
              if (bar) bar.querySelectorAll('.tab').forEach(function (b) { b.setAttribute('aria-selected', b.dataset.tab === tab); });
              document.querySelectorAll('.entry[data-tabs]').forEach(function (e) {
                e.hidden = tab !== '' && e.dataset.tabs.split(' ').indexOf(tab) < 0;
                var tile = e.closest('.tile'); if (tile) tile.hidden = e.hidden;
              });
              document.querySelectorAll('.tile[data-tabs]').forEach(function (t) { t.hidden = tab !== '' && t.dataset.tabs.split(' ').indexOf(tab) < 0; });
              document.querySelectorAll('ol.definitions > li[data-tab]').forEach(function (li) {
                li.hidden = tab !== '' && tab !== '${ResultTabs.KANJI}' && li.dataset.tab !== tab;
              });
              collapsibleSoon();
              if (bar && bar.classList.contains('picked')) hiroi({type: 'tabs', selected: tab, tabs: Array.prototype.map.call(bar.querySelectorAll('.tab'), function (b) {
                return [b.dataset.tab, +b.querySelector('.count').textContent];
              })});
            }
            function useTab(tab) {
              var bar = document.getElementById('tabs');
              if (!bar) { if (window.tabPicker) hiroi({type: 'tabs', selected: '', tabs: []}); return; }
              var b = Array.prototype.find.call(bar.querySelectorAll('.tab'), function (b) { return b.dataset.tab === tab; });
              bar.dataset.selected = b ? tab : '';
              applyTab();
            }
            function selectTab(b) {
              document.getElementById('tabs').dataset.selected = b.dataset.tab;
              applyTab(); window.scrollTo(0, 0); hiroi({type: 'selectTab', tab: b.dataset.tab});
            }
        """.trimIndent().replace("\n", " ")

        /**
         * Collapsible definitions, as Yomitan's ElementOverflowController: one that may be collapsed
         * ("collapse-check") gets its button if it's longer than its first lines would show, measured
         * while it shows (not in another tab, say) and again when the page's width changes. Collapsing
         * one scrolls back to its top if that's out of sight.
         */
        val COLLAPSIBLE = """
            function checkCollapsible() {
              var shown = [];
              document.querySelectorAll('ol.definitions > li.collapse-check').forEach(function (li) {
                if (li.offsetParent === null) return;
                li.classList.remove('collapsible'); li.classList.add('collapse-test'); shown.push(li);
              });
              var over = shown.map(function (li) { var g = li.querySelector('.glossary'); return g.scrollHeight > g.clientHeight || g.scrollWidth > g.clientWidth; });
              shown.forEach(function (li, i) { li.classList.remove('collapse-test'); li.classList.toggle('collapsible', over[i]); });
              checkLong(false);
            }
            var collapseFrame = 0;
            function collapsibleSoon() {
              if (!collapseFrame) collapseFrame = requestAnimationFrame(function () { collapseFrame = 0; checkCollapsible(); });
            }
            function toggleCollapsed(b) {
              var li = b.parentNode, collapsed = li.classList.toggle('collapsed');
              b.setAttribute('aria-expanded', !collapsed);
              if (collapsed) { var top = li.getBoundingClientRect().top; if (top < 0) window.scrollBy(0, top); }
            }
            window.addEventListener('resize', collapsibleSoon);
            document.addEventListener('DOMContentLoaded', collapsibleSoon);
        """.trimIndent().replace("\n", " ")

        /**
         * Long results: a result whose definitions are longer than the look's --long-lines shows
         * that many lines of them, fading out, and "Show more" for the rest, so the next result is
         * near; only if the rest is more than a few lines, so the button doesn't hide just one.
         * Measured with the definitions as they show (in the chosen tab, say), which are only laid
         * out once near the screen (content-visibility) and estimated until then: so measured
         * again when scrolling stops, for the results that start on the screen or below it, so
         * that nothing above moves. One that was opened stays open.
         */
        val LONG_RESULTS = """
            function checkLong(scrolling) {
              var lines = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--long-lines')) || 0;
              document.querySelectorAll('.entry').forEach(function (e) {
                var ol = e.querySelector(':scope > ol.definitions:not(.more)');
                if (!lines || !ol || ol.offsetParent === null) { e.classList.remove('long'); return; }
                if (e.classList.contains('open') || scrolling && ol.getBoundingClientRect().top < 0) return;
                var line = 1.45 * parseFloat(getComputedStyle(ol).fontSize);
                e.classList.toggle('long', ol.scrollHeight > (lines + $LONG_SLACK) * line);
              });
            }
            var longTimer = 0;
            window.addEventListener('scroll', function () { clearTimeout(longTimer); longTimer = setTimeout(function () { checkLong(true); }, 150); });
            function toggleLong(b) {
              var e = b.parentNode, top = b.getBoundingClientRect().top, open = e.classList.toggle('open');
              b.setAttribute('aria-expanded', open);
              if (!open) window.scrollBy(0, b.getBoundingClientRect().top - top);
            }
        """.trimIndent().replace("\n", " ")

        /**
         * Folding a result to its header, to get past it to the next: a tap on its header (its ▾,
         * or anywhere but its other buttons, its ⚠ and its word's kanji) hides the rest of it, a tap
         * again shows it. Opening a kanji's card in a folded result unfolds it. Not in a tile,
         * whose word closes it. Folding scrolls back to the header if that's out of sight.
         */
        val FOLDING = """
            function toggleFold(entry) {
              var folded = entry.classList.toggle('folded');
              entry.querySelectorAll(':scope > .header .fold').forEach(function (b) { b.setAttribute('aria-expanded', !folded); });
              if (!folded) { collapsibleSoon(); return; }
              var top = entry.getBoundingClientRect().top; if (top < 0) window.scrollBy(0, top);
            }
            document.addEventListener('click', function (e) {
              var t = e.target;
              if (!t.closest || !window.getSelection().isCollapsed) return;
              var h = t.closest('.entry > .header');
              if (!h || h.closest('.tile') || t.closest('button:not(.fold), .kanji-link, .other-form')) return;
              toggleFold(h.parentNode);
            });
        """.trimIndent().replace("\n", " ")

        /** The lines more than --long-lines a result's definitions need before they're collapsed ([LONG_RESULTS]) */
        private const val LONG_SLACK = 10

        /**
         * A result's "Conjugations" ([conjugationsRow]): opening it scrolls to the form looked up;
         * a form's name tapped says what it's for, tapped again hides that.
         */
        val CONJUGATIONS = """
            function conjugationsOpened(d) {
              var b = d.open && d.querySelector('.looked-up');
              if (b) b.scrollIntoView({block: 'nearest'});
            }
            function formInfo(name) {
              var info = name.closest('tr').nextElementSibling, show = info.hidden;
              info.hidden = !show; name.setAttribute('aria-expanded', show ? 'true' : 'false');
            }
        """.trimIndent()

        /**
         * A result's "Words with" ([wordsWithRow]): opened the first time, it asks Hiroi for the
         * words, and setWordsWith() puts them in each of that word's rows. A word in it tapped is
         * looked up ([NESTED_LOOKUP]); "All ›" searches all of a line's words (a wildcard search),
         * shown as a word in a definition is.
         */
        val WORDS_WITH = """
            function wordsWithOpened(d) {
              if (d.open && !d.dataset.asked) { d.dataset.asked = '1'; hiroi({type: 'wordsWith', word: d.dataset.word}); }
            }
            function setWordsWith(word, html) {
              document.querySelectorAll('.words-with').forEach(function (d) {
                if (d.dataset.word !== word) return;
                d.dataset.asked = '1'; d.querySelector('.words-with-body').innerHTML = html;
              });
            }
            document.addEventListener('click', function (e) {
              var all = e.target.closest && e.target.closest('.words-with-all');
              if (all) { markTapped(all); hiroi({type: 'wildcardIn', query: all.dataset.wildcard}); }
            });
        """.trimIndent()

        /**
         * A result's "Examples" ([examplesRow]): once it's been on screen for a moment, or just
         * below it (an empty row at the page's end can't be scrolled to; scrolled past quickly, or
         * a page typed over, it isn't), the page asks Hiroi for that word's
         * examples, and setExamples() puts them in each of its rows. An example shown asks for
         * its picture, once per page (exampleImages: undefined, not asked; null, on its way; ''
         * none), which setExampleImage() puts in each of its thumbnails (null: there's none, so
         * the thumbnail goes); a tap on one shows it whole until tapped again. "More examples"
         * shows the next example and says how many are left. Rows are watched as pages put them
         * in; rows a page brings back (popResults) that have their examples aren't asked again.
         */
        val EXAMPLES = """
            var exampleWatch = window.IntersectionObserver && new IntersectionObserver(function (entries) {
              entries.forEach(function (e) {
                var d = e.target; clearTimeout(d.exampleTimer);
                if (e.isIntersecting) d.exampleTimer = setTimeout(function () { askExamples(d); }, 300);
              });
            }, {rootMargin: '0px 0px 48px 0px'});
            var exampleImages = {}, examplesFrame = 0;
            function watchExamples() {
              examplesFrame = 0;
              document.querySelectorAll('.examples:empty').forEach(function (d) {
                if (d.watched) return;
                d.watched = true; if (exampleWatch) exampleWatch.observe(d); else askExamples(d);
              });
            }
            new MutationObserver(function () { if (!examplesFrame) examplesFrame = setTimeout(watchExamples, 50); })
              .observe(document.documentElement, {childList: true, subtree: true});
            function askExamples(d) {
              if (exampleWatch) exampleWatch.unobserve(d);
              if (!d.isConnected || d.asked) return;
              document.querySelectorAll('.examples').forEach(function (o) { if (o.dataset.word === d.dataset.word) o.asked = true; });
              hiroi({type: 'examples', word: d.dataset.word, reading: d.dataset.reading});
            }
            function setExamples(word, html) {
              document.querySelectorAll('.examples').forEach(function (d) {
                if (d.dataset.word !== word) return;
                d.asked = true; d.innerHTML = html; exampleImagesIn(d);
              });
            }
            function exampleImagesIn(root) {
              root.querySelectorAll('.example-image').forEach(function (i) {
                if (i.closest('.example').hidden) return;
                var src = exampleImages[i.dataset.url];
                if (src === undefined) { exampleImages[i.dataset.url] = null; hiroi({type: 'exampleImage', url: i.dataset.url}); }
                else if (src !== null) showExampleImage(i, src);
              });
            }
            function showExampleImage(i, src) { if (src) i.style.backgroundImage = 'url("' + src + '")'; else i.remove(); }
            function setExampleImage(url, src) {
              exampleImages[url] = src || '';
              document.querySelectorAll('.example-image').forEach(function (i) { if (i.dataset.url === url) showExampleImage(i, src); });
            }
            function viewExampleImage(i) {
              var src = exampleImages[i.dataset.url];
              if (!src) return;
              var v = document.createElement('div'), img = document.createElement('img');
              v.className = 'image-view'; v.setAttribute('role', 'button'); img.src = src; img.alt = '';
              v.appendChild(img); v.setAttribute('onclick', 'this.remove()'); document.body.appendChild(v);
            }
            function toggleCorpus(b) {
              var sides = b.nextElementSibling, show = sides.hidden;
              sides.hidden = !show; b.setAttribute('aria-expanded', show ? 'true' : 'false');
            }
            function switchExampleSide(b) {
              var sides = b.closest('.example-sides');
              sides.querySelectorAll('.example-switch button').forEach(function (o) { o.setAttribute('aria-selected', o === b ? 'true' : 'false'); });
              sides.querySelectorAll('.example-groups').forEach(function (g) { g.hidden = g.dataset.side !== b.dataset.side; });
            }
            function moreGroupExamples(b) {
              var group = b.closest('.example-group'), row = b.closest('.examples');
              b.disabled = true;
              hiroi({type: 'examplePage', word: row.dataset.word, reading: row.dataset.reading, particle: group.dataset.particle,
                before: b.closest('.example-groups').dataset.side === 'before', from: group.querySelectorAll('.example').length});
            }
            function addExamples(word, reading, side, particle, from, html, left) {
              document.querySelectorAll('.examples').forEach(function (d) {
                if (d.dataset.word !== word || d.dataset.reading !== reading) return;
                d.querySelectorAll('.example-groups[data-side="' + side + '"] .example-group').forEach(function (g) {
                  if (g.dataset.particle !== particle || g.querySelectorAll('.example').length !== from) return;
                  var b = g.querySelector('.example-more');
                  if (b) b.insertAdjacentHTML('beforebegin', html); else g.insertAdjacentHTML('beforeend', html);
                  if (!b) return;
                  if (left > 0) { b.textContent = 'More (' + left + ')'; b.disabled = false; } else b.remove();
                });
              });
            }
            function moreExamples(b) {
              var row = b.parentNode, next = row.querySelector('.example[hidden]');
              if (next) { next.hidden = false; exampleImagesIn(next); }
              var left = row.querySelectorAll('.example[hidden]').length;
              if (left) b.textContent = 'More examples (' + left + ')'; else b.remove();
            }
        """.trimIndent().replace("\n", " ")

        /**
         * A kanji's "Strokes" ([strokesRow]): opened the first time, it asks Hiroi for them, and
         * setStrokes() puts them in each of that kanji's rows. Tapping a part of the tree shows its
         * strokes in the drawing (the root: all, drawn again), tapping it again looks it up;
         * tapping the drawing draws the strokes again.
         */
        val STROKES = """
            function strokesOpened(d) {
              if (d.open && !d.dataset.asked) { d.dataset.asked = '1'; hiroi({type: 'kanjiStrokes', character: d.dataset.character}); }
            }
            function setStrokes(character, html) {
              document.querySelectorAll('.kanji-strokes').forEach(function (d) {
                if (d.dataset.character !== character) return;
                d.dataset.asked = '1'; d.querySelector('.strokes-body').innerHTML = html;
              });
            }
            function drawStrokes(body) {
              var svg = body.querySelector('.stroke-order');
              body.querySelectorAll('.tree-node.chosen').forEach(function (n) { n.classList.remove('chosen'); });
              svg.classList.remove('chosen', 'play'); svg.getBoundingClientRect(); svg.classList.add('play');
            }
            document.addEventListener('click', function (e) {
              var body = e.target.closest && e.target.closest('.strokes-body'); if (!body) return;
              var node = e.target.closest('.tree-node');
              if (!node) { if (e.target.closest('.stroke-order')) drawStrokes(body); return; }
              if (node.dataset.root !== undefined) { drawStrokes(body); return; }
              if (node.classList.contains('chosen')) { if (node.dataset.kanji) hiroi({type: 'lookUpKanji', character: node.dataset.kanji}); return; }
              body.querySelectorAll('.tree-node.chosen').forEach(function (n) { n.classList.remove('chosen'); });
              node.classList.add('chosen');
              var on = node.dataset.strokes.split(' '), svg = body.querySelector('.stroke-order');
              svg.classList.add('chosen');
              svg.querySelectorAll('.stroke').forEach(function (p, i) { p.classList.toggle('on', on.indexOf(String(i + 1)) >= 0); });
            });
        """.trimIndent().replace("\n", " ")

        /** A swipe across the results to the next word or the one before: at least this far sideways (CSS px), within this long (ms) */
        private const val SWIPE_PX = 60
        private const val SWIPE_MS = 500

        /**
         * The page's functions, for Hiroi to change it once it shows. What's tapped goes to Hiroi
         * with hiroi(): a message, as JSON, to the Hiroi object the platform gives the page.
         */
        val SCRIPT = buildString {
            append("function hiroi(message) { Hiroi.post(JSON.stringify(message)); }")
            // A card button a tap can't use is blocked rather than disabled, so a long press still opens its dialog
            append("function blockCard(b, blocked) { b.disabled = false; b.classList.toggle('blocked', blocked); b.setAttribute('aria-disabled', blocked); }")
            // A card button as LookupSession.cardKind says: its icon, hidden (Open in Anki instead), or what it says
            append("var ADD_ICON = ").append(JSONObject.quote(ANKI_ADD_ICON)).append(";")
            append("function cardLook(b, label, kind) { b.setAttribute('aria-label', label); b.title = label; b.hidden = kind === '$CARD_IN_ANKI'; ")
            append("b.classList.toggle('icon', kind === '$CARD_ADD'); if (kind === '$CARD_ADD') b.innerHTML = ADD_ICON; else b.textContent = label; }")
            append("function setCard(i, label, enabled, kind) { var b = document.getElementById('card' + i); if (b) { cardLook(b, label, kind); blockCard(b, !enabled); } }")
            // A rule's tag stays; another spelling's ("● Learning · 解す") was the sync's, before this note
            append("function inAnki(i, label) { var t = document.getElementById('anki' + i); if (t && !t.classList.contains('rule')) { t.className = 'tag anki'; t.firstChild.textContent = label; ")
            append("['data-details', 'role', 'tabindex', 'onclick'].forEach(function (a) { t.removeAttribute(a); }); } ")
            // The word is in Anki itself: no ⚠ for another form of it
            append("var w = document.getElementById('forms' + i); if (w) w.hidden = true; ")
            append("var o = document.getElementById('open' + i); if (o) o.style.display = ''; }")
            // Another form of the word is in Anki: its ⚠ shows, and says which when tapped
            append("function otherForms(i, details) { var w = document.getElementById('forms' + i); if (w) { w.hidden = false; w.dataset.details = details; } }")
            // A result's comment written or changed (empty: taken away)
            append("function setComment(i, text) { var c = document.getElementById('comment' + i); if (c) { c.textContent = text; c.hidden = !text; } }")
            // Anki was asked (inAnki() marked the words it has): the other words' tags show, or none and why
            append("function ankiChecked(error) { document.querySelectorAll('.tag.asking').forEach(function (t) { if (error) t.remove(); else t.classList.remove('asking'); }); ")
            append("if (error && !document.getElementById('ankiError')) { var e = document.createElement('div'); e.id = 'ankiError'; e.className = 'error'; e.textContent = error; document.body.insertBefore(e, document.body.firstChild); } }")
            // A note with the same first field exists: the add button says what it would do, "Open in Anki" how many there are.
            append("function duplicate(i, label, enabled, open, kind, count) { var b = document.getElementById('card' + i); ")
            append("if (b) { b.className = 'card duplicate'; cardLook(b, label, kind); blockCard(b, !enabled); } openNotes(i, open, count); }")
            append("function openNotes(i, open, count) { var o = document.getElementById('open' + i); if (o) { o.style.display = ''; o.setAttribute('aria-label', open); o.title = open; ")
            append("o.querySelector('.count').textContent = count > 1 ? count : ''; } }")
            // The word's notes have contexts (CardFormat.contextField): a tag after its Anki tag says how many, tapped which; in a row of tags made for it if there's none
            append("function contextsTag(i, label, details) { var t = document.getElementById('contexts' + i); if (!t) { var o = document.getElementById('open' + i), e = o && o.closest('.entry'); if (!e) return; ")
            append("t = document.createElement('span'); t.id = 'contexts' + i; t.className = 'tag contexts'; t.setAttribute('role', 'button'); t.tabIndex = 0; t.setAttribute('onclick', 'showTag(this)'); ")
            append("t.appendChild(document.createElement('span')).className = 'label'; var a = document.getElementById('anki' + i); if (a) a.after(t); else { var tags = e.querySelector(':scope > .tags'); ")
            append("if (!tags) { tags = document.createElement('div'); tags.className = 'tags'; var d = document.getElementById('definitions' + i); d.parentNode.insertBefore(tags, d); } tags.insertBefore(t, tags.firstChild); } } ")
            append("t.firstChild.textContent = label; t.dataset.details = details; }")
            // Anki said which notes the cards would duplicate: the buttons waiting for it show, as duplicate() says for those in [dup] (by index: label, enabled, open)
            append("function cardsChecked(dup) { document.querySelectorAll('.card.checking').forEach(function (b) { var i = +b.dataset.index; ")
            append("b.classList.remove('checking'); if (dup[i]) duplicate(i, dup[i][0], dup[i][1], dup[i][2], dup[i][3], dup[i][4]); else b.disabled = false; }); }")
            // A result in the page that stays loaded (Page.show), with the dictionaries' styles it doesn't have yet
            append("var styled = {};")
            append("function addStyles(sheets) { for (var name in sheets) { if (styled[name]) continue; styled[name] = true; ")
            append("var s = document.createElement('style'); s.textContent = sheets[name]; document.head.insertBefore(s, document.getElementById('look')); } }")
            append("function setLook(css) { document.getElementById('look').textContent = css; }")
            append("function showResults(sheets, html) { addStyles(sheets); document.body.innerHTML = html; window.scrollTo(0, 0); collapsibleSoon(); }")
            // The rest of a page made in parts (Page.rest): styles, the other definitions of the result it ended in, the other results
            append("function addDefinitions(i, items) { document.getElementById('definitions' + i).insertAdjacentHTML('beforeend', items); collapsibleSoon(); }")
            // An inflection's description: tapping one shows it in place of another's, tapping it again closes it
            append("function inflection(step, id) { var box = document.getElementById(id); var show = box.hidden; ")
            append("step.parentNode.querySelectorAll('.inflection').forEach(function (s) { s.setAttribute('aria-expanded', 'false'); }); ")
            append("box.parentNode.querySelectorAll('.inflection-info').forEach(function (b) { b.hidden = true; }); ")
            append("box.hidden = !show; step.setAttribute('aria-expanded', show); }")
            append("function addResults(html) { document.body.insertAdjacentHTML('beforeend', html); collapsibleSoon(); }")
            // A word's spelling chosen: its result shows instead of the other spellings' (spellingChoices)
            append("function spell(c) { document.querySelectorAll('.entry[data-spellings=\"' + c.dataset.spellings + '\"]').forEach(function (e) { e.classList.toggle('unchosen', e.dataset.index !== c.dataset.index); }); collapsibleSoon(); }")
            // A tag's notes (and the headwords it's for, if only some) at the bottom of the page, as Yomitan's tag notification; another tag's replace them
            append("function showTag(t) { var n = document.getElementById('tag-notification'); ")
            append("if (!n) { n = document.createElement('div'); n.id = 'tag-notification'; n.className = 'footer-notification'; n.setAttribute('role', 'status'); ")
            append("n.innerHTML = '<div class=\"footer-notification-body\"><div class=\"tag-details\"></div><div class=\"tag-details-disambiguation-list\"></div></div>' + ")
            append("'<button class=\"footer-notification-close\" aria-label=\"Close\" onclick=\"closeTag()\">✕</button>'; document.body.appendChild(n); } ")
            append("n.querySelector('.tag-details').textContent = t.dataset.details; n.querySelector('.tag-details-disambiguation-list').innerHTML = t.dataset.headwords || ''; }")
            // The rank frequency tag (the average) shows each list's after it, and hides them again (frequencyTags); its − shows while they do
            append("function moreTags(t) { var open = t.nextElementSibling.hidden; t.nextElementSibling.hidden = !open; t.setAttribute('aria-expanded', open); }")
            // A result's other pronunciations, a line each under its tags (pronunciations)
            append("function morePronunciations(b) { var open = b.getAttribute('aria-expanded') !== 'true'; b.closest('.pronunciation-group-list').classList.toggle('all', open); b.setAttribute('aria-expanded', open); ")
            append("var m = b.querySelector('.more'); if (m) m.textContent = open ? '−' : m.dataset.more; }")
            append("function closeTag() { var n = document.getElementById('tag-notification'); if (n) n.remove(); }")
            // The 🔊 button while its audio loads, and when there's none
            append("function audioState(i, state) { var b = document.getElementById('audio' + i); if (b) b.className = 'audio ' + state; }")
            // On a touch screen the button takes its touches itself: a tap plays, a long press opens the
            // audio menu, and the page doesn't start selecting the words next to it.
            append("document.addEventListener('touchstart', function (e) { var b = e.target.closest && e.target.closest('.audio'); if (!b) return; ")
            append("e.preventDefault(); b.timer = setTimeout(function () { b.timer = null; hiroi({type: 'audioMenu', index: +b.dataset.index}); }, 500); }, {passive: false});")
            append("document.addEventListener('touchend', function (e) { var b = e.target.closest && e.target.closest('.audio'); if (!b) return; ")
            append("e.preventDefault(); if (b.timer) { clearTimeout(b.timer); b.timer = null; hiroi({type: 'playAudio', index: +b.dataset.index}); } }, {passive: false});")
            // ＋ Anki the same way: a tap adds the card, a long press chooses its sentence first; a finger
            // that moves off it does neither
            // (Open in Anki too, where cards are made: a tap opens the note, a long press the card dialog)
            append("function cardButton(e) { var b = e.target.closest && e.target.closest('.card[data-index]'); return b && !b.disabled ? b : null; }")
            append("document.addEventListener('touchstart', function (e) { var b = cardButton(e); if (!b) return; e.preventDefault(); var i = +b.dataset.index; ")
            append("b.from = [e.touches[0].clientX, e.touches[0].clientY]; b.timer = setTimeout(function () { b.timer = null; hiroi({type: 'editCard', index: i, marks: marks(i)}); }, 500); }, {passive: false});")
            append("document.addEventListener('touchmove', function (e) { var b = cardButton(e); if (!b || !b.timer) return; ")
            append("if (Math.abs(e.touches[0].clientX - b.from[0]) > 16 || Math.abs(e.touches[0].clientY - b.from[1]) > 16) { clearTimeout(b.timer); b.timer = null; } });")
            append("document.addEventListener('touchend', function (e) { var b = cardButton(e); if (!b) return; ")
            append("e.preventDefault(); if (b.timer) { clearTimeout(b.timer); b.timer = null; b.click(); } }, {passive: false});")
            // A quick sideways swipe goes to the next word (to the left) or the one before: one finger,
            // not over what scrolls sideways (the tabs, when they don't fit), nor selecting text
            append("function scrollsSideways(n) { for (; n && n.nodeType === 1; n = n.parentNode) if (n.scrollWidth > n.clientWidth && /auto|scroll/.test(getComputedStyle(n).overflowX)) return true; return false; }")
            append("var swipe = null;")
            append("document.addEventListener('touchstart', function (e) { var t = e.touches[0]; swipe = e.touches.length === 1 && !scrollsSideways(e.target) ? {x: t.clientX, y: t.clientY, at: e.timeStamp} : null; }, {passive: true});")
            append("document.addEventListener('touchmove', function (e) { if (e.touches.length > 1) swipe = null; }, {passive: true});")
            append("document.addEventListener('touchcancel', function () { swipe = null; });")
            append("document.addEventListener('touchend', function (e) { var s = swipe; swipe = null; if (!s || e.touches.length) return; var t = e.changedTouches[0], dx = t.clientX - s.x, dy = t.clientY - s.y; ")
            append("if (e.timeStamp - s.at > $SWIPE_MS || Math.abs(dx) < $SWIPE_PX || Math.abs(dx) < 2 * Math.abs(dy) || String(getSelection())) return; hiroi({type: 'swipe', next: dx < 0}); });")
            // A kanji of a headword opens its card in place of the word's other kanji's, or closes it
            // (every place the word has them says so); not the tile it's in
            append("function toggleKanji(b, e) { e.stopPropagation(); var k = document.getElementById(b.getAttribute('aria-controls')), open = k.hidden; ")
            append("var folded = b.closest('.entry.folded'); if (open && folded) toggleFold(folded); ")
            append("k.parentNode.querySelectorAll('.kanji-card').forEach(function (c) { c.hidden = !(open && c === k); ")
            append("document.querySelectorAll('[aria-controls=\"' + c.id + '\"]').forEach(function (l) { l.setAttribute('aria-expanded', !c.hidden); }); }); }")
            // Kanji [k] of result [i]'s word opened from outside the page (the word in short), as its headword's kanji opens it; it waits for the entry
            append("function openKanji(i, k) { var id = 'kanji' + i + '-' + k, until = performance.now() + 3000; (function again() { var c = document.getElementById(id), e = c && c.closest('.entry'); ")
            append("if (!e) { if (performance.now() < until) requestAnimationFrame(again); return; } if (e.hidden) useTab(''); ")
            append("var b = e.querySelector('.kanji-link[aria-controls=\"' + id + '\"]'); if (b && c.hidden) toggleKanji(b, {stopPropagation: function () {}}); ")
            append("requestAnimationFrame(function () { c.scrollIntoView({block: 'nearest'}); }); })(); }")
            // A spelling chosen in a tile's result: that spelling's tile opens in its place (spellingChoices)
            append("function spellTile(c) { var t = c.closest('.tile'); if (t.id === 'tile' + c.dataset.index) return; t.classList.remove('open'); openTile(c.dataset.index); }")
            // A tile opens into its result (and closes when its headword is tapped)
            append("function openTile(i) { var t = document.getElementById('tile' + i); t.classList.add('open'); collapsibleSoon(); t.scrollIntoView({block: 'nearest'}); }")
            // A tile of what was searched itself takes you to its entry below (the spelling of it shown, in All if its tab hides it),
            // under the tabs, which stay at the top; it waits for an entry the page doesn't have yet (rest())
            append("function jumpTo(i) { var until = performance.now() + 3000; (function again() { var d = document.getElementById('definitions' + i), e = d && d.closest('.entry'); ")
            append("if (!e) { if (performance.now() < until) requestAnimationFrame(again); return; } ")
            append("var g = e.dataset.spellings; if (g !== undefined) e = document.querySelector('.entry[data-spellings=\"' + g + '\"]:not(.unchosen)') || e; ")
            append("if (e.hidden) useTab(''); var bar = document.getElementById('tabs'); ")
            append("window.scrollTo(0, e.getBoundingClientRect().top + window.scrollY - (bar ? bar.offsetHeight + 8 : 0)); })(); }")
            append("document.addEventListener('click', function (e) { var h = e.target.closest && e.target.closest('.tile.open .headword'); ")
            append("if (h) h.closest('.tile').classList.remove('open'); });")
            // A result found by meaning unfolds into its whole entry, and folds again
            append("function toggleMore(b) { var m = document.getElementById(b.getAttribute('aria-controls')); m.hidden = !m.hidden; ")
            append("b.setAttribute('aria-expanded', !m.hidden); collapsibleSoon(); }")
            // Results looked up from a definition (Yomitan's nested popups) go in place of these, which wait on a stack to come back
            append("var stack = [];")
            append("function pushResults() { closeTag(); stack.push({html: document.body.innerHTML, y: window.scrollY}); }")
            append("function popResults() { var s = stack.pop(); if (!s) return; document.body.innerHTML = s.html; collapsibleSoon(); returnTo(s.y); }")
            // The WebView takes a scroll only a few frames after the page changed under it (a scroll at once
            // left the results at their top), so it's done again each frame for a second, until a finger's on the page
            append("function returnTo(y) { var until = performance.now() + 1000, touched = false; ")
            append("document.addEventListener('touchstart', function () { touched = true; }, {once: true, passive: true}); ")
            append("(function again() { if (touched) return; backToTapped(y); if (performance.now() < until) requestAnimationFrame(again); })(); }")
            append("function clearStack() { stack = []; }")
            // Its tap as an attribute, as the other buttons' are: a handler set as a property is lost when popResults puts back
            // results that had the bar (two lookups deep), which left it doing nothing
            append("function backBar(label) { var b = document.createElement('div'); b.className = 'back'; b.setAttribute('role', 'button'); ")
            append("b.textContent = '‹ ' + label; b.setAttribute('onclick', \"hiroi({type: 'back'})\"); document.body.insertBefore(b, document.body.firstChild); }")
            append(MARKS)
            append(NESTED_LOOKUP)
            append(TABS)
            append(COLLAPSIBLE)
            append(LONG_RESULTS)
            append(FOLDING)
            append(STROKES)
            append(EXAMPLES)
            append(CONJUGATIONS)
            append(WORDS_WITH)
        }


        /** The rank tag's label: three bars, rising */
        /**
         * In Anki (opens its note): ＋'s card with a star, a ✓ in place of its ＋, in
         * [IN_ANKI_COLOR] (green), so it isn't taken for ＋, which adds one
         */
        private const val ANKI_ICON = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M5 5.5h8M5 5.5A2.5 2.5 0 0 0 2.5 8v11.5A2.5 2.5 0 0 0 5 22h10a2.5 2.5 0 0 0 2.5-2.5V11\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\"/>" +
            "<path d=\"M10 9l1.18 2.98 3.19.2-2.47 2.04.8 3.1L10 15.6l-2.7 1.72.8-3.1-2.47-2.04 3.19-.2z\" fill=\"currentColor\"/>" +
            "<path d=\"M15.6 5.2l2.3 2.3 4.5-4.9\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>"

        /** ＋ and an outlined card with a star, in the accent colour: adds it */
        private const val ANKI_ADD_ICON = "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M5 5.5h8M5 5.5A2.5 2.5 0 0 0 2.5 8v11.5A2.5 2.5 0 0 0 5 22h10a2.5 2.5 0 0 0 2.5-2.5V11\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\"/>" +
            "<path d=\"M10 9l1.18 2.98 3.19.2-2.47 2.04.8 3.1L10 15.6l-2.7 1.72.8-3.1-2.47-2.04 3.19-.2z\" fill=\"currentColor\"/>" +
            "<path d=\"M19 1.8v6.4M15.8 5h6.4\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\"/></svg>"

        private const val RANK_ICON = "<svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><path d=\"M1 7.5h2.6V11H1zM4.7 4.5h2.6V11H4.7zM8.4 1.5H11V11H8.4z\"/></svg>"

        /** Up to which frequency rank a word's tile is marked as common */
        const val COMMON_RANK = 10_000

        /** The entries of a result whose glosses its tile looks through */
        const val TILE_ENTRIES = 4

        /** The most tiles of what was searched itself ([Page.typedTiles]), the last of them the rest's if there are more */
        const val MAX_TYPED_TILES = 5
    }

    private fun cssString(text: String) = text.replace("\\", "\\\\").replace("\"", "\\\"")

    private fun css() = """
        body { margin: 0; color: ${colors.text}; background: transparent; font-family: sans-serif; font-size: 1rem; line-height: 1.45; }
        /* Chrome trims the blank half of 。」 at a line's end but still counts it as overflow, so the page could scroll sideways a bit */
        body { text-spacing-trim: space-all; }
        .error { color: ${colors.secondary}; font-size: 0.85em; margin-bottom: 8px; }
        /* Between the results a tab shows: hidden ones in between don't count */
        .entry:not([hidden]):not(.unchosen) ~ .entry:not([hidden]):not(.unchosen) { margin-top: 14px; padding-top: 12px; border-top: 1px solid ${colors.secondary}40; }
        .tabs.picked { display: none; }
        .tabs { position: sticky; top: 0; z-index: 1; display: flex; gap: 4px; overflow-x: auto; margin: 0 0 8px; padding: 4px 0; background: ${colors.background}; }
        .tab { flex: none; padding: 3px 10px; border: none; border-radius: 14px; background: none; color: ${colors.secondary}; font: inherit; font-size: 0.9em; }
        .tab[aria-selected="true"] { background: ${colors.accent}1f; color: ${colors.accent}; font-weight: bold; }
        .tab .flag { font-size: 1.15em; line-height: 1; }
        .tab .count { font-size: 0.8em; font-weight: normal; opacity: 0.75; }
        /* 漢字: each word with its kanji, open, instead of its definitions */
        .kanji-tab ol.definitions, .kanji-tab .inflections, .kanji-tab .inflection-infos, .kanji-tab .conjugations, .kanji-tab .words-with { display: none; }
        .kanji-tab .kanji-card[hidden] { display: flex; }
        /* Long results (LONG_RESULTS): the first lines of the definitions, fading out, and a button for the rest */
        .entry > .long-toggle { display: none; }
        .entry.long > .long-toggle { display: block; width: 100%; margin-top: 2px; padding: 6px 4px; border: none; border-top: 1px dashed ${colors.secondary}60;
            background: none; color: ${colors.accent}; font: inherit; font-size: 0.9em; text-align: center; }
        .entry.long > .long-toggle::after { content: "Show more ▾"; }
        .entry.long.open > .long-toggle::after { content: "Show less ▴"; }
        .entry.long:not(.open) > ol.definitions:not(.more) { max-height: calc(var(--long-lines) * 1.45em); overflow: hidden;
            -webkit-mask-image: linear-gradient(to bottom, black calc(100% - 4em), transparent);
            mask-image: linear-gradient(to bottom, black calc(100% - 4em), transparent); }
        .section { margin: 18px 0 8px; padding-bottom: 3px; border-bottom: 2px solid ${colors.accent}80; color: ${colors.accent}; font-size: 0.85em; font-weight: bold; }
        .section:first-child { margin-top: 0; }
        .tiles { display: grid; grid-template-columns: repeat(auto-fill, minmax(8.5em, 1fr)); gap: 4px; }
        .tile-head { padding: 6px 4px; border-radius: 6px; background: ${colors.accent}14; text-align: center; overflow: hidden; }
        .tile.common .tile-head { background: ${colors.accent}33; }
        .tile.typed .tile-head { box-shadow: inset 0 0 0 1.5px ${colors.accent}; }
        .tile.typed.more { display: flex; }
        .tile.typed.more .tile-head { flex: 1; display: flex; align-items: center; justify-content: center; background: transparent; color: ${colors.accent}; font-size: 0.85em; }
        .tile-reading { color: ${colors.secondary}; font-size: 0.75em; line-height: 1.3; }
        .tile-word { font-size: 1.45em; line-height: 1.25; overflow-wrap: anywhere; }
        .tile-gloss { font-size: 0.8em; line-height: 1.3; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
        .tile-full { display: none; }
        .tile.open { grid-column: 1 / -1; padding: 8px 0 12px; border-bottom: 1px solid ${colors.secondary}40; }
        .tile.open .tile-head { display: none; }
        .tile.open .tile-full { display: block; }
        .more-toggle { display: block; margin: 10px 0 0; padding: 4px 0; border: none; background: none; color: ${colors.accent}; font: inherit; font-size: 0.9em; text-align: left; }
        .more-toggle::after { content: " ▾"; }
        .more-toggle[aria-expanded="true"]::after { content: " ▴"; }
        ol.definitions.more { padding-top: 8px; border-top: 1px dashed ${colors.secondary}60; }
        .kanji-card[hidden] { display: none; }
        .kanji-link { cursor: pointer; text-decoration: underline dotted ${colors.accent}80; text-decoration-thickness: 1px; text-underline-offset: 0.15em; }
        .kanji-link[aria-expanded="true"] { color: ${colors.accent}; text-decoration-style: solid; }
        .kanji-card { display: flex; gap: 10px; margin-top: 6px; padding: 6px 8px; border-radius: 6px; background: ${colors.secondary}14; }
        .kanji-character { font-size: 2.2em; line-height: 1.1; }
        .kanji-dictionary { font-size: 0.9em; }
        .kanji-dictionary + .kanji-readings, .kanji-numbers + .kanji-dictionary { margin-top: 2px; }
        .kanji-readings, .kanji-numbers, .kanji-words { color: ${colors.secondary}; font-size: 0.8em; }
        .kanji-word { cursor: pointer; white-space: nowrap; border-bottom: 1px dotted; }
        .in-deck { cursor: pointer; border-bottom: 2px solid; }
        .kanji-share { font-size: 0.9em; opacity: 0.8; }
        .kanji-label { font-weight: bold; }
        .kanji-parts { margin-top: 4px; font-size: 0.9em; line-height: 1.7; }
        .kanji-place { margin-top: 4px; font-size: 0.9em; }
        .kanji-deck { margin-top: 4px; font-size: 0.9em; line-height: 1.9; }
        .kanji-deck .deck-word { border-bottom: 2px solid; cursor: pointer; margin-right: 2px; }
        .kanji-parts .kanji-label { color: ${colors.secondary}; font-size: 0.85em; margin-right: 4px; }
        .kanji-parts .link { font-size: 1.2em; text-decoration: none; }
        .used-in-more { display: inline; }
        .used-in-more > summary { display: inline; color: ${colors.accent}; cursor: pointer; }
        .used-in-more[open] > summary { display: none; }
        .kanji-strokes { margin-top: 2px; font-size: 0.9em; }
        .kanji-strokes > summary { display: inline; cursor: pointer; list-style: none; }
        .kanji-strokes > summary .kanji-label { color: ${colors.secondary}; font-size: 0.85em; margin-right: 4px; }
        .kanji-strokes > summary::after { content: " ▸"; color: ${colors.accent}; }
        .kanji-strokes[open] > summary::after { content: " ▾"; }
        .strokes-body { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px 16px; margin-top: 4px; }
        .strokes-body:empty::before { content: "…"; color: ${colors.secondary}; }
        .stroke-order { flex: none; width: 8em; height: 8em; border-radius: 6px; background: ${colors.secondary}14; cursor: pointer; }
        .stroke-order .stroke { stroke-dasharray: 1 1; }
        .stroke-order.play .stroke { animation: stroke-draw ${KanjiDrawings.STROKE_SECONDS * 0.9}s linear both; }
        /* The numbers fade in rather than showing at once: WebView left some of them hidden after a step-start animation */
        .stroke-order.play text { animation: stroke-number ${KanjiDrawings.STROKE_SECONDS * 0.4}s linear both; }
        .stroke-order.chosen .stroke, .stroke-order.chosen text { animation: none; }
        .stroke-order.chosen .stroke { stroke-opacity: 0.3; }
        .stroke-order.chosen .stroke.on { stroke: ${colors.accent}; stroke-opacity: 1; }
        @keyframes stroke-draw { from { stroke-dashoffset: 1; opacity: 0; } 1% { opacity: 1; } to { stroke-dashoffset: 0; opacity: 1; } }
        @keyframes stroke-number { from { opacity: 0; } to { opacity: 1; } }
        .kanji-tree .tree-node { cursor: pointer; }
        .kanji-tree circle { fill: ${colors.accent}; fill-opacity: 0.12; stroke: ${colors.accent}; stroke-opacity: 0.5; }
        .kanji-tree .tree-node.chosen circle { fill-opacity: 1; stroke-opacity: 1; }
        .kanji-tree .tree-node.chosen text { fill: ${colors.background.takeIf { it != "transparent" } ?: "white"}; }
        .kanji-tree .tree-node.chosen .tree-strokes { stroke: ${colors.background.takeIf { it != "transparent" } ?: "white"}; }
        .strokes-hint { flex-basis: 100%; color: ${colors.secondary}; font-size: 0.8em; }
        .conjugations { margin-top: 8px; font-size: 0.9em; }
        .conjugations > summary { display: inline; cursor: pointer; list-style: none; }
        .conjugations > summary .kanji-label { color: ${colors.secondary}; font-size: 0.85em; }
        .conjugations > summary::after { content: " ▸"; color: ${colors.accent}; }
        .conjugations[open] > summary::after { content: " ▾"; }
        .conjugation-table { margin-top: 4px; border-collapse: collapse; }
        .conjugation-table th, .conjugation-table td { padding: 3px 12px 3px 0; vertical-align: top; text-align: left; }
        /* The names wrap (Causative-passive at its hyphen) rather than the forms */
        .conjugation-table th { max-width: 6.5em; color: ${colors.secondary}; font-size: 0.85em; font-weight: normal; word-break: keep-all; }
        .conjugation-table tr + tr > * { border-top: 1px solid ${colors.secondary}26; }
        .conjugation-table .polite { color: ${colors.secondary}; }
        .conjugation-table .looked-up { color: ${colors.accent}; }
        .conjugation-kind { margin-top: 6px; color: ${colors.secondary}; font-size: 0.85em; }
        .conjugations .form-looked-up { color: ${colors.accent}; }
        .conjugation-table .form-name { text-decoration: underline dotted; text-underline-offset: 3px; cursor: pointer; }
        .conjugation-table .form-name[aria-expanded="true"] { color: ${colors.accent}; text-decoration-style: solid; }
        .conjugation-table tr.form-info > td { padding: 0 0 6px; border-top: none; color: ${colors.secondary}; font-size: 0.9em; }
        .conjugation-table tr.form-info + tr > * { border-top: 1px solid ${colors.secondary}26; }
        .verb-pair { margin-top: 4px; color: ${colors.secondary}; font-size: 0.9em; }
        .words-with { margin-top: 4px; font-size: 0.9em; }
        .words-with > summary { display: inline; cursor: pointer; list-style: none; }
        .words-with > summary .kanji-label { color: ${colors.secondary}; font-size: 0.85em; }
        .words-with > summary::after { content: " ▸"; color: ${colors.accent}; }
        .words-with[open] > summary::after { content: " ▾"; }
        .words-with-body { color: ${colors.secondary}; }
        .words-with-line { margin-top: 4px; }
        .words-with-line .kanji-label { font-size: 0.85em; margin-right: 4px; }
        .word-with { color: ${colors.text}; font-size: 1.1em; cursor: pointer; margin-right: 6px; white-space: nowrap; }
        .words-with-all { color: ${colors.accent}; cursor: pointer; white-space: nowrap; }
        /* Words of a list looked up already, and the one looked up last, which going back returns to */
        .word-with.visited { color: ${colors.secondary}; }
        .word-with.tapped, .words-with-all.tapped { color: ${colors.accent}; text-decoration: underline; text-underline-offset: 3px; }
        .conjugations .guessed { color: ${colors.secondary}; font-size: 0.85em; font-style: italic; }
        .verb-pair .pair-word { color: ${colors.accent}; font-size: 1.1em; cursor: pointer; }
        .conjugation-more { margin-top: 6px; }
        .conjugation-more > summary, .conjugation-more .form-group > summary { cursor: pointer; list-style: none; color: ${colors.secondary}; font-size: 0.85em; }
        .conjugation-more > summary::after, .conjugation-more .form-group > summary::after { content: " ▸"; color: ${colors.accent}; }
        .conjugation-more[open] > summary::after, .conjugation-more .form-group[open] > summary::after { content: " ▾"; }
        .conjugation-more .form-group { margin: 2px 0 0 10px; }
        .conjugation-more .form-group > summary { padding: 4px 0; color: ${colors.accent}; }
        .conjugation-more .form-group[open] { padding-bottom: 4px; }
        .conjugation-more .form-count { padding: 0 5px; border-radius: 8px; background: ${colors.secondary}1F; color: ${colors.secondary}; font-size: 0.85em; }
        .conjugation-more .form-endings { margin-left: 4px; color: ${colors.secondary}; }
        .examples { font-size: 0.9em; }
        .examples:not(:empty) { margin-top: 8px; }
        .example { display: flow-root; margin-top: 4px; padding: 5px 8px; border-radius: 6px; background: ${colors.secondary}14; }
        .example[hidden] { display: none; }
        .example-sentence { font-size: 1.1em; line-height: 1.6; }
        .example-sentence rt { color: ${colors.secondary}; font-size: 0.55em; }
        .example-translation { color: ${colors.secondary}; }
        .example-credit { color: ${colors.secondary}; font-size: 0.75em; opacity: 0.8; }
        .example-audio { padding: 0 4px; border: none; background: none; font-size: 0.9em; vertical-align: middle; }
        .example-image { float: right; width: 30%; max-width: 128px; aspect-ratio: 16 / 9; margin: 3px 0 4px 8px; border-radius: 4px; background: ${colors.secondary}26 center / cover no-repeat; cursor: zoom-in; }
        .example-more { margin-top: 2px; padding: 2px 0; border: none; background: none; color: ${colors.accent}; font: inherit; font-size: 0.85em; }
        .example-open::after { content: " ▸"; }
        .example-open[aria-expanded="true"]::after { content: " ▾"; }
        .example-groups { margin-left: 2px; }
        .example-switch { display: flex; gap: 6px; margin: 6px 0 2px; }
        .example-switch button { padding: 2px 10px; border: 1px solid ${colors.secondary}80; border-radius: 12px; background: none; color: ${colors.text}; font: inherit; font-size: 0.8em; }
        .example-switch button[aria-selected="true"] { border-color: ${colors.accent}; background: ${colors.accent}22; }
        .example-group { margin-top: 6px; }
        .example-group-label { color: ${colors.accent}; font-size: 0.85em; font-weight: bold; }
        .example-share { color: ${colors.secondary}; font-weight: normal; }
        .image-view { position: fixed; inset: 0; z-index: 30; display: flex; align-items: center; justify-content: center; background: #000000D9; cursor: zoom-out; }
        .image-view img { max-width: 100%; max-height: 100%; object-fit: contain; }
        /* The buttons go under the word, kept together on the right, when they don't fit beside it */
        .header { display: flex; flex-wrap: wrap; align-items: flex-end; column-gap: 8px; }
        .headword { flex: 1 1 auto; font-size: 2em; line-height: 1.25; }
        .headword .word { display: inline-block; }
        .actions { display: flex; align-items: flex-end; gap: 8px; margin-left: auto; }
        .headword .separator { color: ${colors.secondary}; }
        /* Folded (FOLDING): just the header, and the spellings above it */
        .entry.folded > :not(.header):not(.spellings) { display: none; }
        .fold { flex: none; margin-bottom: 4px; padding: 2px 6px; border: none; background: none; color: ${colors.secondary}; font: inherit; font-size: 1.2em; line-height: 1; }
        .fold::after { content: "▾"; }
        .entry.folded .fold::after { content: "▸"; }
        .header > .fold { margin-left: auto; }
        .tile .fold { display: none; }
        .tag.only .label { background: none; color: ${colors.text}; border: 1px solid ${colors.secondary}80; border-radius: 4px; font-weight: normal; }
        .entry.unchosen { display: none; }
        .spellings { display: flex; flex-wrap: wrap; gap: 6px; margin: 2px 0 6px; }
        .spelling { font-size: 1rem; padding: 1px 8px; border: 1px solid ${colors.secondary}80; border-radius: 12px; color: ${colors.text}; cursor: pointer; }
        .spelling.chosen { border-color: ${colors.accent}; background: ${colors.accent}22; }
        .headword rt, .glossary rt { color: ${colors.secondary}; }
        .card { flex: none; margin: 0 1px 4px 0; padding: 4px 10px; border: 1px solid ${colors.accent}; border-radius: 6px;
            background: none; color: ${colors.accent}; font: inherit; font-size: 0.9em; }
        .card:disabled, .card.blocked { opacity: 0.6; }
        .card[hidden] { display: none; }
        .card.icon { display: inline-flex; align-items: center; gap: 1px; padding: 2px 4px; border: none; line-height: 1; }
        .card.icon svg { width: 1.6em; height: 1.6em; }
        .card.icon .count { font-size: 0.8em; }
        .card.icon.open { color: $IN_ANKI_COLOR; }
        .other-form { flex: none; margin-bottom: 4px; padding: 2px 2px; color: #E09B00; font-size: 1.2em; line-height: 1; cursor: pointer; }
        .other-form[hidden] { display: none; }
        .audio { flex: none; margin-bottom: 4px; padding: 2px 6px; border: none; background: none; font-size: 1.3em; line-height: 1;
            -webkit-user-select: none; user-select: none; -webkit-touch-callout: none; }
        .comment-edit { flex: none; margin-bottom: 4px; padding: 2px 6px; border: none; background: none; color: ${colors.accent}; font-size: 1.2em; line-height: 1; }
        .comment { margin: 4px 0 2px; padding: 4px 8px; border-left: 3px solid ${colors.accent}; border-radius: 2px; background: ${colors.accent}14;
            white-space: pre-wrap; overflow-wrap: anywhere; font-size: 0.9em; cursor: pointer; }
        .comment[hidden] { display: none; }
        .audio.loading { opacity: 0.4; }
        .audio.none { opacity: 0.4; filter: grayscale(1); }
        .card.duplicate { border-style: dashed; }
        .card.checking { visibility: hidden; }
        .inflections { color: ${colors.secondary}; font-size: 0.85em; font-style: italic; }
        .inflection { padding: 2px 0; text-decoration: underline dotted; text-underline-offset: 3px; }
        .inflection[aria-expanded="true"] { color: ${colors.accent}; text-decoration-style: solid; }
        .inflection-info { margin-top: 4px; padding: 6px 8px; border-radius: 6px; background: ${colors.secondary}14; font-size: 0.85em; }
        .inflection-name { font-weight: bold; }
        .inflection-text { white-space: pre-line; }
        .tags, .definition-tags { display: flex; flex-wrap: wrap; gap: 4px; margin-top: 4px; }
        .tags { align-items: center; }
        .tag { display: inline-flex; border-radius: 4px; overflow: hidden; font-size: 0.75em; line-height: 1.7; white-space: nowrap; }
        .tag > span { padding: 0 6px; }
        .tag .label { background: #8a8a91; color: white; font-weight: bold; }
        .tag .level { margin-left: 0.35em; font-size: 0.8em; letter-spacing: -0.05em; }
        .tag .value { background: ${colors.secondary}26; color: ${colors.text}; }
        .tag .more { background: ${colors.secondary}14; color: ${colors.secondary}; }
        .tag.average[aria-expanded="false"] .more { display: none; }
        .tag.average .label { display: inline-flex; align-items: center; }
        .tag.average .kana-rank { opacity: 0.75; }
        .tag.average .label svg { width: 1.1em; height: 1.1em; fill: currentColor; }
        .more-tags { display: contents; }
        .more-tags[hidden] { display: none; }
        .tag.dictionary .label { background: #9057ad; }
        .tag.frequency .label { background: #489148; }
        .tag.pitch .label { background: #6640be; }
        /* Tag-bank tags by their category, in Yomitan's colours */
        .tag[data-category="name"] .label { background: #992a67; }
        .tag[data-category="expression"] .label { background: #b07f39; }
        .tag[data-category="popular"] .label { background: #025caa; }
        .tag[data-category="frequent"] .label { background: #4490a7; }
        .tag[data-category="archaism"] .label { background: #b04340; }
        .tag[data-category="dictionary"] .label { background: #9057ad; }
        .tag[data-category="frequency"] .label { background: #489148; }
        .tag[data-category="partOfSpeech"] .label { background: #565656; }
        .tag[data-category="pronunciation-dictionary"] .label { background: #6640be; }
        .tag[data-details] { cursor: pointer; }
        .footer-notification { position: fixed; left: 8px; right: 8px; bottom: 8px; z-index: 2; display: flex; align-items: flex-start;
            max-height: calc(1em + 4 * 1.45em); overflow: auto; border: 1px solid ${colors.secondary}40; border-radius: 6px;
            background: ${colors.background.takeIf { it != "transparent" } ?: "white"}; box-shadow: 0 2px 4px #0000004d; font-size: 0.9em; }
        .footer-notification-body { flex: 1 1 auto; padding: 0.5em 0.75em; white-space: pre-line; }
        .footer-notification-close { position: sticky; top: 0; flex: none; padding: 0.5em 0.75em; border: none; background: none; color: inherit; font: inherit; }
        .tag-details-disambiguation:not(:last-child)::after { content: ", "; }
        .pronunciation-group-list, .pronunciation-list { margin: 0; padding: 0; list-style: none; }
        .pronunciation-group-list { margin-top: 4px; }
        /* In the tags' row only the first pronunciation, until "+N" shows them all on lines of their own under it */
        .tags > .pronunciation-group-list { margin: 0 0 0 4px; }
        .tags > .pronunciation-group-list.all { flex-basis: 100%; margin: 0; }
        .pronunciation-group-list:not(.all) .pronunciation-group ~ .pronunciation-group, .pronunciation-group-list:not(.all) .pronunciation ~ .pronunciation { display: none; }
        /* The first, a purple pill that shows them all: alone, without its dictionary or its own tags */
        .pronunciation.first { padding: 0 8px; border: 1px solid #6640be99; border-radius: 999px; background: #6640be26; cursor: pointer; }
        .pronunciation.first > .more { color: ${colors.secondary}; font-size: 0.75em; }
        .tags > .pronunciation-group-list:not(.all) .tag { display: none; }
        button.more { flex: none; padding: 0 6px; border: 1px solid ${colors.secondary}80; border-radius: 4px; background: none; color: ${colors.secondary}; font: inherit; font-size: 0.75em; line-height: 1.7; }
        .pronunciation-group { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 10px; }
        .pronunciation-group + .pronunciation-group { margin-top: 2px; }
        .pronunciation-list { display: contents; }
        .pronunciation { display: inline-flex; align-items: center; gap: 6px; }
        .tag.anki .label, .tag.contexts .label { background: ${colors.accent}; }
        .tag.not-anki { border: 1px solid ${colors.secondary}80; }
        .tag.not-anki .label { background: none; color: ${colors.secondary}; font-weight: normal; }
        .tag.anki-form { border: 1px solid ${colors.secondary}80; }
        .tag.anki-form .label { background: none; color: ${colors.text}; font-weight: normal; }
        .tag.lookups .label { background: #c2298a; }
        .tag.asking { display: none; }
        ol.definitions { margin: 6px 0 0; padding-left: 1.5em; }
        ol.definitions > li + li { margin-top: 8px; }
        /* Marked for the card's {marked-glossary} (MARKS): a definition, or a sense in one */
        ol.definitions li.marked { border-radius: 4px; background: ${colors.accent}1f; box-shadow: 0 0 0 2px ${colors.accent}1f; }
        ol.definitions li.marked::marker { color: ${colors.accent}; font-weight: bold; }
        /* Definitions out of sight aren't laid out or drawn until they come near (the glossary, not the li, so its number isn't clipped) */
        .glossary { margin-top: 3px; content-visibility: auto; contain-intrinsic-size: auto 100px; }
        /* Collapsible definitions, as Yomitan's: three lines of the glossary, fading out, and a button for the rest */
        ol.definitions > li > .expand { display: none; }
        ol.definitions > li.collapsible > .expand { display: block; width: 100%; padding: 0 4px; border: none; background: none; color: ${colors.accent};
            font: inherit; line-height: 1.2; text-align: right; }
        li.collapsible > .expand::after { content: "▴"; }
        li.collapsible.collapsed > .expand::after { content: "▾"; }
        li.collapse-check > .glossary, li.collapsible > .glossary { content-visibility: visible; }
        li.collapsible.collapsed > .glossary { max-height: calc(3 * 1.45em); overflow: hidden;
            -webkit-mask-image: linear-gradient(to bottom, black 50%, transparent); mask-image: linear-gradient(to bottom, black 50%, transparent); }
        li.collapse-test > .glossary { max-height: calc(3 * 1.45em + 0.2em); overflow: hidden; }
        .gloss-image-description { color: ${colors.secondary}; font-size: 0.85em; }
        details.gloss-image > summary { color: ${colors.accent}; }
        .glossary ul, .glossary ol { margin: 2px 0; padding-left: 1.3em; }
        /* Yomitan's theme variables and table styles, which dictionaries' styles.css build on: Jitendex's forms table
           only sets the cells' border widths, and its ◇ and example sentences take the text and background colours */
        .glossary { --text-color: ${colors.text}; --background-color: ${colors.background.takeIf { it != "transparent" } ?: "white"}; }
        .glossary table { table-layout: auto; border-collapse: collapse; }
        .glossary th, .glossary td { padding: 0.25em; border: 1px solid ${colors.secondary}; vertical-align: top; }
        .glossary thead, .glossary tfoot, .glossary th { font-weight: bold; background: ${colors.secondary}14; }
        .kanji .character { font-size: 3em; line-height: 1.1; }
        .back { display: inline-block; margin-bottom: 10px; padding: 3px 12px; border-radius: 14px; background: ${colors.accent}1f; color: ${colors.accent}; font-size: 0.9em; }
        .link { color: ${colors.accent}; text-decoration: underline; text-underline-offset: 2px; }
        .kanji-summary { margin-top: 4px; }
        .kanji-each { margin-top: 8px; padding-top: 6px; border-top: 1px solid ${colors.secondary}33; }
    """.trimIndent() + "\n" + Pronunciations.CSS
}
