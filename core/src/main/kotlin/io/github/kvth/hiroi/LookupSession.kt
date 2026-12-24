package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.anki.CardCreator
import io.github.kvth.hiroi.anki.CardData
import io.github.kvth.hiroi.anki.CardEditing
import io.github.kvth.hiroi.anki.CardEdits
import io.github.kvth.hiroi.anki.CardFormat
import io.github.kvth.hiroi.anki.DuplicateNoteException
import io.github.kvth.hiroi.anki.ExampleCorpus
import io.github.kvth.hiroi.anki.ExampleSentences
import io.github.kvth.hiroi.anki.Furigana
import io.github.kvth.hiroi.anki.Html
import io.github.kvth.hiroi.anki.MarkedGlossary
import io.github.kvth.hiroi.anki.Screenshots
import io.github.kvth.hiroi.anki.YomitanNoteData
import io.github.kvth.hiroi.anki.chosen
import io.github.kvth.hiroi.anki.contextKey
import io.github.kvth.hiroi.audio.AudioInfo
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.audio.AudioSource
import io.github.kvth.hiroi.audio.WordAudio
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionaryImages
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.dictionary.DictionaryStore
import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.Translator
import io.github.kvth.hiroi.dictionary.Wildcard
import io.github.kvth.hiroi.japanese.KanjiParts
import io.github.kvth.hiroi.japanese.KanjiStrokes
import io.github.kvth.hiroi.stats.LookupHistory
import io.github.kvth.hiroi.stats.WordComments
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.util.Base64
import java.util.concurrent.CancellationException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/** What a lookup came to: a [Message] to show instead of results, or results [Found] */
sealed interface Lookup {
    class Message(val text: String) : Lookup

    /**
     * [text] is the text the lookup ran on (for a card's sentence), [script] what shows the
     * results in the page (their beginning: the rest is added once it shows) and the styles
     * of the dictionaries in [styles], [notes] each result's Anki notes (by index), known
     * once Anki was asked and growing as cards are added.
     */
    class Found(
        val result: LookupResult,
        val text: String,
        val script: String,
        val styles: Set<String>,
        val notes: MutableMap<Int, MutableList<Long>>,
        /** What the web page the text is from said about it: its furigana, links and section, for cards */
        val page: PageMarkup = PageMarkup(),
        /** The kanji of the first result's word that have a card ([KanjiCards.characters]), for the word in short */
        val cardKanji: List<String> = emptyList(),
        /** The mark rule the first result's word is in, as its Anki tag has it ([LookupHost.wordRule]), for the word in short */
        val rule: WordRule? = null,
    ) : Lookup {
        /** Each result's existing notes with the same first field (Yomitan's duplicate check), by index. */
        val duplicates = HashMap<Int, List<Long>>()

        /**
         * With a [CardFormat.context], each result's notes with the same first field and their
         * contexts, by index: those without one are its [duplicates], the rest its other senses.
         */
        val contexts = HashMap<Int, MutableMap<Long, String>>()

        /** Those of [duplicates] whose cards are all new, not studied yet: a card can replace them ([CardFormat.replaceNew]) */
        @Volatile var unstudied: Set<Long> = emptySet()

        /**
         * Anki's answers, asked for as soon as the words are found, while the page is made: the
         * notes each result would duplicate (null if the check failed), and which words have a
         * note in the deck. Null where Anki isn't asked.
         */
        @Volatile var duplicateCheck: CompletableFuture<Duplicates?>? = null
        @Volatile var deckCheck: CompletableFuture<AnkiStatus?>? = null

        /** Whether the page has the duplicate check's answer (its card buttons wait for it), and the deck check's */
        @Volatile var cardsChecked = false
        @Volatile var deckStatus: AnkiStatus? = null

        /** The recording chosen in a result's audio menu, by index: what its card's {audio} gets. */
        val audio = HashMap<Int, AudioInfo>()

        /** The cards being added, by index: set to cancel one (its button tapped again). */
        val adding = ConcurrentHashMap<Int, AtomicBoolean>()

        /**
         * The script with the rest of the results (made after the first part shows), its
         * dictionaries' styles, and whether the page has it: not if a lookup from a
         * definition showed in its place first, until [LookupSession.back] brings these results back.
         */
        var rest: String? = null
        var restStyles: Set<String> = emptySet()
        var restShown = false
    }
}

/** The texts a [LookupSession] shows, which the platform has in the user's language; [LookupHost.text] gives each one. */
enum class LookupText {
    SEARCH_PREPARING_SUFFIX,
    /** The Japanese word Latin letters spell (an argument) */
    SECTION_JAPANESE,
    SECTION_MEANING,
    /** What was meant, perhaps (an argument) */
    SECTION_DID_YOU_MEAN,
    /** The text the words start with (an argument) */
    SECTION_COMPLETIONS,
    /** The text typed, which is a word too, and the words it starts (an argument) */
    SECTION_TYPED_AND_COMPLETIONS,
    NO_MATCH,
    SEARCH_MEANING_UNAVAILABLE,
    NO_DICTIONARIES,
    NO_ENABLED_DICTIONARIES,
    NOT_JAPANESE,
    /** Why (an argument) */
    LOOKUP_FAILED,
    AUDIO_NO_TTS,
    /** A source that has no recording (an argument) */
    AUDIO_MENU_NONE,
    /** The word (an argument) */
    AUDIO_MENU_TITLE,
    ANKI_IN_DECK,
    /** Why (an argument) */
    ANKI_UNREACHABLE,
    ANKI_DUPLICATE,
    ANKI_OVERWRITE,
    ANKI_ADD_AGAIN,
    /** How many notes (an argument) */
    ANKI_OPEN_NOTES,
    ANKI_CONTEXT_ONE,
    /** How many contexts (an argument) */
    ANKI_CONTEXTS,
    /** The contexts, a line each (an argument) */
    ANKI_CONTEXTS_DETAILS,
    ANKI_NO_CONTEXT,
    /** The word's other forms in Anki (an argument) */
    ANKI_OTHER_FORMS,
    ANKI_OPEN,
    ANKI_OVERWRITING,
    ANKI_REPLACE,
    ANKI_REPLACING,
    ANKI_REPLACED,
    ANKI_ADDING,
    /** The templates that failed (an argument) */
    ANKI_TEMPLATE_ERRORS,
    /** Why (an argument) */
    DEDUP_UPDATE_FAILED_TOAST,
    /** The note type (an argument) */
    DEDUP_UPDATED_TOAST,
    DEDUP_CHANGED_TOAST,
    ANKI_OVERWRITTEN,
    ANKI_ADDED,
    ANKI_ADD,
    /** Why (an argument) */
    ANKI_ADD_FAILED,
    /** The word, and how adding its card went (arguments) */
    ANKI_CARD_OF,
    /** The word (an argument) */
    COMMENT_TITLE,
    COMMENT_HINT,
}

/**
 * What a [LookupSession] needs of the platform it runs on: the results page it fills, its main
 * thread, its texts, sound, Anki and what a card is made from.
 */
interface LookupHost {
    /** Runs [action] on the main thread, unless the window the results are in is gone by then */
    fun onMain(action: () -> Unit)

    /** Runs [action] on the main thread, or [gone] if the window the results are in is closing or gone by then */
    fun onMain(action: () -> Unit, gone: () -> Unit)

    /** Runs [script] on the results page ([ResultsHtml.shell]), once it's loaded */
    fun runScript(script: String)

    fun text(text: LookupText, vararg args: Any): String

    /** Shows [text] briefly, over the results */
    fun toast(text: String)

    /** Shows [text] in full, over the results, until it's dismissed: for what a toast would cut off (it shows two lines) */
    fun message(text: String)

    /** Shows [text] briefly, over whatever is on screen: for what's done after the results are closed */
    fun notice(text: String)

    /** A line for the log: what happened, or [error] what went wrong */
    fun log(message: String, error: Throwable? = null)

    /** The title of what the text is from, for {document-title} */
    fun documentTitle(): String

    /** The text selected where the word was looked up, for {popup-selection-text} */
    fun selection(): String

    /** The address of the page the text is from, for {url}; empty if it isn't from one */
    fun pageUrl(): String

    /** Where a video was when the text was read, as its player showed it, for {playback-time}; empty without one */
    fun playbackTime(): String

    /** The version of Hiroi and the commit it was built from, for {hiroi-version} */
    fun hiroiVersion(): String

    /** The screenshot for {screenshot}, {screenshot-region} and {screenshot-picture}; nulls without one */
    fun screenshots(): Screenshots

    /** Translates [sentence], for {sentence-translation}; throws with the reason when it can't */
    fun translate(sentence: String): String

    /** Makes cards with the user's card format and Anki, with [clipboard] for {clipboard-text} */
    fun cardCreator(clipboard: String? = null): CardCreator

    /** The text on the clipboard, if any; on the main thread, as Android gives it only to the app in front */
    fun clipboardText(): String?

    /**
     * Opens Anki's card browser with [query], on the deck of [note] (one of the notes it finds),
     * if Anki is on this device; false if it isn't. Called off the main thread.
     */
    fun browseInLocalAnki(query: String, note: Long): Boolean

    /** Your words in Anki with [kanji], each with its marks' colour, the best known first; none without marks. Called off the main thread. */
    fun deckWords(kanji: String): List<Pair<String, Int>> = emptyList()

    /** The rule [kanji] is coloured by on the kanji page (Mature, Learning…), its name and colour; null if none or without marks. Called off the main thread. */
    fun kanjiRule(kanji: String): Pair<String, Int>? = null

    /** The mark rule [word]'s note in Anki matches first, for its Anki tag; null if none or without marks. Called off the main thread. */
    fun wordRule(word: String): WordRule? = null

    fun play(audio: ByteArray, volume: Int)

    /** Says [text] with text-to-speech; [onFailure] if it can't */
    fun speak(text: String, volume: Int, onFailure: () -> Unit)

    /** Yomitan's sound for no audio: "none", "click" or "bloop" */
    fun playFallback(sound: String, volume: Int)

    /** What audio source [source] is called */
    fun audioSourceLabel(source: AudioSource): String

    /** Offers [items] under [title], and calls [onChosen] with the one chosen */
    fun choose(title: String, items: List<String>, onChosen: (Int) -> Unit)

    /** Lets the user change [text] (several lines), with [hint] while it's empty, and calls [onDone] with it if they keep it */
    fun editText(title: String, text: String, hint: String, onDone: (String) -> Unit)

    /**
     * Lets the user choose what a card gets ([editing]): its sentence, which starts as the one
     * around the word, the word in bold, to cut shorter, take all of the text or correct; and under
     * More what the card format offers (its translation, a hint, the picture, tags, fields…).
     * Calls [onDone] with what was chosen, unless they cancel.
     */
    fun editCard(editing: CardEditing, onDone: (CardEdits) -> Unit)
}

/**
 * The notes each result would duplicate ([CardCreator.duplicates]), and those of them with no
 * card studied yet; with a [CardFormat.context], each result's notes with their [contexts] too
 * ([CardCreator.notesOf]), the duplicates those without one.
 */
class Duplicates(val notes: List<List<Long>>, val unstudied: Set<Long> = emptySet(), val contexts: List<Map<Long, String>> = emptyList())

/** A card button that's its icon, ＋ and Anki's card ([LookupSession.onCard]) */
const val CARD_ADD = "add"

/** A card button not shown: the word has notes, and Open in Anki shows instead */
const val CARD_IN_ANKI = "dup"

/** A card button that says what it does (adding, added) */
const val CARD_TEXT = "text"

/**
 * Looks words up in the [dictionaries] and fills a Yomitan-style results page with them, with
 * its "＋ Anki" and "Open in Anki" buttons, 🔊 and lookups from definitions. The page is the
 * [host]'s: [handle] takes what the page sends ([ResultsHtml]'s hiroi() messages). Its methods
 * are called on the host's main thread. Lookups and cards added go into [history], whose counts
 * the results show. Each word's comment in [comments] shows under it, its ✎ edits it, and its
 * card gets it as {comment}.
 */
class LookupSession(
    private val host: LookupHost,
    private val dictionaries: DictionaryDb,
    private val settings: DictionarySettings,
    private val anki: AnkiSettings,
    private val audioSettings: AudioSettings,
    private val wordAudio: WordAudio,
    colors: ResultsHtml.Colors,
    private val history: LookupHistory? = null,
    private val comments: WordComments? = null,
    /** Finds the example sentences a result's "Examples" shows */
    private val exampleSentences: ExampleSentences = ExampleSentences(),
) {
    private val worker = Executors.newSingleThreadExecutor()

    /** Adds the cards, apart from the lookups: the cards it's adding when the results close are still added ([close]) */
    private val cardWorker = Executors.newSingleThreadExecutor()

    /**
     * Asks Anki about the words found ([checkDuplicates], [checkDeck]), apart from the lookups,
     * so it needn't wait for the rest of the results to be made, nor for the next lookup.
     */
    private val ankiWorker = Executors.newSingleThreadExecutor()

    /** Counts the lookups that replace the results (not those from a definition): Anki isn't asked about words whose results were replaced */
    @Volatile private var lookupNumber = 0
    /** Looks up in all the dictionaries turned on: for the text's furigana, which aren't the results' */
    val translator = newTranslator(dictionaries)

    private fun newTranslator(store: DictionaryStore) =
        Translator(store, { settings.frequencySort(dictionaries) }, { settings.grouping() }, { settings.kinds(dictionaries) }) { settings.options() }

    /**
     * The term dictionaries lookups search, by title, as the search page's choice of dictionaries
     * has them ([DictionaryDb.scoped]); null for all those turned on. The results, their tabs and
     * their cards have only these dictionaries' words and definitions.
     */
    @Volatile var scope: Set<String>? = null
        set(value) {
            field = value
            searching = value?.let { newTranslator(dictionaries.scoped(it)) } ?: translator
        }

    /**
     * What a tile's tap does, with its word and reading: the search page searches the word
     * ([ResultsHtml.Page]'s tilesSearch); null to open the tile in place, as elsewhere.
     */
    @Volatile var onTileSearch: ((expression: String, reading: String) -> Unit)? = null

    /**
     * The results of [result] that are in the page with their card buttons, which Anki is asked
     * about: not the tiles that search their word ([onTileSearch]), which come after them.
     */
    private fun listed(result: LookupResult): List<TermGroup> {
        if (onTileSearch == null) return result.terms
        val tiles = result.sections.filter { it.tiles }.minOfOrNull { it.first } ?: return result.terms
        return result.terms.take(tiles)
    }

    /** What finds the results: [translator] in the dictionaries of the [scope] */
    @Volatile private var searching = translator
    private val styles by lazy { dictionaries.styles() } // read on the lookup thread
    private var generation = 0
    private var shown: Lookup.Found? = null

    /** The results that lookups from their definitions showed in place of, the last most recently ([lookUpIn]) */
    private val stack = ArrayList<Lookup.Found>()

    // The HTML itself is made on the lookup thread.
    val html = ResultsHtml(
        colors, { settings.aliases }, { kanjiParts }, { kanjiStrokes }, dictionaries::summaries, settings::look, exampleSources = { anki.exampleSources },
        collapsible = { settings.definitionsCollapsible }, kanjiByDictionary = { settings.kanjiByDictionary }, deckWords = host::deckWords, kanjiRule = host::kanjiRule, wordRule = host::wordRule,
        headwordMarks = { settings.headwordMarks(dictionaries.enabledDictionaries().map { it.title }) },
        existingForms = dictionaries::existingForms, commonestFirst = translator::commonestFirst,
    )

    /** The dictionaries whose styles the results page has, or are on their way to it */
    private val pageStyles: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /** The screen whose words [count] counted, and those words: each counts once per screen. Used on the lookup thread. */
    private var countedScreen: Any? = null
    private val countedWords = HashSet<String>()

    /**
     * Looks up the word at [offset] in [text] and calls [onResult] on the main thread, unless
     * another lookup or [cancel] came in between. With a [screen] (anything that tells one
     * screen from another), the word found counts as looked up in the [history], once per screen.
     * The words read as the furigana of the [page] the text is from says come first; its cards
     * have that furigana, and its link and section. [until]: the word found ends there at the
     * latest (a selection's end), the rest of [text] still its sentence.
     */
    fun lookUp(text: String, offset: Int, screen: Any? = null, page: PageMarkup = PageMarkup(), until: Int = text.length, onResult: (Lookup) -> Unit) =
        find("at $offset", text, onResult, markup = page) { searching.lookUp(text, offset, until = until)?.byFurigana(text, page.rubies)?.also { count(screen, it) } }

    /**
     * [found]'s word counted as looked up on [screen], as [lookUp] with one counts it: for a word
     * looked up without, as a finger slid over the text, that the finger stopped on.
     */
    fun countLookedUp(found: Lookup.Found, screen: Any) = worker.execute { count(screen, found.result) }

    /** [result]'s first word into the history, if it has a [screen] and the word wasn't counted on it yet; on the lookup thread */
    private fun count(screen: Any?, result: LookupResult) {
        val history = history ?: return
        if (screen == null) return
        val term = result.terms.firstOrNull() ?: return
        if (screen != countedScreen) {
            countedScreen = screen
            countedWords.clear()
        }
        if (countedWords.add(term.expression)) history.lookedUp(term.expression, term.reading)
    }

    /**
     * [text] in words with their readings, as Yomitan's scanning parser splits it, for [onResult]
     * on the main thread; nothing if there are no dictionaries or it fails.
     */
    fun parse(text: String, onResult: (List<List<Furigana.Segment>>) -> Unit) {
        worker.execute {
            val started = now()
            val words = runCatching { if (dictionaries.enabledDictionaries().isEmpty()) null else words(text) }
                .onFailure { host.log("Parsing the text failed", it) }.getOrNull() ?: return@execute
            host.log("Parsing ${text.length} characters took ${now() - started} ms")
            host.onMain { onResult(words) }
        }
    }

    /** [text] in words with their readings ([Furigana.forText]), on the lookup thread */
    private fun words(text: String): List<List<Furigana.Segment>> = Furigana.forText(text) { t, i ->
        translator.lookUp(t, i, definitions = false)?.terms?.firstOrNull()?.let { Furigana.TermGroupLike(it.source, it.expression, it.reading) }
    }

    /**
     * The search page's lookup of the word at [offset] in [text], as [lookUp]: with the words the
     * text from there may be the start of first, as tiles ([Translator.lookUpCompleting]).
     */
    fun lookUpCompleting(text: String, offset: Int, onResult: (Lookup) -> Unit) =
        find("at $offset", text, onResult) { searching.lookUpCompleting(text, offset) { typed, itself ->
            host.text(if (itself) LookupText.SECTION_TYPED_AND_COMPLETIONS else LookupText.SECTION_COMPLETIONS, typed)
        } }

    /**
     * The word [expression] read [reading] (any reading if empty), as a link to it asks for
     * (hiroi://word): its results without the other words a lookup of it finds ([Translator.lookUpWord]).
     */
    fun lookUpWord(expression: String, reading: String, onResult: (Lookup) -> Unit) =
        find("for $expression", expression, onResult) { searching.lookUpWord(expression, reading.ifEmpty { null }) }

    /**
     * A wildcard search ([Wildcard]), as [lookUp]; the result spans its longest text, which is
     * the text of [Lookup.Found]. The first suffix search says first that it prepares for that,
     * which takes a while once on big dictionaries.
     */
    fun lookUpWildcard(wildcard: Wildcard, onResult: (Lookup) -> Unit) =
        find("for ${wildcard.query}", wildcard.literal, onResult) { post ->
            if (dictionaries.needsSuffixKeys(wildcard) && !dictionaries.suffixSearchReady(scope)) post(Lookup.Message(host.text(LookupText.SEARCH_PREPARING_SUFFIX)))
            searching.lookUpWildcard(wildcard)
        }

    /**
     * A search of [query] in Latin letters ([Translator.lookUpLatin]), as [lookUp]: in sections,
     * the word [kana] is all of (the query typed as romaji), the words of its meaning (English,
     * German…), and what it might have been meant as if neither finds anything; [correctRomaji]:
     * romaji is searched as kana, so romaji one edit away counts too.
     */
    fun lookUpLatin(query: String, kana: String?, correctRomaji: Boolean, onResult: (Lookup) -> Unit) {
        val titles = Translator.SectionTitles(
            japanese = { host.text(LookupText.SECTION_JAPANESE, it) },
            meaning = host.text(LookupText.SECTION_MEANING),
            didYouMean = { host.text(LookupText.SECTION_DID_YOU_MEAN, it) },
        )
        find(
            "for $query", query, onResult,
            noMatch = { host.text(if (kana != null || dictionaries.meaningSearchAvailable(scope)) LookupText.NO_MATCH else LookupText.SEARCH_MEANING_UNAVAILABLE) },
        ) { searching.lookUpLatin(query, kana, correctRomaji, titles) }
    }

    /**
     * Runs [search] on the worker, which can [post] something to show before its outcome.
     * [noMatch]: what to say if it finds nothing.
     */
    private fun find(
        what: String,
        text: String,
        onResult: (Lookup) -> Unit,
        noMatch: () -> String = { host.text(LookupText.NO_MATCH) },
        /** Looked up from a definition of the results shown, which stay on [stack] */
        nested: Boolean = false,
        /** What the web page the text is from said about it ([Lookup.Found.page]) */
        markup: PageMarkup = PageMarkup(),
        search: (post: (Lookup) -> Unit) -> LookupResult?,
    ) {
        if (!nested) {
            clearStack()
            lookupNumber++
        }
        val lookup = lookupNumber
        val generation = ++generation
        fun post(outcome: Lookup) = host.onMain {
            if (generation == this.generation) onResult(outcome)
        }
        worker.execute {
            val started = now()
            var searched = started
            var page: ResultsHtml.Page? = null
            // Formatting big structured-content glossaries takes a while too, so it happens here as well.
            val outcome = runCatching {
                when {
                    !dictionaries.hasDictionaries() -> Lookup.Message(host.text(LookupText.NO_DICTIONARIES))
                    dictionaries.enabledDictionaries().isEmpty() -> Lookup.Message(host.text(LookupText.NO_ENABLED_DICTIONARIES))
                    else -> when (val result = search(::post).also { searched = now() }) {
                        null -> Lookup.Message(host.text(LookupText.NOT_JAPANESE))
                        else -> if (result.terms.isEmpty() && result.kanji.isEmpty()) {
                            Lookup.Message(noMatch())
                        } else {
                            val frequencies = ResultsHtml.Frequencies(
                                average = settings.averageFrequencies,
                                occurrenceBased = dictionaries.enabledDictionaries().filter { it.frequencyMode == "occurrence-based" }.mapTo(HashSet()) { it.title },
                            )
                            // Anki is asked now, while the page is made; its Anki tags and card buttons wait for the answers, hidden
                            val duplicateCheck = checkDuplicates(listed(result), lookup)
                            val deckCheck = checkDeck(listed(result), lookup)
                            val results = html.Page(
                                result, AnkiStatus.ASKING.takeIf { anki.enabled }, styles, anki.cardFormat.complete, frequencies,
                                dictionaries::findMedia, audioSettings.enabled, pageStyles::contains, tabs(), settings.pitchAccents(), dictionaries::findTags, anki.compactTags,
                                lookups = { history?.stats(it) }, comments = comments?.let { it::get }, checkingCards = duplicateCheck != null,
                                tilesSearch = onTileSearch != null, tabPicker = onTabs != null,
                            ).also { page = it }
                            val script = results.show(FIRST_PART)
                            val cardKanji = result.terms.firstOrNull()?.let { KanjiCards.characters(it, kanjiParts) }.orEmpty()
                            val rule = result.terms.firstOrNull()?.let { host.wordRule(it.expression) }
                            Lookup.Found(result, text, script, results.styledSoFar, notes = HashMap(), page = markup, cardKanji = cardKanji, rule = rule).also {
                                it.duplicateCheck = duplicateCheck
                                it.deckCheck = deckCheck
                            }
                        }
                    }
                }
            }.getOrElse {
                host.log("Lookup failed", it)
                Lookup.Message(host.text(LookupText.LOOKUP_FAILED, it.message ?: it.javaClass.simpleName))
            }
            host.log("Lookup $what took ${now() - started} ms (search ${searched - started} ms)")
            post(outcome)
            // Then the results that didn't fit the first part, added to the page once it shows
            if (outcome !is Lookup.Found || generation != this.generation) return@execute
            val made = now()
            val rest = runCatching { page?.rest() }.onFailure { host.log("Making the rest of the results failed", it) }.getOrNull() ?: return@execute
            val styles = page?.styledSoFar.orEmpty()
            host.log("The rest of the results took ${now() - made} ms (${rest.length / 1024} KB)")
            host.onMain {
                outcome.rest = rest
                outcome.restStyles = styles
                if (shown === outcome) showRest(outcome)
            }
        }
    }

    /** The tabs results show in: each term dictionary's of the [scope], in the dictionaries' order, and 漢字 if a kanji dictionary is on */
    private fun tabs(): ResultsHtml.Tabs {
        val byDictionary = settings.tabs(dictionaries)
        val scope = scope
        val enabled = dictionaries.enabledDictionaries()
        val searched = enabled.filter { scope == null || it.title in scope }
        return ResultsHtml.Tabs(byDictionary, searched.mapNotNull { byDictionary[it.title] }.distinct(), enabled.any { it.kanji > 0 })
    }

    /** Shows the tab chosen last, or All if the results shown have none in it (keeping it for the next ones) */
    private fun useLastTab() = host.runScript("useTab(${JSONObject.quote(settings.lastTab)})")

    /**
     * Told the results' tabs when they're chosen from outside the page (its bar hidden): each with
     * how many results it has, All ("") first, and the one chosen; whenever results with more
     * than one show, and when another is chosen ([selectTab]). Set before the first lookup.
     */
    @Volatile var onTabs: ((tabs: List<Pair<String, Int>>, selected: String) -> Unit)? = null
        set(value) {
            field = value
            // Results without tabs say so too, rather than nothing
            host.runScript("window.tabPicker = ${value != null};")
        }

    /** Shows the results in [tab] ("" for All), from their top, and the next results too */
    fun selectTab(tab: String) {
        settings.lastTab = tab
        host.runScript("useTab(${JSONObject.quote(tab)}); window.scrollTo(0, 0);")
    }

    /** Drops the lookup in progress, and the shown results' buttons. */
    fun cancel() {
        generation++
        lookupNumber++
        shown = null
        clearStack()
    }

    /** The rest of [found]'s results, into the page, once */
    private fun showRest(found: Lookup.Found) {
        val rest = found.rest ?: return
        if (found.restShown) return
        found.restShown = true
        pageStyles += found.restStyles
        host.runScript(rest)
        // Its Anki tags and card buttons, if Anki answered before it came
        if (found.cardsChecked) showCardChecks(found, all = false)
        if (found.deckStatus != null) showDeckCheck(found)
    }

    private fun clearStack() {
        if (stack.isEmpty()) return
        stack.clear()
        host.runScript("clearStack()")
    }

    /**
     * Looks up the word at [offset] in [text], a definition of the results shown (or the word a
     * link in one goes to), as Yomitan's nested popups do: its results show in their place, with
     * a bar back to them. Nothing happens if it finds nothing.
     */
    private fun lookUpIn(text: String, offset: Int) {
        val parent = shown ?: return
        find("in a definition at $offset", text, { showNested(parent, it) }, nested = true) { searching.lookUp(text, offset) }
    }

    /**
     * Shows kanji [character]'s card alone, in place of the results shown, as [lookUpIn]: a part
     * of a kanji, or one built with it, tapped on a card. If no kanji dictionary has it, a card
     * with what it's built from and what's built with it.
     */
    private fun lookUpKanji(character: String) {
        val parent = shown ?: return
        find("for kanji $character", character, { showNested(parent, it) }, nested = true) { kanjiCard(character) }
    }

    /**
     * Kanji [character]'s card alone, as [lookUp] (no words written with it): a kanji or radical
     * written by hand. If no kanji dictionary has it, a card with what it's built from and what's built with it.
     */
    fun lookUpKanji(character: String, onResult: (Lookup) -> Unit) =
        find("for kanji $character", character, onResult) { kanjiCard(character) }

    /**
     * Common words written with [kanji], as expression and reading, for [onResult] on the main
     * thread: those it starts or ends, the commonest first ([Translator.commonWordsWith]), [limit]
     * at most; not [kanji] itself.
     */
    fun wordsWith(kanji: String, limit: Int, onResult: (List<Pair<String, String>>) -> Unit) {
        worker.execute {
            val words = runCatching {
                searching.commonWordsWith(kanji, limit).map { it.expression to it.reading }
            }.onFailure { host.log("Finding words with $kanji failed", it) }.getOrDefault(emptyList())
            host.onMain { onResult(words) }
        }
    }

    /**
     * Puts the other words with [word] in them in its "Words with" rows, which the page asked for
     * as one was opened ([Translator.wordsWith]); saying first that suffix search is being prepared,
     * if it is, as that takes a while once on big dictionaries.
     */
    private fun showWordsWith(word: String) {
        fun set(html: String) = host.onMain { host.runScript("setWordsWith(${JSONObject.quote(word)}, ${JSONObject.quote(html)})") }
        worker.execute {
            if (!dictionaries.suffixSearchReady(scope)) set(Html.escape(host.text(LookupText.SEARCH_PREPARING_SUFFIX)))
            val started = now()
            val words = runCatching { html.wordsWith(word, searching.wordsWith(word, WORDS_WITH), WORDS_WITH) }
                .onFailure { host.log("Finding words with $word failed", it) }.getOrNull() ?: return@execute
            host.log("Finding words with $word took ${now() - started} ms")
            set(words)
        }
    }

    /**
     * A wildcard search ([Wildcard]) from a result's "Words with" ("All ›"), shown as a word looked
     * up in a definition is ([lookUpIn]): in place of the results shown, with a bar back to them.
     */
    private fun lookUpWildcardIn(query: String) {
        val parent = shown ?: return
        val wildcard = Wildcard.parse(query) ?: return
        find("for $query", wildcard.literal, { showNested(parent, it) }, nested = true) { searching.lookUpWildcard(wildcard) }
    }

    /** [character]'s kanji entries, or the card of its parts if there are none but [kanjiParts] has it; on the lookup thread */
    private fun kanjiCard(character: String): LookupResult {
        val result = searching.lookUpKanji(character)
        return if (result.kanji.isNotEmpty() || kanjiParts?.has(character) != true) result
        else result.copy(kanji = listOf(KanjiEntry(character, "", "", "", emptyList())))
    }

    /** [outcome] in place of [parent] (still shown), with a bar back to it; nothing if it found nothing */
    private fun showNested(parent: Lookup.Found, outcome: Lookup) {
        if (outcome !is Lookup.Found || shown !== parent) return
        stack += parent
        host.runScript("pushResults()")
        show(outcome, back = parent.result.terms.firstOrNull()?.expression ?: parent.text)
    }

    /** What kanji are built from ([KanjiParts]), read on the lookup thread the first time a card needs it */
    private val kanjiParts: KanjiParts? by lazy {
        runCatching { KanjiParts.get() }.onFailure { host.log("Reading the kanji parts failed", it) }.getOrNull()
    }

    /** Kanji's strokes and trees of parts ([KanjiStrokes]), read on the lookup thread the first time a card needs them */
    private val kanjiStrokes: KanjiStrokes? by lazy {
        runCatching { KanjiStrokes.get() }.onFailure { host.log("Reading the kanji strokes failed", it) }.getOrNull()
    }

    /** Puts kanji [character]'s stroke order and tree in its "Strokes" rows, which the page asked for as one was opened */
    private fun showStrokes(character: String) {
        worker.execute {
            val strokes = runCatching { html.kanjiStrokes(character) }.onFailure { host.log("Drawing the strokes of $character failed", it) }.getOrNull()
                ?: return@execute
            host.onMain { host.runScript("setStrokes(${JSONObject.quote(character)}, ${JSONObject.quote(strokes)})") }
        }
    }

    /** Back to the results a lookup from their definitions showed in place of ([lookUpIn]); false if there are none. */
    fun back(): Boolean {
        val parent = stack.removeLastOrNull() ?: return false
        generation++
        shown = parent
        host.runScript("popResults()")
        useLastTab()
        showRest(parent)
        // Anki's answers that came while they weren't shown (or changed by cards added since), and comments changed since
        showComments(parent)
        val terms = listed(parent.result)
        parent.duplicateCheck = checkDuplicates(terms, lookupNumber)
        parent.deckCheck = checkDeck(terms, lookupNumber)
        showAnki(parent)
        return true
    }

    /** Shows [found] in the page */
    fun show(found: Lookup.Found) = show(found, null)

    /** [back]: the word of the results it's looked up from, for the bar back to them */
    private fun show(found: Lookup.Found, back: String?) {
        shown = found
        pageStyles += found.styles
        host.runScript(found.script)
        useLastTab()
        if (back != null) host.runScript("backBar(${JSONObject.quote(back)})")
        showAnki(found)
        // Without a duplicate check, the card buttons add as they are; with one, once it's answered (showCardChecks)
        if (anki.cardFormat.complete && found.duplicateCheck == null) tellAddable(found)
        if (audioSettings.enabled && audioSettings.autoPlay && found.result.terms.isNotEmpty()) playAudio(0)
    }

    /**
     * What the results page sends: a JSON object whose "type" says what was tapped (hiroi() in
     * [ResultsHtml]'s script). Unknown ones are ignored.
     */
    fun handle(message: String) {
        val m = runCatching { JSONObject(message) }.getOrNull() ?: return
        when (m.optString("type")) {
            "addCard" -> addCard(m.optInt("index", -1), MarkedGlossary.Mark.list(m.optJSONArray("marks")))
            "editCard" -> editCard(m.optInt("index", -1), MarkedGlossary.Mark.list(m.optJSONArray("marks")))
            "openNote" -> openNote(m.optInt("index", -1))
            "playAudio" -> playAudio(m.optInt("index", -1))
            "audioMenu" -> audioMenu(m.optInt("index", -1))
            "lookUpIn" -> lookUpIn(m.optString("text"), m.optInt("offset"))
            "lookUpKanji" -> lookUpKanji(m.optString("character"))
            "kanjiStrokes" -> showStrokes(m.optString("character"))
            "wordsWith" -> showWordsWith(m.optString("word"))
            "wildcardIn" -> lookUpWildcardIn(m.optString("query"))
            "examples" -> showExamples(m.optString("word"), m.optString("reading"))
            "examplePage" -> showExamplePage(m.optString("word"), m.optString("reading"), m.optString("particle").ifEmpty { null }, m.optBoolean("before"), m.optInt("from"))
            "playExample" -> playExample(m.optString("url"))
            "exampleImage" -> showExampleImage(m.optString("url"))
            // A tab was chosen: the next results show in it too
            "selectTab" -> settings.lastTab = m.optString("tab")
            "tabs" -> m.optJSONArray("tabs")?.let { tabs ->
                val counts = (0 until tabs.length()).mapNotNull { i -> tabs.optJSONArray(i)?.let { it.optString(0) to it.optInt(1) } }
                onTabs?.invoke(counts, m.optString("selected"))
            }
            "back" -> back()
            "searchTile" -> shown?.result?.terms?.getOrNull(m.optInt("index", -1))?.let { onTileSearch?.invoke(it.expression, it.reading) }
            "comment" -> editComment(m.optInt("index", -1))
        }
    }

    // ---- Comments ---------------------------------------------------------------------------

    /** The words whose comments were changed (word and reading), for results shown again from the [stack], which have the old ones */
    private val changedComments = HashSet<Pair<String, String>>()

    /** Lets the user write or change result [index]'s comment; the results of the same word show it */
    private fun editComment(index: Int) {
        val comments = comments ?: return
        val found = shown ?: return
        val term = found.result.terms.getOrNull(index) ?: return
        val old = comments.get(term.expression, term.reading).orEmpty()
        host.editText(host.text(LookupText.COMMENT_TITLE, term.expression), old, host.text(LookupText.COMMENT_HINT)) { text ->
            comments.set(term.expression, term.reading, text)
            changedComments += term.expression to term.reading
            if (shown === found) showComments(found)
        }
    }

    /** The comments of [found]'s words whose comments changed, into the page */
    private fun showComments(found: Lookup.Found) {
        val comments = comments ?: return
        for ((i, term) in found.result.terms.withIndex()) {
            if (term.expression to term.reading !in changedComments) continue
            host.runScript("setComment($i, ${JSONObject.quote(comments.get(term.expression, term.reading).orEmpty())})")
        }
    }

    // ---- Audio ------------------------------------------------------------------------------

    private val audioWorker = Executors.newSingleThreadExecutor()

    /** Recordings already downloaded, by URL, so playing one again needs no download. */
    private val downloaded = HashMap<String, ByteArray>()

    private fun download(info: AudioInfo): ByteArray? {
        val url = info.url ?: return null
        synchronized(downloaded) { downloaded[url] }?.let { return it }
        return wordAudio.download(info)?.also { synchronized(downloaded) { downloaded[url] = it } }
    }

    /**
     * Plays result [index]'s word: the recording chosen in its menu, else the first one the
     * sources have, in their order, as Yomitan's 🔊 button does; the fallback sound if none has one.
     */
    private fun playAudio(index: Int) {
        val found = shown ?: return
        val term = found.result.terms.getOrNull(index) ?: return
        val chosen = found.audio[index]
        host.runScript("audioState($index, 'loading')")
        audioWorker.execute {
            val audio = if (chosen != null) {
                if (chosen.speak != null) WordAudio.Found(chosen, null) else download(chosen)?.let { WordAudio.Found(chosen, it) }
            } else {
                audioSettings.sources.firstNotNullOfOrNull { source ->
                    wordAudio.infos(source, term.expression, term.reading).firstNotNullOfOrNull { info ->
                        if (info.speak != null) WordAudio.Found(info, null) else download(info)?.let { WordAudio.Found(info, it) }
                    }
                }
            }
            host.onMain {
                if (shown !== found) return@onMain
                host.runScript("audioState($index, '${if (audio == null) "none" else ""}')")
                host.log("Audio for ${term.expression}: ${audio?.let { "${it.info.source.type} ${it.info.url ?: "(speech)"} ${it.bytes?.size ?: 0} bytes" } ?: "none"}")
                val bytes = audio?.bytes
                val volume = audioSettings.volume
                when {
                    audio == null -> host.playFallback(audioSettings.fallbackSound, volume)
                    bytes != null -> host.play(bytes, volume)
                    else -> host.speak(audio.info.speak.orEmpty(), volume) {
                        host.runScript("audioState($index, 'none')")
                        host.toast(host.text(LookupText.AUDIO_NO_TTS))
                        host.playFallback(audioSettings.fallbackSound, volume)
                    }
                }
            }
        }
    }

    /**
     * Yomitan's audio menu: every recording each source has for result [index], to play one; the
     * one picked is also what the result's card gets for {audio}.
     */
    private fun audioMenu(index: Int) {
        val found = shown ?: return
        val term = found.result.terms.getOrNull(index) ?: return
        val sources = audioSettings.sources
        host.runScript("audioState($index, 'loading')")
        audioWorker.execute {
            val choices = sources.flatMap { source ->
                val infos = wordAudio.infos(source, term.expression, term.reading)
                if (infos.isEmpty()) listOf(source to null) else infos.map { info -> source to info.takeIf { it.speak != null || download(it) != null } }
            }
            host.onMain {
                if (shown !== found) return@onMain
                host.runScript("audioState($index, '')")
                val labels = choices.map { (source, info) ->
                    val name = host.audioSourceLabel(source) + (info?.name?.let { " · $it" } ?: "")
                    if (info == null) host.text(LookupText.AUDIO_MENU_NONE, name) else name
                }
                host.choose(host.text(LookupText.AUDIO_MENU_TITLE, term.expression), labels) { which ->
                    val info = choices[which].second ?: return@choose
                    found.audio[index] = info
                    playAudio(index)
                }
            }
        }
    }

    // ---- Anki -------------------------------------------------------------------------------

    /**
     * Looks for notes each of [terms] would duplicate, on the Anki thread, as soon as they're
     * found, and which of them aren't studied yet if a card may replace those
     * ([CardFormat.replaceNew]): their card buttons wait for it ([showAnki]). Null if duplicates
     * aren't checked; the answer is null if the check failed, or was dropped as lookup [lookup]
     * was replaced by then.
     */
    private fun checkDuplicates(terms: List<TermGroup>, lookup: Int): CompletableFuture<Duplicates?>? {
        val format = anki.cardFormat
        if (!format.complete || !format.checkForDuplicates || terms.isEmpty()) return null
        return CompletableFuture.supplyAsync({
            if (lookup != lookupNumber) null
            else runCatching {
                val creator = host.cardCreator()
                val all = creator.notesOf(terms)
                // A card's button adds one without a context
                val notes = all.map { it.filterValues(String::isEmpty).keys.toList() }
                val ids = notes.flatten().distinct()
                val unstudied = if (!format.replacesNew || ids.isEmpty()) emptySet()
                else runCatching { ids.toSet() - creator.studied(ids) }.onFailure { host.log("Asking which notes are studied failed", it) }.getOrDefault(emptySet())
                Duplicates(notes, unstudied, if (format.context != null) all else emptyList())
            }.onFailure { host.log("Duplicate check failed", it) }.getOrNull()
        }, ankiWorker)
    }

    /** Asks Anki which of [terms] have a note in the deck, on the Anki thread after [checkDuplicates], as it does */
    private fun checkDeck(terms: List<TermGroup>, lookup: Int): CompletableFuture<AnkiStatus?>? {
        if (!anki.enabled || terms.isEmpty()) return null
        return CompletableFuture.supplyAsync({ if (lookup != lookupNumber) null else ankiStatus(terms) }, ankiWorker)
    }

    /** Shows Anki's answers about [found]'s words in the page once they come (at once if they have), while it's shown */
    private fun showAnki(found: Lookup.Found) {
        found.duplicateCheck?.thenAccept { duplicates ->
            host.onMain { if (shown === found) duplicatesChecked(found, duplicates) }
        }
        found.deckCheck?.thenAccept { status ->
            host.onMain { if (shown === found && status != null) deckChecked(found, status) }
        }
    }

    /**
     * Changes the buttons of [found]'s results that would duplicate a note as Yomitan does:
     * "Already in Anki" (prevent), "Overwrite" or "＋ Anki again" (add another), or "Replace" if
     * that note isn't studied yet ([CardFormat.replaceNew]), with "Open in Anki" on the existing
     * notes; the other card buttons show. They show too if the check failed ([duplicates] null),
     * as a card is checked again as it's added.
     */
    private fun duplicatesChecked(found: Lookup.Found, duplicates: Duplicates?) {
        found.unstudied = duplicates?.unstudied.orEmpty()
        for ((i, ids) in duplicates?.notes.orEmpty().withIndex()) {
            if (ids.isEmpty()) continue
            found.duplicates[i] = ids
            val notes = found.notes.getOrPut(i) { mutableListOf() }
            notes += ids.filter { it !in notes }
        }
        // Open in Anki opens all of the word's notes, whatever their contexts
        for ((i, contexts) in duplicates?.contexts.orEmpty().withIndex()) {
            if (contexts.isEmpty()) continue
            found.contexts[i] = contexts.toMutableMap()
            val notes = found.notes.getOrPut(i) { mutableListOf() }
            notes += contexts.keys.filter { it !in notes }
        }
        found.cardsChecked = true
        showCardChecks(found, all = true)
    }

    /**
     * The duplicate check's answer on [found]'s card buttons: with [all], on each one (but those
     * of cards being added), else only on those still waiting for it (the rest of the results,
     * added to the page after it came).
     */
    private fun showCardChecks(found: Lookup.Found, all: Boolean) {
        val buttons = JSONObject()
        for (i in found.duplicates.keys.sorted()) {
            val label = cardLabel(found, i)
            val enabled = label != LookupText.ANKI_DUPLICATE
            val open = openLabel(found, i)
            val kind = cardKind(found, i, label)
            val count = found.notes[i].orEmpty().size
            buttons.put(i.toString(), JSONArray().put(host.text(label)).put(enabled).put(open).put(kind).put(count))
            onCard?.invoke(i, host.text(label), enabled, kind, count > 0)
            host.runScript("inAnki($i, ${JSONObject.quote(host.text(LookupText.ANKI_IN_DECK))})")
            if (all && !found.adding.containsKey(i)) host.runScript("duplicate($i, ${JSONObject.quote(host.text(label))}, $enabled, ${JSONObject.quote(open)}, '$kind', $count)")
        }
        // Words whose notes all have a context: the button adds one without, but they're in Anki
        for (i in found.contexts.keys.sorted()) {
            if (i !in found.duplicates) {
                host.runScript("inAnki($i, ${JSONObject.quote(host.text(LookupText.ANKI_IN_DECK))})")
                host.runScript("openNotes($i, ${JSONObject.quote(openLabel(found, i))}, ${found.notes[i].orEmpty().size})")
                // In Anki, if only with a context: the word in short opens its note too
                val label = cardLabel(found, i)
                onCard?.invoke(i, host.text(label), label != LookupText.ANKI_DUPLICATE, cardKind(found, i, label), !found.notes[i].isNullOrEmpty())
            }
            showContexts(found, i)
        }
        showOtherForms(found)
        host.runScript("cardsChecked($buttons)")
        if (all) tellAddable(found)
    }

    /** [onCard] told of [found]'s card buttons that add a card as they are, those that would duplicate nothing (or aren't checked) */
    private fun tellAddable(found: Lookup.Found) {
        val onCard = onCard ?: return
        for (i in found.result.terms.indices) {
            if (i in found.duplicates || i in found.contexts || found.adding.containsKey(i)) continue
            onCard(i, host.text(LookupText.ANKI_ADD), true, CARD_ADD, !found.notes[i].isNullOrEmpty())
        }
    }

    /** What [found]'s result [index]'s Open in Anki says: with how many notes, if there are several */
    private fun openLabel(found: Lookup.Found, index: Int): String {
        val notes = found.notes[index].orEmpty()
        return if (notes.size > 1) host.text(LookupText.ANKI_OPEN_NOTES, notes.size) else host.text(LookupText.ANKI_OPEN)
    }

    /**
     * The tag after the word's Anki tag that says how many contexts its notes have ("2 contexts"),
     * tapped which: when it has more than one note, or one with a context.
     */
    private fun showContexts(found: Lookup.Found, index: Int) {
        val contexts = found.contexts[index]?.values?.distinct() ?: return
        if (contexts.size < 2 && contexts.none(String::isNotEmpty)) return
        val label = if (contexts.size == 1) host.text(LookupText.ANKI_CONTEXT_ONE) else host.text(LookupText.ANKI_CONTEXTS, contexts.size)
        val lines = contexts.sortedBy { it.isEmpty() }.joinToString("\n") { if (it.isEmpty()) host.text(LookupText.ANKI_NO_CONTEXT) else "“$it”" }
        host.runScript("contextsTag($index, ${JSONObject.quote(label)}, ${JSONObject.quote(host.text(LookupText.ANKI_CONTEXTS_DETAILS, lines))})")
    }

    /**
     * The ⚠ by the card buttons of [found]'s words with another form in Anki ([LookupResult.otherForms]):
     * a result of its own with notes, or a headword with a note in the deck. Not for a word in Anki itself.
     */
    private fun showOtherForms(found: Lookup.Found) {
        val terms = found.result.terms
        fun inAnki(form: String) = !found.deckStatus?.notes?.get(form).isNullOrEmpty() ||
            terms.indices.any { terms[it].expression == form && !found.notes[it].isNullOrEmpty() }
        for (i in terms.indices) {
            if (!found.notes[i].isNullOrEmpty() || inAnki(terms[i].expression)) continue
            val forms = found.result.otherForms(i).filter(::inAnki)
            if (forms.isNotEmpty()) host.runScript("otherForms($i, ${JSONObject.quote(host.text(LookupText.ANKI_OTHER_FORMS, forms.joinToString("、")))})")
        }
    }

    /** Tags [found]'s words that have a note in the deck by [status], and shows the others' tags (or none and why) */
    private fun deckChecked(found: Lookup.Found, status: AnkiStatus) {
        for ((i, term) in found.result.terms.withIndex()) {
            val ids = status.notes[term.expression].orEmpty()
            if (ids.isEmpty()) continue
            val notes = found.notes.getOrPut(i) { mutableListOf() }
            notes += ids.filter { it !in notes }
        }
        found.deckStatus = status
        showDeckCheck(found)
    }

    /** The deck check's answer on [found]'s Anki tags, those of the rest of the results too once they're in the page */
    private fun showDeckCheck(found: Lookup.Found) {
        for ((i, notes) in found.notes) {
            if (notes.isNotEmpty()) host.runScript("inAnki($i, ${JSONObject.quote(host.text(LookupText.ANKI_IN_DECK))})")
        }
        showOtherForms(found)
        host.runScript("ankiChecked(${found.deckStatus?.error?.let(JSONObject::quote) ?: "null"})")
    }

    /**
     * What a card from result [index] is made of; [marks]: what's marked of its definitions, for
     * {marked-glossary}; [edits] what was chosen by hand for it.
     */
    private fun cardData(found: Lookup.Found, index: Int, marks: List<MarkedGlossary.Mark>, edits: CardEdits): CardData {
        // Found by meaning, the card has the whole entry, as for the word looked up
        val term = found.result.terms[index].full()
        val start = found.result.start
        return CardData(
            term, found.text, start, start + term.source.length,
            documentTitle = host.documentTitle(),
            url = host.pageUrl(),
            sectionUrl = PageAddress.section(host.pageUrl(), found.page.anchor),
            linkUrl = found.page.linkAt(start, start + term.source.length).orEmpty(),
            parse = ::words,
            rubies = found.page.rubies,
            selection = host.selection(),
            marked = MarkedGlossary.term(found.result.terms[index], marks),
            comment = comments?.get(term.expression, term.reading).orEmpty(),
            audio = found.audio[index],
            // The recordings played are kept, so the card needn't download them again
            downloadAudio = ::download,
            translate = host::translate,
            frequencySort = settings.frequencySort(dictionaries),
            kanjiParts = kanjiParts,
            kanjiStrokes = kanjiStrokes,
            aliases = settings.aliases,
            playbackTime = host.playbackTime(),
            hiroiVersion = host.hiroiVersion(),
            // Its answers kept, so the card needn't ask again for the examples on screen
            examples = exampleSentences,
            exampleSources = anki.exampleSources,
            examplesPerSource = anki.examplesPerSource,
            sentenceParsing = settings.sentenceParsing,
            edits = edits,
            conjugationRows = anki.conjugationCardRows,
        )
    }

    /** Asks Anki which of the headwords already have a note, if a deck is set up. */
    private fun ankiStatus(terms: List<TermGroup>): AnkiStatus? {
        if (!anki.enabled || terms.isEmpty()) return null
        return try {
            // The words' other headwords too, for their ⚠ (showOtherForms)
            AnkiStatus(anki.client().notesInDeck(anki.deck, anki.field, terms.flatMap { t -> t.headwords.map { it.expression } + t.expression }.distinct()))
        } catch (e: Exception) {
            host.log("Anki check failed", e)
            AnkiStatus(emptyMap(), host.text(LookupText.ANKI_UNREACHABLE, e.message ?: e.javaClass.simpleName))
        }
    }

    /**
     * Lets the user choose what result [index]'s card gets (its button long-pressed): its
     * sentence, starting from the one around the word, and what More offers; and makes the card
     * with it ([addCard]).
     */
    private fun editCard(index: Int, marks: List<MarkedGlossary.Mark>) {
        val found = shown ?: return
        if (found.adding.containsKey(index)) return
        val term = found.result.terms.getOrNull(index)?.full() ?: return
        val text = found.text
        val start = found.result.start
        val word = start to (start + term.source.length).coerceAtMost(text.length)
        if (word.first !in 0..<word.second) return
        val sentence = YomitanNoteData.sentence(text, word.first, word.second, settings.sentenceParsing)
        val editing = CardEditing(
            text, sentence, word, anki.cardFormat,
            translate = { what, done ->
                editWorker.execute {
                    val result = runCatching { host.translate(what) }
                    host.onMain { done(result) }
                }
            },
            decks = { done ->
                editWorker.execute {
                    val result = runCatching { anki.client().deckNames() }
                    host.onMain { done(result) }
                }
            },
            notes = { done ->
                editWorker.execute {
                    val result = runCatching { host.cardCreator().wordNotes(term) }
                    host.onMain { done(result) }
                }
            },
        )
        host.editCard(editing) { edits -> if (shown === found) addCard(index, marks, edits) }
    }

    /** Translates the sentence and asks Anki for its decks while a card's dialog is open, apart from the lookups and cards */
    private val editWorker = Executors.newSingleThreadExecutor()

    /**
     * Makes a note from result [index] with the card format, or overwrites the note it duplicates
     * if the format says so, or replaces it if it isn't studied yet ([CardFormat.replaceNew]);
     * its button then shows how it went. [marks]: what's marked of its
     * definitions, for {marked-glossary}; [edits] what was chosen by hand for it (＋ Anki
     * long-pressed): its sentence, the picture and the rest. With a context typed there
     * ([CardFormat.context]) or what to do about duplicates chosen ([CardEdits.duplicate]), the
     * duplicates the button was made for don't count: Anki is asked for those with that context
     * as the card is made, and they're replaced, overwritten or added to as chosen, else as the
     * format says. While it's being made its button cancels it: the note isn't added unless it's
     * on its way to Anki by then.
     */
    private fun addCard(index: Int, marks: List<MarkedGlossary.Mark>, edits: CardEdits = CardEdits()) {
        val found = shown ?: return
        if (index !in found.result.terms.indices) return
        val format = anki.cardFormat
        val context = contextKey(edits.context).takeIf { format.context != null && it.isNotEmpty() }
        val chosen = edits.duplicate
        // Anki asked again as it's made, for the duplicates of what the dialog chose
        val fresh = context != null || chosen != null
        val replace = !fresh && replaceable(found, index)
        val overwrite = found.duplicates[index]?.firstOrNull()?.takeIf { !fresh && (format.overwrites || replace) }
        found.adding.remove(index)?.let { cancelled ->
            cancelled.set(true)
            resetCard(found, index)
            return
        }
        val cancelled = AtomicBoolean()
        found.adding[index] = cancelled
        val making = when {
            replace || chosen == CardEdits.Duplicate.REPLACE -> LookupText.ANKI_REPLACING
            overwrite != null || chosen == CardEdits.Duplicate.OVERWRITE -> LookupText.ANKI_OVERWRITING
            else -> LookupText.ANKI_ADDING
        }
        setCard(index, making, true)
        val data = cardData(found, index, marks, edits)
        // {screenshot} is the whole screen, {screenshot-region} just the box or region, {screenshot-box} where that is
        val screenshots = host.screenshots().chosen(edits.picture)
        data.screenshotBox = screenshots.box
        // On no picture (text that isn't on one), the whole screen, with the box where it is on that
        val picture = screenshots.picture ?: screenshots.full
        data.screenshotPictureBox = if (screenshots.picture != null) screenshots.pictureBox else screenshots.box
        // Read now, while the results are on screen: they may be closed before the card is made
        val clipboard = if (format.fields.values.any { "{clipboard-text}" in it }) host.clipboardText() else null
        cardWorker.execute {
            var replacing = replace
            var target = overwrite
            var another = false
            val result = runCatching {
                val creator = host.cardCreator(clipboard)
                // Its own duplicates: replaced, overwritten or added to as chosen, else as the format says; prevented, add refuses it
                if (fresh) {
                    val notes = creator.duplicates(listOf(data.term), context.orEmpty()).single()
                    if (notes.isNotEmpty()) when (chosen ?: format.duplicateChoice { creator.studied(notes).isNotEmpty() }) {
                        CardEdits.Duplicate.REPLACE -> { replacing = true; target = notes.first() }
                        CardEdits.Duplicate.OVERWRITE -> target = notes.first()
                        CardEdits.Duplicate.NEW -> another = true
                        null -> {}
                    }
                }
                val overwrite = target
                if (overwrite != null) {
                    creator.overwrite(overwrite, data, screenshots.full, screenshots.region, picture, cancelled::get, replacing)
                } else {
                    creator.add(data, screenshots.full, screenshots.region, picture, cancelled::get, another)
                        .also { history?.cardAdded(data.term.expression, data.term.reading) }
                }
            }
            if (result.exceptionOrNull() is CancellationException) return@execute
            result.exceptionOrNull()?.takeIf { it !is DuplicateNoteException }?.let { host.log("Adding a card failed", it) }
            val word = data.term.expression
            val done = if (replacing) LookupText.ANKI_REPLACED else if (target != null) LookupText.ANKI_OVERWRITTEN else LookupText.ANKI_ADDED
            val noteContext = if (format.context != null) context.orEmpty() else null
            host.onMain({ cardMade(found, index, word, done, result, cancelled, noteContext) }, gone = { tellCard(word, done, result, host::notice) })
        }
    }

    /** Result [index]'s card button: [label], and whether it can be tapped */
    private fun setCard(index: Int, label: LookupText, enabled: Boolean) {
        val found = shown
        val kind = cardKind(found, index, label)
        host.runScript("setCard($index, ${JSONObject.quote(host.text(label))}, $enabled, '$kind')")
        onCard?.invoke(index, host.text(label), enabled, kind, !found?.notes?.get(index).isNullOrEmpty())
    }

    /**
     * How a card button with [label] shows: [CARD_ADD] its icon (＋ and Anki's card), [CARD_IN_ANKI]
     * not at all, the word having notes, whose Open in Anki shows instead (adding it again,
     * replacing or overwriting them is its long press); else [label] itself (adding, added).
     */
    private fun cardKind(found: Lookup.Found?, index: Int, label: LookupText): String = when {
        label == LookupText.ANKI_ADD -> CARD_ADD
        label in setOf(LookupText.ANKI_ADD_AGAIN, LookupText.ANKI_REPLACE, LookupText.ANKI_OVERWRITE, LookupText.ANKI_DUPLICATE) &&
            !found?.notes?.get(index).isNullOrEmpty() -> CARD_IN_ANKI
        else -> CARD_TEXT
    }

    /**
     * Told what a result's card button says, whether it can be tapped, how it shows ([cardKind])
     * and whether the word has notes in Anki (to open), whenever that changes (Anki asked, a card
     * being added, added, a duplicate): for a button of the result's elsewhere ([playAudio],
     * [addCard] and openNote by [handle]), such as the panel's short preview.
     */
    var onCard: ((index: Int, label: String, enabled: Boolean, kind: String, inAnki: Boolean) -> Unit)? = null

    /** [found]'s result [index]'s card button as it was before it was tapped */
    private fun resetCard(found: Lookup.Found, index: Int) {
        val label = cardLabel(found, index)
        setCard(index, label, label != LookupText.ANKI_DUPLICATE)
    }

    /** What [found]'s result [index]'s card button says before it's tapped */
    private fun cardLabel(found: Lookup.Found, index: Int): LookupText {
        val format = anki.cardFormat
        return when {
            found.duplicates[index].isNullOrEmpty() || !format.checkForDuplicates -> LookupText.ANKI_ADD
            replaceable(found, index) -> LookupText.ANKI_REPLACE
            format.overwrites -> LookupText.ANKI_OVERWRITE
            format.duplicateBehavior == "prevent" -> LookupText.ANKI_DUPLICATE
            else -> LookupText.ANKI_ADD_AGAIN
        }
    }

    /** Whether [found]'s result [index]'s card replaces the notes it duplicates, none of them studied yet ([CardFormat.replaceNew]) */
    private fun replaceable(found: Lookup.Found, index: Int): Boolean {
        val notes = found.duplicates[index]
        return anki.cardFormat.replacesNew && !notes.isNullOrEmpty() && found.unstudied.containsAll(notes)
    }

    /**
     * Shows how adding [found]'s result [index]'s card went: on its button and over the results,
     * or, if other results are shown by then, briefly with its [word]. One [cancelled] too late
     * is told of all the same, unless the card is being added again by then.
     */
    private fun cardMade(found: Lookup.Found, index: Int, word: String, done: LookupText, result: Result<CardCreator.Result>, cancelled: AtomicBoolean, context: String? = null) {
        found.adding.remove(index, cancelled)
        result.onSuccess { added ->
            val notes = found.notes.getOrPut(index) { mutableListOf() }
            if (added.noteId !in notes) notes += added.noteId
            if (context != null) found.contexts.getOrPut(index) { mutableMapOf() }[added.noteId] = context
        }
        if (shown !== found) return tellCard(word, done, result, host::toast)
        if (found.adding.containsKey(index)) return
        result.fold(
            { added ->
                // Fields whose templates failed show {marker-render-error}, as in Yomitan; say which.
                if (added.errors.isNotEmpty()) host.message(host.text(LookupText.ANKI_TEMPLATE_ERRORS, added.errors.joinToString("\n")))
                noteTypeNews(added)?.let(host::toast)
                setCard(index, done, false)
                host.runScript("inAnki($index, ${JSONObject.quote(host.text(LookupText.ANKI_IN_DECK))})")
                host.runScript("openNotes($index, ${JSONObject.quote(openLabel(found, index))}, ${found.notes[index].orEmpty().size})")
                showContexts(found, index)
                showOtherForms(found)
            },
            { error ->
                if (error is DuplicateNoteException) {
                    setCard(index, LookupText.ANKI_DUPLICATE, false)
                } else {
                    resetCard(found, index)
                    host.message(host.text(LookupText.ANKI_ADD_FAILED, error.message ?: error.javaClass.simpleName))
                }
            },
        )
    }

    /** How adding [word]'s card went, with [tell] (a toast), as the results it's from aren't shown any more: each with the word, on one line */
    private fun tellCard(word: String, done: LookupText, result: Result<CardCreator.Result>, tell: (String) -> Unit) {
        fun say(text: String) = tell(host.text(LookupText.ANKI_CARD_OF, word, text.replace(Regex("\\s*\n\\s*"), " ")))
        result.fold(
            { added ->
                say(
                    if (added.errors.isNotEmpty()) host.text(LookupText.ANKI_TEMPLATE_ERRORS, added.errors.joinToString("; "))
                    else host.text(done),
                )
                noteTypeNews(added)?.let(::say)
            },
            { error ->
                say(
                    if (error is DuplicateNoteException) host.text(LookupText.ANKI_DUPLICATE)
                    else host.text(LookupText.ANKI_ADD_FAILED, error.message ?: error.javaClass.simpleName),
                )
            },
        )
    }

    /** What [added] did to the stylesheets kept for the note type, if it matters: the note type needs them to show the card as before */
    private fun noteTypeNews(added: CardCreator.Result): String? = when {
        added.noteTypeError != null -> host.text(LookupText.DEDUP_UPDATE_FAILED_TOAST, added.noteTypeError)
        added.noteTypeUpdated -> host.text(LookupText.DEDUP_UPDATED_TOAST, anki.cardFormat.model)
        added.stylesChanged && !anki.updateNoteTypeCss -> host.text(LookupText.DEDUP_CHANGED_TOAST)
        else -> null
    }

    /**
     * Shows result [index]'s notes in Anki's card browser: Anki's own when it's on this device
     * and reached directly or at this device's address ([LookupHost.browseInLocalAnki]),
     * AnkiConnect's guiBrowse otherwise.
     */
    private fun openNote(index: Int) {
        val ids = shown?.notes?.get(index).orEmpty()
        if (ids.isEmpty()) return
        val query = "nid:" + ids.joinToString(",")
        val local = anki.ankiDroid || runCatching { URI(anki.url).host }.getOrNull() in setOf("127.0.0.1", "localhost")
        worker.execute {
            if (local && host.browseInLocalAnki(query, ids.first())) return@execute
            val result = runCatching { anki.client().guiBrowse(query) }
            result.exceptionOrNull()?.let { error ->
                host.onMain { host.toast(host.text(LookupText.ANKI_UNREACHABLE, error.message ?: error.javaClass.simpleName)) }
            }
        }
    }

    // ---- Example sentences -------------------------------------------------------------------

    /** Asks the example sources, which can take a while, without holding up lookups; a few words at once, as several results are on screen */
    private val exampleWorker = Executors.newFixedThreadPool(3)

    /** The recordings of the examples shown, the only ones the page may have played */
    private val exampleAudio: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /** The pictures of the examples shown, the only ones the page may ask for */
    private val exampleImageUrls: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /** The words' examples as the page shows them, by the sources asked and the word, the last few, so a word looked up again isn't asked again */
    private val examplesShown = lru<String>(50)

    /** The words whose examples are being asked for, by the same key */
    private val examplesAsked: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /** The last few pictures as the page shows them (data: URLs), by their address; one that couldn't be had is asked again next time */
    private val exampleImages = lru<String>(20)

    /**
     * Puts [word]'s example sentences (with it, or it as its [reading]) in its results' "Examples" rows, which the page asked for
     * as one was on screen: Immersion Kit's first, and the rest of each example source's, in the
     * order the cards take them, up to [OVERLAY_EXAMPLES] of each, one by one with "More
     * examples"; none if they have none or can't be reached. Tatoeba's, if the phone has its
     * sentences ([ExampleCorpus]), are all of them, in groups by the particle right after the
     * word, or switched, before it.
     */
    private fun showExamples(word: String, reading: String) {
        val corpus = ExampleCorpus.installed?.takeIf { ExampleSentences.TATOEBA in anki.exampleSources }
        val sources = anki.exampleSources
        val key = sources.joinToString(",") + "\n" + word + "\n" + reading + "\n" + (corpus != null)
        fun show(examples: String) = host.onMain { host.runScript("setExamples(${JSONObject.quote(word)}, ${JSONObject.quote(examples)})") }
        synchronized(examplesShown) { examplesShown[key] }?.let { show(it); return }
        if (!examplesAsked.add(key)) return
        exampleWorker.execute {
            try {
                val r = reading.ifEmpty { null }
                val sides = corpus?.let { c ->
                    runCatching {
                        listOf(false, true).map { before ->
                            val groups = c.groups(word, r, before)
                            ResultsHtml.CorpusSide(before, groups, groups.associate { g ->
                                g.particle to c.page(word, r, g.particle, 0, FIRST_IN_GROUP, before).onEach { e -> e.audio?.let(exampleAudio::add) }
                            })
                        }
                    }.onFailure { host.log("Example sentences of $word on the phone failed", it) }.getOrNull()
                }.orEmpty()
                val groups = sides.firstOrNull()?.groups.orEmpty()
                val corpusHtml = if (groups.isEmpty()) "" else html.corpusExamples(sides)
                // Tatoeba's website only for a word the phone has no sentences of
                val results = sources.filter { it != ExampleSentences.TATOEBA || groups.isEmpty() }.map { source ->
                    source to runCatching { exampleSentences.findAll(source, word, OVERLAY_EXAMPLES, reading.ifEmpty { null }).take(OVERLAY_EXAMPLES) }
                        .onFailure { host.log("Example sentences of $word from $source failed", it) }
                }
                results.forEach { (_, result) ->
                    result.getOrNull()?.forEach { example ->
                        example.audio?.let(exampleAudio::add)
                        example.image?.let(exampleImageUrls::add)
                    }
                }
                val examples = html.examples(results, corpusHtml)
                // Not kept if a source couldn't be reached: it may answer next time
                if (results.all { it.second.isSuccess }) synchronized(examplesShown) { examplesShown[key] = examples }
                show(examples)
            } finally {
                examplesAsked.remove(key)
            }
        }
    }

    /**
     * The next [PAGE_IN_GROUP] examples of [word] (read [reading]) on the phone with [particle]
     * right after it (or [before] it; null: none), from the [from]th, into its groups on the page (addExamples).
     */
    private fun showExamplePage(word: String, reading: String, particle: String?, before: Boolean, from: Int) {
        val corpus = ExampleCorpus.installed ?: return
        exampleWorker.execute {
            val r = reading.ifEmpty { null }
            val examples = runCatching { corpus.page(word, r, particle, from, PAGE_IN_GROUP, before) }
                .onFailure { host.log("Example sentences of $word on the phone failed", it) }.getOrDefault(emptyList())
            examples.forEach { e -> e.audio?.let(exampleAudio::add) }
            val left = (corpus.groups(word, r, before).firstOrNull { it.particle == particle }?.count ?: 0) - from - examples.size
            val page = html.examplePage(examples)
            val side = if (before) "before" else "after"
            host.onMain {
                host.runScript(
                    "addExamples(${JSONObject.quote(word)}, ${JSONObject.quote(reading)}, '$side', ${JSONObject.quote(particle.orEmpty())}, $from, " +
                        "${JSONObject.quote(page)}, ${left.coerceAtLeast(0)})",
                )
            }
        }
    }

    /** Puts an example's picture, one of those shown ([exampleImageUrls]), in its thumbnails; removes them if it can't be had */
    private fun showExampleImage(url: String) {
        if (url !in exampleImageUrls) return
        exampleWorker.execute {
            val src = synchronized(exampleImages) { exampleImages[url] } ?: run {
                val type = DictionaryImages.mediaType(runCatching { URI(url).path }.getOrNull().orEmpty())?.takeIf { it != "image/svg+xml" } ?: "image/jpeg"
                val bytes = exampleSentences.download(url)
                (if (bytes == null) "" else "data:$type;base64," + Base64.getEncoder().encodeToString(bytes))
                    .also { if (bytes != null) synchronized(exampleImages) { exampleImages[url] = it } }
            }
            host.onMain { host.runScript("setExampleImage(${JSONObject.quote(url)}, ${if (src.isEmpty()) "null" else JSONObject.quote(src)})") }
        }
    }

    /** Plays an example's recording, one of those shown ([exampleAudio]) */
    private fun playExample(url: String) {
        if (url !in exampleAudio) return
        audioWorker.execute {
            val bytes = synchronized(downloaded) { downloaded[url] } ?: exampleSentences.download(url)?.also { synchronized(downloaded) { downloaded[url] = it } }
            host.onMain {
                val volume = audioSettings.volume
                if (bytes != null) host.play(bytes, volume) else host.playFallback(audioSettings.fallbackSound, volume)
            }
        }
    }

    /**
     * Stops the lookups and audio in progress; cards being added are still added, and told of
     * with [LookupHost.notice]. The session can't be used after.
     */
    fun close() {
        worker.shutdownNow()
        ankiWorker.shutdownNow()
        cardWorker.shutdown()
        audioWorker.shutdownNow()
        exampleWorker.shutdownNow()
        editWorker.shutdownNow()
    }

    private fun now() = System.nanoTime() / 1_000_000

    private companion object {
        /** About how many characters of definitions a results page has at first, about what the panel shows; the rest follow */
        const val FIRST_PART = 10_000

        /** How many examples of each source a result's "Examples" has to show, one by one */
        const val OVERLAY_EXAMPLES = 10

        /** How many of each group of the phone's examples a result shows at first, and adds with each "More" */
        const val FIRST_IN_GROUP = 2
        const val PAGE_IN_GROUP = 10

        /** How many words with a word in them a result's "Words with" shows in each line before "All ›" */
        const val WORDS_WITH = 12

        /** A map that keeps its last [max] entries, the least recently used going first */
        fun <V> lru(max: Int) = object : LinkedHashMap<String, V>(16, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, V>) = size > max
        }
    }
}
