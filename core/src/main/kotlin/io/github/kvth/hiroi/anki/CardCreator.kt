package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.ConjugationTable
import io.github.kvth.hiroi.KanjiCards
import io.github.kvth.hiroi.KanjiDrawings
import io.github.kvth.hiroi.ResultBrief
import io.github.kvth.hiroi.Ruby
import io.github.kvth.hiroi.SentenceParsing
import io.github.kvth.hiroi.audio.AudioInfo
import io.github.kvth.hiroi.audio.AudioSource
import io.github.kvth.hiroi.audio.WordAudio
import io.github.kvth.hiroi.dictionary.DictionaryMedia
import io.github.kvth.hiroi.dictionary.FrequencySort
import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.Yomitan
import io.github.kvth.hiroi.japanese.Deinflector
import io.github.kvth.hiroi.japanese.KanjiParts
import io.github.kvth.hiroi.japanese.KanjiStrokes
import java.net.URLEncoder
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.Locale
import java.util.concurrent.CancellationException
import java.util.concurrent.ExecutionException
import java.util.concurrent.Future
import java.util.concurrent.FutureTask
import kotlin.math.abs
import org.json.JSONArray
import org.json.JSONObject

class DuplicateNoteException : Exception("Already in Anki")

/** How many examples of a source a card asks for beyond those it has, to take the place of those whose files can't be downloaded */
private const val SPARE_EXAMPLES = 3

/**
 * What a card is made from: the looked-up [term] and the [text] it was found in, where
 * [start]..[end] is the matched word. [parse] splits any text (the sentence) into words with
 * readings, for {sentence-furigana}, where [rubies] (the furigana a web page wrote over [text])
 * don't say ([furigana]); [selection] is the text selected in the panel.
 */
class CardData(
    val term: TermGroup,
    val text: String,
    val start: Int,
    val end: Int,
    val documentTitle: String = "",
    /** The address of the page the text is from, for {url}; empty outside a browser */
    val url: String = "",
    /** That address pointing at the section the text is in, for {section-url}: [url] if no heading above it has an id */
    val sectionUrl: String = url,
    /** The address of the web page's link the word is in, for {link-url}; empty if it's in none */
    val linkUrl: String = "",
    val parse: (String) -> List<List<Furigana.Segment>> = { listOf(listOf(Furigana.Segment(it, null))) },
    val rubies: List<Ruby> = emptyList(),
    val selection: String = "",
    /** The result with only the definitions marked in it, and only what's marked of them, for {marked-glossary}; null if none is ([MarkedGlossary]) */
    val marked: TermGroup? = null,
    /** The comment written on the word in the results, for {comment}; empty without one */
    val comment: String = "",
    /** The recording picked in the result's audio menu, for {audio}; else the sources' first */
    val audio: AudioInfo? = null,
    /** Downloads a recording for {audio}: the panel's, which keeps those it played; null for [WordAudio.download] */
    val downloadAudio: ((AudioInfo) -> ByteArray?)? = null,
    /** Translates a text, for {sentence-translation}; throws with the reason when it can't */
    val translate: (String) -> String = { throw IllegalStateException("No translation here") },
    /** The frequency dictionary results are sorted by, for {frequency-sort-rank} */
    val frequencySort: FrequencySort? = null,
    /** What kanji are built from, for {kanji-parts} and {kanji-glossary} */
    val kanjiParts: KanjiParts? = null,
    /** Kanji's strokes and trees of parts, for {kanji-strokes} and {kanji-tree} */
    val kanjiStrokes: KanjiStrokes? = null,
    /** The names dictionaries were given (Rename…) by title, for {kanji-glossary} */
    val aliases: Map<String, String> = emptyMap(),
    /** Where a video was, as its player showed it ("12:34"), for {playback-time}; empty without one */
    val playbackTime: String = "",
    /** The version of Hiroi and the commit it was built from ("1.0.0 (7e3b759)"), for {hiroi-version} */
    val hiroiVersion: String = "",
    /** The time now, for {local-time} */
    private val now: () -> LocalDateTime = LocalDateTime::now,
    /** Finds example sentences, for {tatoeba-sentence}, {immersion-kit-sentence} and {example-sentence} */
    val examples: ExampleSentences = ExampleSentences(),
    /** The sources {example-sentence} takes the first example of, in this order; {example-sentences} theirs, in this order */
    val exampleSources: List<String> = ExampleSentences.SOURCES,
    /** How many examples of each source {tatoeba-sentences}, {immersion-kit-sentences} and {example-sentences} have, at most */
    val examplesPerSource: Int = AnkiSettings.EXAMPLES_PER_SOURCE,
    /** How the sentence is cut out of [text] around the word, for {sentence} and the rest */
    val sentenceParsing: SentenceParsing = SentenceParsing(),
    /** What was chosen by hand for the card (＋ Anki long-pressed): its sentence, translation, hint, tags, fields… */
    val edits: CardEdits = CardEdits(),
    /** The rows {conjugations} has ([ConjugationTable.CARD_ROWS]'s keys) */
    val conjugationRows: Set<String> = ConjugationTable.CARD_DEFAULT,
) {
    /** When the card is made, for {local-time}: once, so both passes have the same */
    val time: LocalDateTime by lazy(now)

    /** The screenshot of the box or region as stored in Anki, for {screenshot-region}; set by [CardCreator] */
    var screenshotRegion: String? = null

    /** The picture the text is on, cut out of the screenshot, as stored in Anki, for {screenshot-picture}; set by [CardCreator] */
    var screenshotPicture: String? = null

    /** Where the box or region is in the whole screenshot, for {screenshot-box}; null without one */
    var screenshotBox: ScreenshotBox? = null

    /** Where the box or region is in the picture the text is on, for {screenshot-picture-box}; null without one */
    var screenshotPictureBox: ScreenshotBox? = null

    /**
     * Whether {kanji-glossary} and {conjugations} are styled inline; false when their styles go
     * into the note type with the dictionaries' ([HiroiStyles]); set by [CardCreator]
     */
    var inlineStyles: Boolean = true

    /**
     * Each source's examples of the word, asked for once for the card (both passes need them):
     * [SPARE_EXAMPLES] more than [examplesPerSource], to take the place of those whose files
     * can't be downloaded
     */
    private val exampleCache = HashMap<String, Result<List<Example>>>()

    /** The examples (their [Example.media]) whose audio or image a field has but couldn't be downloaded; set by [CardCreator] */
    val unusableExamples: MutableSet<String> = java.util.Collections.synchronizedSet(HashSet())

    private fun candidates(source: String): Result<List<Example>> = synchronized(exampleCache) {
        exampleCache.getOrPut(source) {
            runCatching { examples.findAll(source, term.expression, examplesPerSource + SPARE_EXAMPLES, term.reading).take(examplesPerSource + SPARE_EXAMPLES) }
        }
    }

    /**
     * [source]'s examples of the word (its dictionary form), [examplesPerSource] at most, without
     * the [unusableExamples] (the next take their place), unless all are: none if it has none, a
     * failure if it couldn't be asked
     */
    fun examplesOf(source: String): Result<List<Example>> =
        candidates(source).map { all -> all.filter { it.media !in unusableExamples }.ifEmpty { all }.take(examplesPerSource) }

    /** [source]'s example of the word (its dictionary form): null if it has none, a failure if it couldn't be asked */
    fun example(source: String): Result<Example?> = examplesOf(source).map { it.firstOrNull() }

    /**
     * The first example [exampleSources] have, for {example-sentence}, not one of the
     * [unusableExamples] unless all are; a failure if none has one and one couldn't be asked
     */
    fun firstExample(): Result<Example?> {
        var unusable: Example? = null
        var failure: Throwable? = null
        for (source in exampleSources) {
            val all = candidates(source).onFailure { if (failure == null) failure = it }.getOrNull().orEmpty()
            all.firstOrNull { it.media !in unusableExamples }?.let { return Result.success(it) }
            if (unusable == null) unusable = all.firstOrNull()
        }
        return unusable?.let { Result.success(it) } ?: failure?.let { Result.failure(it) } ?: Result.success(null)
    }

    /** The examples' files as stored in Anki, by example and kind ("hiroi_tatoeba_3699447-audio"); set by [CardCreator] */
    val exampleMedia = HashMap<String, String>()

    /** Why an example's file isn't on the card, by example and kind; set by [CardCreator] */
    val exampleMediaErrors = LinkedHashMap<String, String>()

    /** The card's sentence, for {sentence}, {cloze-prefix} and the rest: the one chosen by hand, else the one around the word in [text] */
    val sentence: CardSentence by lazy {
        edits.sentence ?: YomitanNoteData.sentence(text, start, end, sentenceParsing).let { (from, to) -> CardSentence(text.substring(from, to), start - from) }
    }

    /**
     * [part] of the card (its sentence) in words with readings: [parse]'s, with the page's
     * furigana ([rubies]) over it where it's from [text] ([Furigana.withRubies]).
     */
    fun furigana(part: String): List<List<Furigana.Segment>> {
        val words = parse(part)
        val at = place(part) ?: return words
        val over = rubies.filter { it.start >= at && it.end <= at + part.length }.map { it.copy(start = it.start - at, end = it.end - at) }
        return Furigana.withRubies(part, words, over)
    }

    /** Where [part] is in [text]: where the sentence was cut out if it's there, else where it is nearest the word; null if it isn't, or there are no [rubies] */
    private fun place(part: String): Int? {
        if (rubies.isEmpty() || part.isEmpty()) return null
        val sentenceAt = start - sentence.offset
        if (sentenceAt >= 0 && text.startsWith(part, sentenceAt)) return sentenceAt
        return generateSequence(text.indexOf(part)) { text.indexOf(part, it + 1).takeIf { i -> i >= 0 } }
            .takeWhile { it >= 0 }.minByOrNull { abs(it - start) }
    }

    /** The sentence's translation, made once for the card (both passes need it), unless it was written for it; none for a card without a sentence */
    val sentenceTranslation: Result<String> by lazy {
        edits.translation?.let { Result.success(it) }
            ?: if (sentence.text.isBlank()) Result.success("") else runCatching { translate(sentence.text.trim()) }
    }
}

/** A card's sentence: its [text], with the word looked up starting at [offset]; empty for a card without one */
data class CardSentence(val text: String, val offset: Int)

/** A screenshot for a card, which can be stored in any of [AnkiSettings.SCREENSHOT_FORMATS]; [quality] (0–100) is for the lossy ones */
fun interface Screenshot {
    fun encode(format: String, quality: Int): ByteArray
}

/**
 * The screenshots a card can have: the [full] screen, its [region] with the text (the box or
 * region) for {screenshot-region}, and the [picture] the text is on for {screenshot-picture};
 * and where the [box] or region is in the full one, for {screenshot-box}, and in the picture
 * ([pictureBox]), for {screenshot-picture-box}.
 */
class Screenshots(
    val full: Screenshot? = null,
    val region: Screenshot? = null,
    val picture: Screenshot? = null,
    val box: ScreenshotBox? = null,
    val pictureBox: ScreenshotBox? = null,
)

/**
 * Where the box tapped (around the boxes joined to it) is in a screenshot (the whole one, {screenshot},
 * or the picture cut out of it, {screenshot-picture}), in its pixels: from [left], [top] to
 * [right], [bottom] of a screenshot [width] × [height] (the part on it, if it reaches beyond).
 */
data class ScreenshotBox(val left: Int, val top: Int, val right: Int, val bottom: Int, val width: Int, val height: Int) {
    /**
     * As CSS that puts an absolutely positioned element over the screenshot on it, in percent
     * of the screenshot, so whatever size the card shows it at: "left: 4.17%; top: 61.5%;
     * width: 91.67%; height: 6.25%;" (more CSS can follow it)
     */
    fun css(): String {
        fun percent(part: Int, whole: Int) = "%.2f".format(Locale.ROOT, 100.0 * part / whole).trimEnd('0').trimEnd('.') + "%"
        return "left: ${percent(left, width)}; top: ${percent(top, height)}; width: ${percent(right - left, width)}; height: ${percent(bottom - top, height)};"
    }
}

/**
 * A card format's fields filled for a card: [errors] are templates that failed (their field
 * shows {marker-render-error}, as in Yomitan); [requirements] the media the fields need.
 */
class RenderedNote(val fields: Map<String, String>, val errors: List<String>, val requirements: JSONArray)

/**
 * Fills a card format's fields: Yomitan's templates (YomitanRenderer) in the app. Without
 * [media] it's the first pass, which also tells which media are needed; with it, the fields
 * get those media's names.
 */
fun interface NoteRenderer {
    fun render(data: CardData, requirements: JSONArray?, media: JSONObject?): RenderedNote
}

/**
 * Fills Hiroi's own markers ([AnkiMarkers.HIROI_MARKERS]) in [fields] before Yomitan's templates
 * fill theirs, each only if a field has it (the sentence is translated only then). Also says why
 * {sentence-translation} is empty, if it is. [languages]: the dictionaries' languages, for
 * {glossary-summary} ([ResultBrief.languages]).
 */
fun hiroiMarkers(fields: Map<String, String>, data: CardData, languages: Map<String, String> = emptyMap()): Pair<Map<String, String>, String?> {
    val used = AnkiMarkers.HIROI_MARKERS.filter { marker -> fields.values.any { "{$marker}" in it } }
    if (used.isEmpty()) return fields to null
    val errors = LinkedHashSet<String>()
    val values = used.associate { marker ->
        "{$marker}" to when (marker) {
            "sentence-translation" -> {
                val translation = data.sentenceTranslation
                translation.exceptionOrNull()?.let { errors += "sentence-translation: ${it.message ?: it.javaClass.simpleName}" }
                translation.getOrNull()?.let(::markerHtml).orEmpty()
            }
            "kanji-meanings" -> kanjiLines(data.term) { kanji ->
                KanjiCards.info(kanji).meanings.takeIf { it.isNotEmpty() }?.joinToString(", ")
            }
            // On and kun readings, else the readings in words of a dictionary that has only those (JPDB's)
            "kanji-readings" -> kanjiLines(data.term) { kanji -> readingsLine(kanji, usage = false) }
                .ifEmpty { kanjiLines(data.term) { kanji -> readingsLine(kanji, usage = true) } }
            "kanji-parts" -> data.kanjiParts?.let { parts ->
                // Every kanji of the word, whether a kanji dictionary has it or not
                data.term.expression.codePoints().toArray().map { String(Character.toChars(it)) }.distinct()
                    .mapNotNull { kanji -> parts.line(kanji)?.let { markerHtml("$kanji: $it") } }.joinToString("<br>")
            }.orEmpty()
            "kanji-glossary" -> kanjiGlossary(data)
            // Each kanji of the word drawn: its strokes in order, numbered; its tree of parts (none for one without parts)
            "kanji-strokes" -> kanjiDrawings(data) { KanjiDrawings.strokeOrder(it, animated = false) }
            "kanji-tree" -> kanjiDrawings(data) { kanji -> KanjiDrawings.tree(kanji, interactive = false).takeIf { kanji.tree.parts.isNotEmpty() } }
            "conjugation-description" -> data.term.inflections.joinToString("<br>") { name ->
                markerHtml(Deinflector.description(name)?.let { "$name: " + it.replace("\n", " ") } ?: name)
            }
            // The word's conjugation table, the form looked up in bold, and its intransitive or transitive partner; empty for a word that doesn't conjugate
            "conjugations" -> ConjugationTable.of(data.term).let { tables ->
                ConjugationTable.html(
                    tables, listOfNotNull(ConjugationTable.find(tables, data.term)?.text), card = true, pairs = ConjugationTable.pairs(data.term, tables),
                    cardRows = data.conjugationRows, inlineStyles = data.inlineStyles,
                )
            }
            "text-block" -> markerHtml(data.text.trim())
            // The text block around the word ({cloze-body} is the word as it is there), as {cloze-prefix} and {cloze-suffix} are the sentence around it
            "text-block-prefix" -> markerHtml(data.text.substring(0, data.start.coerceIn(0, data.text.length)).trimStart())
            "text-block-suffix" -> markerHtml(data.text.substring(data.end.coerceIn(0, data.text.length)).trimEnd())
            "local-time" -> data.time.format(LOCAL_TIME)
            "frequency-sort-rank" -> frequencySortRank(data)?.toString().orEmpty()
            "screenshot-region" -> data.screenshotRegion?.let { "<img src=\"${Html.escape(it)}\">" }.orEmpty()
            "screenshot-picture" -> data.screenshotPicture?.let { "<img src=\"${Html.escape(it)}\">" }.orEmpty()
            "screenshot-box" -> data.screenshotBox?.css().orEmpty()
            "screenshot-picture-box" -> data.screenshotPictureBox?.css().orEmpty()
            "playback-time" -> markerHtml(data.playbackTime)
            "section-url" -> linkHtml(data.sectionUrl)
            "section-url-plain" -> markerHtml(data.sectionUrl)
            "link-url" -> linkHtml(data.linkUrl)
            "link-url-plain" -> markerHtml(data.linkUrl)
            "hiroi-version" -> markerHtml(data.hiroiVersion)
            "comment" -> markerHtml(data.comment)
            "hint" -> markerHtml(data.edits.hint)
            "word-link" -> Html.escape(wordLink(data.term.expression, data.term.reading))
            "glossary-summary" -> glossarySummary(data, languages, plain = false)
            "glossary-summary-plain" -> glossarySummary(data, languages, plain = true)
            in AnkiMarkers.EXAMPLE_LIST_MARKERS -> exampleList(data, marker.removeSuffix("-sentences"), errors)
            else -> AnkiMarkers.exampleMarker(marker)?.let { (source, part) -> exampleField(data, source, part, errors) }.orEmpty()
        }
    }
    val error = errors.joinToString("\n").takeIf { it.isNotEmpty() }
    return fields.mapValues { (_, value) -> values.entries.fold(value) { v, (marker, html) -> v.replace(marker, html) } } to error
}

/**
 * {glossary-summary}: the word's meanings as the word in short has them ([ResultBrief.meaningsOf]),
 * of the definitions marked if some are: a line for each language, English without a label and
 * others with their code (DE), not a flag, which Windows doesn't draw. In classes a note type's
 * Styling can hide or style: hiroi-summary round it, hiroi-summary-line for each line (with its
 * lang), hiroi-summary-language for the code. [plain]: the lines as text, a <br> between them.
 * Empty without meanings.
 */
private fun glossarySummary(data: CardData, languages: Map<String, String>, plain: Boolean): String {
    val meanings = ResultBrief.meaningsOf(data.marked ?: data.term, languages)
    if (meanings.isEmpty()) return ""
    if (plain) return meanings.joinToString("<br>") { meaning -> markerHtml(listOfNotNull(meaning.label(flag = false), meaning.text).joinToString(" ")) }
    return meanings.joinToString("", "<div class=\"hiroi-summary\">", "</div>") { meaning ->
        val lang = meaning.language?.let { " lang=\"${Html.escape(it)}\"" }.orEmpty()
        val label = meaning.label(flag = false)?.let { "<span class=\"hiroi-summary-language\">${markerHtml(it)}</span> " }.orEmpty()
        "<div class=\"hiroi-summary-line\"$lang>$label${markerHtml(meaning.text)}</div>"
    }
}

/**
 * An example sentence's field ([part]: "sentence", "furigana", "translation", "audio", "image" or
 * "source") from [source]'s example, or for "example" the first one the sources have. A source
 * that failed goes to [errors], once for each source; none found is no error, the field is just empty.
 */
private fun exampleField(data: CardData, source: String, part: String, errors: MutableSet<String>): String {
    val name = "$source-sentence"
    val result = if (source == "example") data.firstExample() else data.example(source)
    val example = result.getOrElse {
        errors += "$name: ${it.message ?: it.javaClass.simpleName}"
        return ""
    } ?: return ""
    val media = { kind: String -> exampleMedia(data, example, kind, "$name-$kind", errors) }
    return when (part) {
        // The word in bold, as {cloze-body} would be
        "sentence" -> boldSentence(example)
        "furigana" -> markerHtml(example.furigana)
        "translation" -> markerHtml(example.translation)
        "audio" -> media("audio")?.let { "[sound:$it]" }.orEmpty()
        "image" -> media("image")?.let { "<img src=\"${Html.escape(it)}\">" }.orEmpty()
        "source" -> example.credit.replace("{", "&#123;")
        else -> ""
    }
}

/**
 * {word-link}: hiroi://word?term=…&reading=…, which opens the search page on just that word
 * (Hiroi's manifest has it), as Akebi's akebi://word links do.
 */
fun wordLink(expression: String, reading: String): String {
    fun encode(text: String) = URLEncoder.encode(text, "UTF-8").replace("+", "%20")
    return "hiroi://word?term=" + encode(expression) + (if (reading.isEmpty() || reading == expression) "" else "&reading=" + encode(reading))
}

/** {local-time}: the date and the time to the minute, as the phone's clock has them */
private val LOCAL_TIME = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm")

/** [text] as HTML, and with no { left that Yomitan would take for a marker */
private fun markerHtml(text: String) = Html.escape(text).replace("\n", "<br>").replace("{", "&#123;")

/** A link to [url] that shows it, as {url} is; empty without one */
private fun linkHtml(url: String) = if (url.isEmpty()) "" else markerHtml(url).let { "<a href=\"$it\">$it</a>" }

/** [example]'s sentence with the word in bold, as {cloze-body} would be */
private fun boldSentence(example: Example): String = example.word?.let { word ->
    markerHtml(example.sentence.substring(0, word.first)) + "<b>" + markerHtml(example.sentence.substring(word)) + "</b>" +
        markerHtml(example.sentence.substring(word.last + 1))
} ?: markerHtml(example.sentence)

/** [example]'s [kind] of file ("audio", "image") as stored in Anki; why it isn't goes to [errors] as [name]'s */
private fun exampleMedia(data: CardData, example: Example, kind: String, name: String, errors: MutableSet<String>): String? {
    data.exampleMediaErrors["${example.media}-$kind"]?.let { errors += "$name: $it" }
    return data.exampleMedia["${example.media}-$kind"]
}

/**
 * The examples of [source] ("tatoeba", "immersion-kit"; "example": each of the sources in their
 * order), [CardData.examplesPerSource] of each at most, as boxes laid out as Hiroi's note types
 * lay out one example: its picture, the sentence (with furigana where there's some, the word in
 * bold in a template for a script to mark it, and its audio), the translation and where it's
 * from. A source that failed goes to [errors]; none found is no error.
 */
private fun exampleList(data: CardData, source: String, errors: MutableSet<String>): String {
    val name = "$source-sentences"
    val sources = if (source == "example") data.exampleSources else listOf(source)
    val examples = sources.flatMap { s ->
        data.examplesOf(s).getOrElse {
            errors += "$name: ${ExampleSentences.label(s)}: ${it.message ?: it.javaClass.simpleName}"
            emptyList()
        }
    }
    if (examples.isEmpty()) return ""
    return examples.joinToString("") { example ->
        buildString {
            append("<div class=\"hiroi-example\" data-source=\"").append(example.source).append("\">")
            exampleMedia(data, example, "image", "$name-image", errors)?.let {
                append("<div class=\"hiroi-example-image image tappable\"><img src=\"").append(Html.escape(it)).append("\"></div>")
            }
            append("<div class=\"hiroi-example-sentence\" lang=\"ja\">")
            append(if (example.furigana.isNotEmpty()) ExampleSentences.rubyHtml(markerHtml(example.furigana)) else boldSentence(example))
            append("<template class=\"hiroi-example-plain\">").append(boldSentence(example)).append("</template>")
            exampleMedia(data, example, "audio", "$name-audio", errors)?.let { append("[sound:").append(it).append("]") }
            append("</div>")
            if (example.translation.isNotEmpty()) append("<div class=\"hiroi-example-translation\">").append(markerHtml(example.translation)).append("</div>")
            append("<div class=\"hiroi-example-source\">").append(example.credit.replace("{", "&#123;")).append("</div></div>")
        }
    }
}

/** [kanji]'s on and kun readings ("On ショク、ジキ · Kun く.う"), or with [usage] its readings in words ("Readings そん(68%)、そこ(29%)") */
private fun readingsLine(kanji: KanjiEntry, usage: Boolean): String? {
    val readings = KanjiCards.info(kanji).readings
    val groups = if (usage) listOf("Readings" to KanjiCards.USAGE) else listOf("On" to KanjiCards.ON, "Kun" to KanjiCards.KUN)
    return groups.mapNotNull { (label, kind) ->
        readings.filter { it.kind == kind }.takeIf { it.isNotEmpty() }
            ?.joinToString("、", "$label ") { reading -> reading.text + (reading.shareText?.let { "($it)" } ?: "") }
    }.takeIf { it.isNotEmpty() }?.joinToString(" · ")
}

/**
 * A line per kanji of [term]'s word ("食: eat, food"), from the first kanji dictionary (in their
 * order) that [line] has something for; kanji none has anything for are left out.
 */
private fun kanjiLines(term: TermGroup, line: (KanjiEntry) -> String?): String =
    term.kanji.groupBy { it.character }.mapNotNull { (character, entries) ->
        entries.firstNotNullOfOrNull(line)?.let { markerHtml("$character: $it") }
    }.joinToString("<br>")

/**
 * {kanji-glossary}: the kanji of the word, a box each: every kanji dictionary's part on its own
 * (its meanings, readings, numbers, the words written with the kanji and its notes), then the
 * frequency dictionaries' ranks, its parts and the kanji built with it. Each item says what it is,
 * so that a note type's script can combine the dictionaries as the results' Kanji ▸ tag does: its
 * class, and a reading its data-kind (on, kun, usage: a reading in words), data-key (the same
 * reading's in any dictionary, [KanjiCards.Reading.key]) and data-share (its share of words in
 * percent), a number its data-stat. Styled inline, so it needs nothing from the note type, unless
 * its styles go there ([CardData.inlineStyles], [HiroiStyles]).
 */
private fun kanjiGlossary(data: CardData): String = KanjiCards.characters(data.term, data.kanjiParts).joinToString("") { character ->
    buildString {
        val inline = data.inlineStyles
        append("<div class=\"kanji-card\" data-character=\"").append(attribute(character)).append('"').append(HiroiStyles.KANJI_CARD.attribute(inline)).append('>')
        append("<div class=\"kanji-character\" lang=\"ja\"").append(HiroiStyles.KANJI_CHARACTER.attribute(inline)).append('>')
        append(markerHtml(character)).append("</div><div class=\"kanji-info\">")
        val entries = data.term.kanji.filter { it.character == character }
        for (kanji in entries) kanjiDictionary(KanjiCards.info(kanji), data.aliases, inline)
        // Each kanji dictionary's entry has the frequency dictionaries' ranks: once
        val ranks = entries.flatMap { it.frequencies }.distinctBy { it.first }
        if (ranks.isNotEmpty()) {
            append("<div class=\"kanji-frequencies\"").append(HiroiStyles.KANJI_FREQUENCIES.attribute(inline)).append('>')
            ranks.joinTo(this, " · ") { (dictionary, f) ->
                "<span class=\"kanji-frequency\" data-dictionary=\"${attribute(dictionary)}\">${markerHtml("${data.aliases[dictionary] ?: dictionary} ${f.display}")}</span>"
            }
            append("</div>")
        }
        data.kanjiParts?.let { kanjiParts(it, character, inline) }
        append("</div></div>")
    }
}

/** What one kanji dictionary ([info]) says of a kanji, in {kanji-glossary}: its name, meanings, readings, numbers, words and notes */
private fun StringBuilder.kanjiDictionary(info: KanjiCards.Info, aliases: Map<String, String>, inline: Boolean) {
    append("<div class=\"kanji-dictionary\" data-dictionary=\"").append(attribute(info.dictionary)).append('"').append(HiroiStyles.KANJI_DICTIONARY.attribute(inline)).append('>')
    append("<div class=\"kanji-meanings\"").append(HiroiStyles.KANJI_MEANINGS.attribute(inline)).append('>')
    append("<span class=\"kanji-source\"").append(HiroiStyles.KANJI_SOURCE.attribute(inline)).append('>')
    append(markerHtml(aliases[info.dictionary] ?: info.dictionary)).append("</span>")
    if (info.meanings.isNotEmpty()) append(" ").append(info.meanings.joinToString(", ") { "<span class=\"kanji-meaning\">${markerHtml(it)}</span>" })
    append("</div>")
    val readings = listOf("On" to KanjiCards.ON, "Kun" to KanjiCards.KUN, "Readings" to KanjiCards.USAGE)
        .map { (label, kind) -> label to info.readings.filter { it.kind == kind } }.filter { it.second.isNotEmpty() }
    if (readings.isNotEmpty()) {
        append("<div class=\"kanji-readings\" lang=\"ja\"").append(HiroiStyles.KANJI_READINGS.attribute(inline)).append('>')
        readings.joinTo(this, " · ") { (label, list) ->
            "<b>$label</b> " + list.joinToString("、") { reading ->
                "<span class=\"kanji-reading\" data-kind=\"${reading.kind}\" data-key=\"${attribute(reading.key)}\"" +
                    (reading.shareText?.let { " data-share=\"${attribute(it.removeSuffix("%"))}\"" } ?: "") + ">${markerHtml(reading.text)}</span>" +
                    (reading.shareText?.let { " <span class=\"kanji-share\">${markerHtml(it)}</span>" } ?: "")
            }
        }
        append("</div>")
    }
    if (info.stats.isNotEmpty()) {
        append("<div class=\"kanji-numbers\"").append(HiroiStyles.KANJI_NUMBERS.attribute(inline)).append('>')
        info.stats.joinTo(this, " · ") { (stat, text) -> "<span class=\"kanji-number\" data-stat=\"${attribute(stat)}\">${markerHtml(text)}</span>" }
        append("</div>")
    }
    if (info.words.isNotEmpty()) {
        append("<div class=\"kanji-words\" lang=\"ja\"").append(HiroiStyles.KANJI_WORDS.attribute(inline)).append("><b>Words</b> ")
        info.words.joinTo(this, "、") { "<span class=\"kanji-word\">${markerHtml(it)}</span>" }
        append("</div>")
    }
    for ((label, text) in info.notes) {
        append("<div class=\"kanji-note\" data-label=\"").append(attribute(label)).append("\" lang=\"ja\"").append(HiroiStyles.KANJI_NOTE.attribute(inline))
        append("><b>").append(markerHtml(label)).append("</b> ")
        append(markerHtml(text)).append("</div>")
    }
    append("</div>")
}

/** [text] in an attribute, with no { left that Yomitan would take for a marker */
private fun attribute(text: String) = Html.escape(text).replace("{", "&#123;")

/**
 * What [draw] makes of each kanji of [data]'s word whose strokes are known, whether a kanji
 * dictionary has it or not, side by side; empty without them.
 */
private fun kanjiDrawings(data: CardData, draw: (KanjiStrokes.Kanji) -> String?): String {
    val strokes = data.kanjiStrokes ?: return ""
    return data.term.expression.codePoints().toArray().map { String(Character.toChars(it)) }.distinct()
        .mapNotNull { strokes.get(it)?.let(draw) }.joinToString(" ")
}

/** What [character] is built from ("Parts 亻(人) + 動") and the kanji built with it ("Used in", the commonest first, the rest folded) */
private fun StringBuilder.kanjiParts(data: KanjiParts, character: String, inline: Boolean) {
    val parts = data.parts(character)
    val usedIn = data.usedIn(character)
    if (parts.isEmpty() && usedIn.isEmpty()) return
    val label = HiroiStyles.KANJI_PARTS_LABEL.attribute(inline)
    append("<div class=\"kanji-parts\" lang=\"ja\"").append(HiroiStyles.KANJI_PARTS.attribute(inline)).append('>')
    if (parts.isNotEmpty()) append("<div><b$label>Parts</b> ").append(markerHtml(parts.joinToString(" + ") { it.label })).append("</div>")
    if (usedIn.isNotEmpty()) {
        append("<div><b$label>Used in</b> ").append(markerHtml(usedIn.take(KanjiCards.USED_IN).joinToString(" ")))
        if (usedIn.size > KanjiCards.USED_IN) {
            append(" <details").append(HiroiStyles.KANJI_PARTS_MORE.attribute(inline)).append("><summary").append(HiroiStyles.KANJI_PARTS_MORE_SUMMARY.attribute(inline)).append(">+")
            append(usedIn.size - KanjiCards.USED_IN)
            append("</summary>").append(markerHtml(usedIn.drop(KanjiCards.USED_IN).joinToString(" "))).append("</details>")
        }
        append("</div>")
    }
    append("</div>")
}

/**
 * The word's number as results are sorted ([FrequencySort.rank]): one dictionary's lowest for ranks, its highest for
 * occurrence counts, or the lists' average rank; by its spelling's only if the text had kanji ([FrequencySort.written])
 */
private fun frequencySortRank(data: CardData): Int? = data.frequencySort?.rank(data.term.meta, data.term.reading, FrequencySort.written(data.term.source))

/**
 * Makes an Anki note from a lookup, with the user's card format, and finds the notes it would
 * duplicate. Fields are filled as Yomitan fills them, in two passes: the first tells which
 * media the fields need (word audio, screenshot, clipboard, sentence furigana, ...), which are
 * stored in Anki before the second. Network and IPC: call off the main thread.
 */
class CardCreator(
    private val format: CardFormat,
    private val anki: AnkiBackend,
    private val renderer: NoteRenderer,
    private val wordAudio: Boolean = true,
    private val clipboard: () -> String? = { null },
    /** A dictionary's image by its path, for glossaries that show one */
    private val dictionaryMedia: (dictionary: String, path: String) -> DictionaryMedia? = { _, _ -> null },
    /** Where {audio} comes from: the audio sources, in their order */
    private val audioSources: List<AudioSource> = listOf(AudioSource("jpod101")),
    private val audio: WordAudio = WordAudio(WordAudio::httpFetch),
    /** How {screenshot} is stored: one of [AnkiSettings.SCREENSHOT_FORMATS], the lossy ones with [screenshotQuality] */
    private val screenshotFormat: String = "webp",
    private val screenshotQuality: Int = 92,
    /** Where the dictionaries' stylesheets go when they're taken out of the cards; null keeps them in ([StyleDedup]) */
    private val styles: NoteTypeStyles? = null,
    /** Also put [styles] into the note type's Styling when it lacks the latest ([NoteTypeStyles.apply]) */
    private val updateNoteType: Boolean = false,
) {
    /**
     * An added or overwritten note, and the templates that failed on it; [stylesChanged]: its
     * dictionary stylesheets went to [NoteTypeStyles] and changed them (the note type needs them).
     * With the note type updated by Hiroi: [noteTypeUpdated] if its Styling changed, or
     * [noteTypeError] if that failed (the note is there all the same).
     */
    class Result(
        val noteId: Long,
        val errors: List<String>,
        val stylesChanged: Boolean = false,
        val noteTypeUpdated: Boolean = false,
        val noteTypeError: String? = null,
    )

    /**
     * Adds the note; throws [DuplicateNoteException] if duplicates are prevented (with a
     * [CardFormat.context], a note with its context is one), unless [allowDuplicate] (another
     * note chosen in the card's dialog). [region] is the
     * screenshot of just the box or region, for {screenshot-region}; [picture] the picture the
     * text is on, for {screenshot-picture}. Throws [CancellationException] if [cancelled] says so
     * before the note goes to Anki (media stored by then stays, unused).
     */
    fun add(
        data: CardData,
        screenshot: Screenshot?,
        region: Screenshot? = null,
        picture: Screenshot? = null,
        cancelled: () -> Boolean = { false },
        allowDuplicate: Boolean = false,
    ): Result {
        if (format.preventDuplicates && !allowDuplicate && isDuplicate(data)) throw DuplicateNoteException()
        val note = render(data, screenshot, region, picture, cancelled)
        val (fields, stylesChanged) = withoutStyles(edited(note.fields, data.edits))
        if (cancelled()) throw CancellationException()
        // Anki only knows the first field: with a context, Hiroi has checked by then
        val newNote = note(format, fields, data.edits).let { if (allowDuplicate || format.context != null) it.copy(allowDuplicate = true) else it }
        return withNoteType(Result(anki.addNote(newNote), note.errors, stylesChanged))
    }

    /**
     * Overwrites note [id] with the note [data] makes, as Yomitan does with duplicates: each field
     * by its overwrite mode (by default only where the existing note's field is empty), fields
     * written by hand too. The note keeps its deck and tags. A sentence left off in the card's
     * dialog is taken off the note too: the fields made only of the sentence get the new value,
     * unless they're skipped. [cancelled] as for [add]. To [replace] it ([CardFormat.replaceNew]),
     * if none of its cards is studied by then, it becomes the note [add] would add: every field
     * the new value, empty ones too, whatever the modes, and the card's tags and deck where Anki
     * can change those (AnkiConnect Android can't). It keeps its id.
     */
    fun overwrite(
        id: Long,
        data: CardData,
        screenshot: Screenshot?,
        region: Screenshot? = null,
        picture: Screenshot? = null,
        cancelled: () -> Boolean = { false },
        replace: Boolean = false,
    ): Result {
        val old = anki.notesInfo(listOf(id)).singleOrNull() ?: throw AnkiException("Note $id is gone")
        val existing = old.fields
        if (replace && studied(listOf(id)).isNotEmpty()) throw AnkiException("Note $id was studied since, so it isn't replaced")
        val note = render(data, screenshot, region, picture, cancelled)
        val (newFields, stylesChanged) = withoutStyles(edited(note.fields, data.edits))
        // Empty, a field would keep the old sentence in every mode but overwrite
        val sentenceOff = data.edits.sentence?.text?.isEmpty() == true
        fun mode(name: String): String {
            val mode = format.overwriteMode(name)
            return if (sentenceOff && mode != "skip" && onlySentence(name, data.edits)) "overwrite" else mode
        }
        // Replaced, those the format leaves out are emptied too, as on a note added
        val fields = (if (replace) existing.mapValues { (name, _) -> newFields[name].orEmpty() }
        else newFields.filterKeys { it in existing }.mapValues { (name, value) -> CardFormat.overwrite(mode(name), existing.getValue(name), value) })
            .filter { (name, value) -> value != existing[name] }
        if (cancelled()) throw CancellationException()
        if (fields.isNotEmpty()) anki.updateNoteFields(id, fields)
        if (replace) {
            val added = note(format, newFields, data.edits)
            if (added.tags.toSet() != old.tags.toSet()) anki.replaceNoteTags(id, added.tags)
            anki.changeDeck(id, added.deck)
        }
        return withNoteType(Result(id, note.errors, stylesChanged))
    }

    /** Whether [data]'s note would duplicate one: by its first field, and with a [CardFormat.context] by its context too */
    private fun isDuplicate(data: CardData): Boolean =
        if (format.context == null) !anki.canAddNote(duplicateCheckNote(data.term))
        else duplicates(listOf(data.term), data.edits.context).single().isNotEmpty()

    /** [result], after putting the stylesheets into the note type if it's on and lacks them. */
    private fun withNoteType(result: Result): Result {
        val styles = styles ?: return result
        if (!updateNoteType || !styles.needsApplying(format.model)) return result
        return try {
            Result(result.noteId, result.errors, result.stylesChanged, noteTypeUpdated = styles.apply(anki, format.model) == true)
        } catch (e: Exception) {
            Result(result.noteId, result.errors, result.stylesChanged, noteTypeError = e.message ?: e.javaClass.simpleName)
        }
    }

    /** Those of notes [ids] with a card that's been studied (isn't new) */
    fun studied(ids: List<Long>): Set<Long> = if (ids.isEmpty()) emptySet() else anki.findNotes("nid:${ids.joinToString(",")} -is:new").toSet()

    /**
     * For each term, the notes a card of it would duplicate (none if duplicates aren't checked),
     * as Yomitan checks them before showing its add buttons: a note with the headword in the first
     * field, canAddNotes for all at once, then a search for each one that can't be added. With a
     * [CardFormat.context], only those of them with [context] too ("" for those without one).
     */
    fun duplicates(terms: List<TermGroup>, context: String = ""): List<List<Long>> {
        val key = if (format.context == null) "" else contextKey(context)
        return notesOf(terms).map { notes -> notes.filterValues { it == key }.keys.toList() }
    }

    /**
     * For each term, the notes with its headword in the first field, as [duplicates] finds them,
     * in their order, each with its context ([CardFormat.context]; "" for none, and for all of
     * them without one): one notesInfo for all of them, with a context field.
     */
    fun notesOf(terms: List<TermGroup>): List<Map<Long, String>> {
        if (!format.complete || !format.checkForDuplicates || terms.isEmpty()) return terms.map { emptyMap() }
        val first = format.fields.keys.first()
        val notes = anki.duplicateNotes(terms.map { duplicateCheckNote(it) }) { duplicateQuery(first, it.fields.getValue(first)) }
        val field = format.context ?: return notes.map { ids -> ids.associateWith { "" } }
        val ids = notes.flatten().distinct()
        if (ids.isEmpty()) return notes.map { emptyMap() }
        val contexts = anki.notesInfo(ids).associate { it.id to contextText(it.fields[field].orEmpty()) }
        return notes.map { ids -> ids.associateWith { contexts[it].orEmpty() } }
    }

    /**
     * [term]'s notes in Anki: those with its headword in the first field, in the duplicate scope,
     * each with its context ([CardFormat.context]) and whether it's studied. What the long-pressed
     * ＋ Anki's dialog shows and chooses from.
     */
    fun wordNotes(term: TermGroup): List<WordNote> {
        if (!format.complete) return emptyList()
        val ids = anki.findNotes(duplicateQuery(format.fields.keys.first(), term.expression))
        if (ids.isEmpty()) return emptyList()
        val field = format.context
        val contexts = if (field == null) emptyMap() else anki.notesInfo(ids).associate { it.id to contextText(it.fields[field].orEmpty()) }
        val studied = studied(ids)
        return ids.map { WordNote(it, contexts[it].orEmpty(), it in studied) }
    }

    /** A context field's text, as it's compared ([contextKey]): without HTML */
    private fun contextText(html: String) = contextKey(Html.text(html))

    /** What the duplicate check compares: the headword in the first field, as Yomitan does. */
    private fun duplicateCheckNote(term: TermGroup) =
        note(format.copy(duplicateBehavior = "prevent"), mapOf(format.fields.keys.first() to term.expression))

    /** Notes whose first field is [value], in the duplicate scope. */
    private fun duplicateQuery(field: String, value: String): String = buildString {
        when (format.duplicateScope) {
            "deck" -> append(AnkiBackend.deckQuery(format.deck)).append(' ')
            "deck-root" -> append(AnkiBackend.deckQuery(rootDeck(format.deck))).append(' ')
        }
        if (!format.checkAllModels) append("\"note:").append(AnkiBackend.escape(format.model)).append("\" ")
        append('"').append(AnkiBackend.escape(field)).append(':').append(AnkiBackend.escape(value)).append('"')
    }

    /**
     * [fields] with the text written by hand for some of them ([CardEdits.fields]) in place of the
     * format's, and the context ([CardEdits.context]) in its field, empty without one, as it's compared.
     */
    private fun edited(fields: Map<String, String>, edits: CardEdits): Map<String, String> =
        fields.mapValues { (name, value) ->
            if (name == format.context) CardEdits.fieldHtml(edits.context.trim())
            else edits.fields[name]?.let(CardEdits::fieldHtml) ?: value
        }

    /** Whether field [name] is made of the card's sentence alone: all its markers are the sentence's ([AnkiMarkers.SENTENCE_MARKERS]), and it wasn't written by hand */
    private fun onlySentence(name: String, edits: CardEdits): Boolean {
        if (name == format.context || name in edits.fields) return false
        val markers = AnkiMarkers.MARKER.findAll(format.fields[name].orEmpty()).map { it.groupValues[1] }.toList()
        return markers.isNotEmpty() && markers.all { it in AnkiMarkers.SENTENCE_MARKERS }
    }

    /**
     * [fields] without the dictionaries' stylesheets, which go to [styles], if that's on, with
     * Hiroi's own ([HiroiStyles]) if the format has a marker they style; and whether they changed it.
     */
    private fun withoutStyles(fields: Map<String, String>): Pair<Map<String, String>, Boolean> {
        val styles = styles ?: return fields to false
        val moved = mutableListOf<String>()
        val out = fields.mapValues { (_, value) -> StyleDedup.field(value).also { moved += it.moved }.text }
        val own = if (HiroiStyles.used(format.fields.values)) mapOf(HiroiStyles.KEY to HiroiStyles.SHEET) else emptyMap()
        return out to styles.add(moved, own)
    }

    /**
     * Both passes: the fields, and, if they need media, the fields again with the media stored.
     * {screenshot-region} and {screenshot-picture}, Hiroi's own, are stored first, if a field has them.
     * The word audio and the screenshot, the slow media, are made meanwhile if a field has their marker.
     * Stops ([CancellationException]) between the steps if [cancelled].
     */
    private fun render(data: CardData, screenshot: Screenshot?, region: Screenshot?, picture: Screenshot?, cancelled: () -> Boolean): RenderedNote {
        val fields = format.fields.values
        // Hiroi's own styles go into the note type with the dictionaries' ([withoutStyles])
        data.inlineStyles = styles == null
        val recording = if (wordAudio && fields.any { "{audio}" in it }) background { recording(data) } else null
        val encoded = if (screenshot != null && fields.any { "{screenshot}" in it }) background { image(screenshot) } else null
        if (data.screenshotRegion == null) data.screenshotRegion = stored(region, AnkiMarkers.SCREENSHOT_REGION, "hiroi_screenshot_region")
        if (data.screenshotPicture == null) data.screenshotPicture = stored(picture, AnkiMarkers.SCREENSHOT_PICTURE, "hiroi_screenshot_picture")
        if (cancelled()) throw CancellationException()
        storeExampleMedia(data, cancelled)
        if (cancelled()) throw CancellationException()
        val first = renderer.render(data, null, null)
        if (first.requirements.length() == 0) return first
        if (cancelled()) throw CancellationException()
        return renderer.render(data, first.requirements, media(first.requirements, data, screenshot, recording, encoded))
    }

    /**
     * The examples' audio and images the fields have, stored in Anki before the fields are filled:
     * a source's own ({tatoeba-sentence-audio}), the first example's ({example-sentence-audio}),
     * and each of the examples a list has ({tatoeba-sentences}, {example-sentences}). Each file
     * is stored once, under the example's name. An example whose file can't be downloaded (even
     * asked again, [ExampleSentences.httpFetch]) is left out ([CardData.unusableExamples]) for the
     * next of its source, or the next source's for {example-sentence}, whose files are then
     * downloaded; if all fail, the card has the first, without the file.
     */
    private fun storeExampleMedia(data: CardData, cancelled: () -> Boolean) {
        val fields = format.fields.values
        fun has(marker: String) = fields.any { "{$marker}" in it }
        do {
            var leftOut = false
            for (kind in listOf("audio", "image")) {
                val needed = LinkedHashMap<String, Example>()
                fun need(example: Example?) { if (example != null) needed[example.media] = example }
                if (has("example-sentence-$kind")) need(data.firstExample().getOrNull())
                for (source in ExampleSentences.SOURCES) {
                    if (has("$source-sentence-$kind")) need(data.example(source).getOrNull())
                    if (has("$source-sentences") || has("example-sentences") && source in data.exampleSources) {
                        data.examplesOf(source).getOrNull()?.forEach(::need)
                    }
                }
                for (example in needed.values) {
                    val key = "${example.media}-$kind"
                    if (key in data.exampleMedia || key in data.exampleMediaErrors) continue
                    val url = (if (kind == "audio") example.audio else example.image) ?: continue
                    if (cancelled()) throw CancellationException()
                    val bytes = data.examples.download(url)
                    if (bytes == null) {
                        data.exampleMediaErrors[key] = "couldn't download $url"
                        if (data.unusableExamples.add(example.media)) leftOut = true
                        continue
                    }
                    val extension = url.substringBefore('?').substringAfterLast('/').substringAfterLast('.', "").lowercase()
                        .takeIf { it.length in 2..4 } ?: if (kind == "audio") "mp3" else "jpg"
                    data.exampleMedia[key] = anki.storeMediaFile("${example.media}.$extension", bytes)
                }
            }
        } while (leftOut)
    }

    /** [screenshot] stored in Anki under a name starting with [name], if a field has [marker]; its file name */
    private fun stored(screenshot: Screenshot?, marker: String, name: String): String? {
        if (screenshot == null || format.fields.values.none { marker in it }) return null
        val (bytes, extension) = image(screenshot)
        return anki.storeMediaFile("${name}_${System.currentTimeMillis()}.$extension", bytes)
    }

    /**
     * What Yomitan's background page would inject for [requirements]: file names of media stored
     * in Anki, texts, and parsed text for sentence furigana. Dictionary images aren't kept by Hiroi.
     */
    private fun media(
        requirements: JSONArray,
        data: CardData,
        screenshot: Screenshot?,
        recording: Future<WordAudio.Found?>?,
        encoded: Future<Pair<ByteArray, String>>?,
    ): JSONObject {
        val media = JSONObject()
        val parsed = JSONObject()
        val images = JSONArray()
        for (i in 0 until requirements.length()) {
            val requirement = requirements.getJSONObject(i)
            when (requirement.optString("type")) {
                "audio" -> if (wordAudio) {
                    val found = recording?.let(::result) ?: recording(data)
                    found?.bytes?.let { bytes ->
                        val extension = found.info.url?.substringBefore('?')?.substringAfterLast('.', "")?.lowercase()?.takeIf { it in AUDIO_EXTENSIONS } ?: "mp3"
                        media.put("audio", anki.storeMediaFile("hiroi_audio_${data.term.expression}_${data.term.reading}.$extension", bytes))
                    }
                }
                "screenshot" -> if (screenshot != null) {
                    val (bytes, extension) = encoded?.let(::result) ?: image(screenshot)
                    media.put("screenshot", anki.storeMediaFile("hiroi_screenshot_${System.currentTimeMillis()}.$extension", bytes))
                }
                "clipboardText" -> clipboard()?.let { media.put("clipboardText", it) }
                "popupSelectionText" -> media.put("selectionText", data.selection)
                "textFurigana" -> requirement.optString("text").let { text -> parsed.put(text, YomitanNoteData.parsedText(data.furigana(text))) }
                // An image in a glossary: stored in Anki under a name of its own, as Yomitan does
                "dictionaryMedia" -> {
                    val dictionary = requirement.optString("dictionary")
                    val path = requirement.optString("path")
                    val image = dictionaryMedia(dictionary, path) ?: continue
                    val extension = path.substringAfterLast('.', "").let { if (it.isEmpty()) "" else ".$it" }
                    val name = anki.storeMediaFile("hiroi_dictionary_media_${images.length() + 1}_${System.currentTimeMillis()}$extension", image.read())
                    images.put(JSONObject().put("dictionary", dictionary).put("path", path).put("fileName", name))
                }
            }
        }
        return media.put("parsedText", parsed).put("dictionaryMedia", images)
    }

    /**
     * {audio}: the recording picked in the audio menu, else the first the sources have, as
     * Yomitan's {audio} does; text-to-speech can't go on a card.
     */
    private fun recording(data: CardData): WordAudio.Found? {
        val download = data.downloadAudio ?: audio::download
        val picked = data.audio?.takeIf { it.speak == null }?.let { info -> download(info)?.let { WordAudio.Found(info, it) } }
        return picked ?: audio.first(audioSources, data.term.expression, data.term.reading, speech = false, download = download)
    }

    /** [block], run on a thread of its own */
    private fun <T> background(block: () -> T): Future<T> = FutureTask(block).also { Thread(it, "hiroi-card-media").start() }

    /** What [future] made, or what it threw */
    private fun <T> result(future: Future<T>): T = try {
        future.get()
    } catch (e: ExecutionException) {
        throw e.cause ?: e
    }

    /**
     * The note to add, in the deck and with the tags [edits] add; its options give the duplicate
     * scope as Yomitan does (deck-root: the top deck with its subdecks).
     */
    private fun note(format: CardFormat, fields: Map<String, String>, edits: CardEdits = CardEdits()) = AnkiBackend.NewNote(
        deck = edits.deck ?: format.deck,
        model = format.model,
        fields = fields,
        tags = (format.tags + edits.tags).distinct(),
        allowDuplicate = !format.preventDuplicates,
        duplicateScope = if (format.duplicateScope == "collection") "collection" else "deck",
        scopeDeck = if (format.duplicateScope == "deck-root") rootDeck(format.deck) else format.deck,
        checkChildren = format.duplicateScope == "deck-root",
        checkAllModels = format.checkAllModels,
    )

    private fun rootDeck(deck: String) = deck.substringBefore("::")

    /** A screenshot as the settings say to store it (lossy ones of their quality), and its file extension */
    private fun image(screenshot: Screenshot): Pair<ByteArray, String> {
        val lossy = screenshotFormat in AnkiSettings.LOSSY_SCREENSHOT_FORMATS
        val extension = when (screenshotFormat) {
            "jpeg" -> "jpg"
            "webp", "webp-lossless" -> "webp"
            else -> "png"
        }
        return screenshot.encode(screenshotFormat, if (lossy) screenshotQuality else 100) to extension
    }

    private companion object {
        val AUDIO_EXTENSIONS = setOf("mp3", "ogg", "opus", "m4a", "aac", "wav", "flac", "webm")
    }
}
