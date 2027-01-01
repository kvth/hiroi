package io.github.kvth.hiroi

import android.content.Context
import io.github.kvth.hiroi.anki.AnkiBridge
import io.github.kvth.hiroi.anki.AnkiBackend
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/**
 * What the app's pages and settings ask of the Rust core besides lookups
 * (rust/crates/hiroi-android/src/setup.rs): the Anki page's markers and their catalog, conjugation
 * rows, example sources, a Yomitan export's card formats, the note type's stylesheets and the
 * deck's duplicates, What's new, the search page's plan, result tabs' flags, handwriting's kanji,
 * dictionary updates, collections and Tatoeba's sentences made into the phone's file.
 */
object RustSetup {
    private fun run(kind: String, args: JSONObject = JSONObject()): String = HiroiNative.setupRun(kind, args.toString())

    private fun strings(a: JSONArray) = List(a.length()) { a.getString(it) }

    /** A JSON value of one string */
    private fun string(json: String) = JSONArray("[$json]").getString(0)

    /** What [kind] asks of Anki ([anki], when it does) or the network, [onProgress] told how far it is; its JSON. Blocks. */
    private fun ask(context: Context, kind: String, args: JSONObject, anki: (() -> AnkiBackend)? = null, onProgress: (Float) -> Unit = {}): String {
        RustCore.start(context)
        val client = anki?.let { AnkiBridge(it) }
        return HiroiNative.setupAsk(kind, args.toString()) { method, a ->
            when {
                method == "progress" -> null.also { onProgress(JSONArray(a).getDouble(0).toFloat()) }
                method.startsWith("anki.") && client != null -> client.call(method.removePrefix("anki."), a)
                else -> throw IllegalArgumentException("no such method: $method")
            }
        }
    }

    /** The markers a field can use, in the order of Yomitan's field menu: [standard], Hiroi's, one per dictionary turned on, the user's own in [templates] */
    fun markers(context: Context, standard: List<String>, templates: String?, defaultTemplates: String): List<String> {
        RustCore.start(context)
        return strings(JSONArray(run("markers", JSONObject().put("standard", JSONArray(standard)).put("templates", templates ?: JSONObject.NULL).put("defaultTemplates", defaultTemplates))))
    }

    /** The markers [formatJson] (a card format's JSON) uses that neither [templates] nor the dictionaries have */
    fun unknownMarkers(context: Context, formatJson: String, templates: String): List<String> {
        RustCore.start(context)
        return strings(JSONArray(run("unknownMarkers", JSONObject().put("format", formatJson).put("templates", templates))))
    }

    /** Whether [value] is one marker and nothing else */
    fun isMarker(value: String): Boolean = run("isMarker", JSONObject().put("value", value)).toBoolean()

    /** A dictionary's name as its markers have it (single-glossary-…) */
    fun kebabCase(name: String): String = string(run("kebab", JSONObject().put("name", name)))

    /**
     * [markers] in the field menu's groups ([groups]: the index of each one's, as the menu lists
     * them: word, meaning, kanji, pronunciation, frequency, sentence, pictures, examples, other,
     * own), what each is ([descriptions]), and the markers each of [fields]' names suggests
     */
    class Catalog(val groups: Map<String, Int>, val descriptions: Map<String, String>, val suggestions: Map<String, List<String>>) {
        fun group(marker: String) = groups[marker] ?: OWN

        companion object {
            const val PICTURES = 6
            const val EXAMPLES = 7
            const val OWN = 9
            const val GROUPS = 10
        }
    }

    fun catalog(markers: List<String>, fields: List<String>): Catalog {
        val o = JSONObject(run("catalog", JSONObject().put("markers", JSONArray(markers)).put("fields", JSONArray(fields))))
        val groups = o.getJSONObject("groups").let { g -> g.keys().asSequence().associateWith { g.getInt(it) } }
        val descriptions = o.getJSONObject("descriptions").let { d -> d.keys().asSequence().associateWith { d.getString(it) } }
        val suggestions = o.getJSONObject("suggestions").let { s -> s.keys().asSequence().associateWith { strings(s.getJSONArray(it)) } }
        return Catalog(groups, descriptions, suggestions)
    }

    /** The rows {conjugations} can put on cards (key and label), and those it puts by default */
    fun conjugationRows(): Pair<List<Pair<String, String>>, Set<String>> {
        val o = JSONObject(run("conjugationRows"))
        val rows = o.getJSONArray("rows").let { a -> List(a.length()) { a.getJSONArray(it).let { r -> r.getString(0) to r.getString(1) } } }
        return rows to strings(o.getJSONArray("default")).toSet()
    }

    /** The example sentences' sources, in their order, with their names */
    fun exampleSources(): Pair<List<String>, Map<String, String>> {
        val o = JSONObject(run("exampleSources"))
        return strings(o.getJSONArray("sources")) to o.getJSONObject("labels").let { l -> l.keys().asSequence().associateWith { l.getString(it) } }
    }

    /** A card format from a Yomitan settings export, with its profile's templates and layout */
    class YomitanFormat(
        val name: String, val formatJson: String, val templates: String?, val compactGlossaries: Boolean, val compactTags: Boolean,
        val screenshotFormat: String, val screenshotQuality: Int,
    )

    /** The card formats in a Yomitan settings export's [json]; throws if it isn't one */
    fun yomitanFormats(json: String): List<YomitanFormat> {
        val a = JSONArray(run("yomitanFormats", JSONObject().put("json", json)))
        return List(a.length()) { i ->
            a.getJSONObject(i).let { o ->
                YomitanFormat(
                    o.getString("name"), o.getString("format"), if (o.isNull("templates")) null else o.getString("templates"),
                    o.getBoolean("compactGlossaries"), o.getBoolean("compactTags"), o.getString("screenshotFormat"), o.getInt("screenshotQuality"),
                )
            }
        }
    }

    /** What's new: every version's changes up to [current] as HTML, whether [seen] is older, and the version seen as it's to be kept */
    class News(val html: String, val updated: Boolean, val seen: String)

    fun changelog(markdown: String, current: String, seen: String?): News {
        val o = JSONObject(run("changelog", JSONObject().put("markdown", markdown).put("current", current).put("seen", seen ?: "")))
        return News(o.getString("html"), o.getBoolean("updated"), o.getString("seen"))
    }

    /**
     * The search page's plan for what was [typed] (as kana with [romaji], [handed] text's question
     * marks no wildcards): the text searched, its wildcard search if it is one, whether it's words
     * to search by meaning, and where a lookup starts (null: no Japanese in it)
     */
    class Search(val text: String, val wildcard: Wildcard?, val meaning: Boolean, val start: Int?)

    /** A wildcard search: [query], [literal] (its longest text without wildcards) at [start] */
    class Wildcard(val query: String, val literal: String, val start: Int, val questionMarks: Boolean)

    fun search(typed: String, romaji: Boolean, handed: Boolean): Search {
        val o = JSONObject(run("search", JSONObject().put("typed", typed).put("romaji", romaji).put("handed", handed)))
        val w = o.optJSONObject("wildcard")?.let { Wildcard(it.getString("query"), it.getString("literal"), it.getInt("start"), it.getBoolean("questionMarks")) }
        return Search(o.getString("text"), w, o.getBoolean("meaning"), if (o.isNull("start")) null else o.getInt("start"))
    }

    /** The flags of the result tabs [tabs] that are languages', by tab */
    fun tabFlags(tabs: Collection<String>): Map<String, String> {
        val flags = JSONObject(run("tabFlags", JSONObject().put("tabs", JSONArray(tabs)))).getJSONObject("flags")
        return flags.keys().asSequence().associateWith { flags.getString(it) }
    }

    /** The tab of Japanese definitions (国語) */
    val japaneseTab: String by lazy { JSONObject(run("tabFlags", JSONObject().put("tabs", JSONArray()))).getString("japanese") }

    /** The kanji handwriting's [candidates] are, in their order */
    fun writtenKanji(candidates: List<String>): List<String> = strings(JSONArray(run("writtenKanji", JSONObject().put("candidates", JSONArray(candidates)))))

    /** Gets the kanji handwriting by strokes ready (KanjiVG's strokes read once); blocks for a moment the first time */
    fun handwritingPrepare() {
        run("handwritingPrepare")
    }

    /** The [kanji] found for strokes written by hand, and those of them they were [wrong] for: written out of order or a stroke the other way round */
    class HandwritingKanji(val kanji: List<String>, val wrong: Set<String>)

    /**
     * The [count] kanji [strokes] (each one's x, y, x, y…) written in a box [width] × [height] are
     * likeliest to be, by their strokes (the core's handwriting.rs), the likeliest first; if [strict],
     * those written in their stroke order, each stroke the right way round, first, but the one they
     * look most like second at the latest
     */
    fun handwritingKanji(strokes: List<FloatArray>, width: Float, height: Float, strict: Boolean, count: Int): HandwritingKanji {
        val o = JSONObject(run("handwritingKanji", handwritingArgs(strokes, width, height).put("strict", strict).put("count", count)))
        return HandwritingKanji(strings(o.getJSONArray("kanji")), strings(o.getJSONArray("wrong")).toSet())
    }

    /** A stroke written wrongly ([kind]: "order", "direction", "extra", "missing" or "shape"): the [written]th stroke and the kanji's [stroke]th, from 0, -1 where there's none */
    class StrokeMistake(val kind: String, val written: Int, val stroke: Int)

    /** How strokes written differ from a kanji's: the [mistakes], the kanji's [strokes] (x, y, x, y…) in order where they'd be written, and the [form] they were compared with ("" for its main one) */
    class StrokeCheck(val mistakes: List<StrokeMistake>, val strokes: List<FloatArray>, val form: String = "")

    /** How [strokes] written in a box [width] × [height] differ from [kanji] written as it's meant to be, in the form they're nearest to; null if its strokes aren't known */
    fun handwritingCheck(strokes: List<FloatArray>, width: Float, height: Float, kanji: String): StrokeCheck? =
        strokeCheck(run("handwritingCheck", handwritingArgs(strokes, width, height).put("kanji", kanji)))

    /** As [handwritingCheck], for writing practice: any character, kana too, quickly the first time */
    fun practiceCheck(strokes: List<FloatArray>, width: Float, height: Float, character: String): StrokeCheck? =
        strokeCheck(run("practiceCheck", handwritingArgs(strokes, width, height).put("character", character)))

    private fun strokeCheck(json: String): StrokeCheck? {
        val o = JSONArray("[$json]").optJSONObject(0) ?: return null
        val mistakes = o.getJSONArray("mistakes").let { a ->
            List(a.length()) { a.getJSONObject(it) }.map { StrokeMistake(it.getString("kind"), it.optInt("written", -1), it.optInt("stroke", -1)) }
        }
        return StrokeCheck(mistakes, lines(o.getJSONArray("strokes")), o.optString("form"))
    }

    /**
     * What the last of [strokes] written for [character] is, the ones before it right
     * ([verdict]: "right", "room" (right, but those after it don't fit in the box, at its [side]:
     * "left", "top", "right" or "bottom"), "direction", "order" (it's its stroke [asStroke]),
     * "shape" or "extra"): the stroke it was meant to be ([stroke], from 0; for "room" the one to go
     * on from, 0 to start the character again) and where that one goes ([meant], x, y…), how
     * many strokes the [form] it was checked in has ([total]), and whether the character is [done]
     */
    class PracticeStroke(
        val verdict: String, val stroke: Int, val asStroke: Int, val side: String?,
        val meant: FloatArray, val form: String, val total: Int, val done: Boolean,
    )

    /** The last of [strokes] (each one's x, y…) written in a box [width] × [height] for [character], checked as writing practice does (handwriting_practice.rs); null if its strokes aren't known */
    fun practiceStroke(strokes: List<FloatArray>, width: Float, height: Float, character: String): PracticeStroke? {
        val o = JSONArray("[" + run("practiceStroke", handwritingArgs(strokes, width, height).put("character", character)) + "]").optJSONObject(0) ?: return null
        val meant = o.getJSONArray("meant")
        return PracticeStroke(
            o.getString("verdict"), o.getInt("stroke"), if (o.isNull("as")) -1 else o.getInt("as"), if (o.isNull("side")) null else o.getString("side"),
            FloatArray(meant.length()) { meant.getDouble(it).toFloat() }, o.optString("form"), o.getInt("total"), o.getBoolean("done"),
        )
    }

    /** [character]'s [strokes] (x, y…) where they'd be written after those written so far, in the [form] they fit */
    class PracticeGuide(val form: String, val strokes: List<FloatArray>)

    /** [character]'s strokes placed for [strokes] written so far in a box [width] × [height] (none: in its square); null if they aren't known */
    fun practiceGuide(strokes: List<FloatArray>, width: Float, height: Float, character: String): PracticeGuide? {
        val o = JSONArray("[" + run("practiceGuide", handwritingArgs(strokes, width, height).put("character", character)) + "]").optJSONObject(0) ?: return null
        return PracticeGuide(o.optString("form"), lines(o.getJSONArray("strokes")))
    }

    /** Those of [characters] whose strokes are known, in order, each once */
    fun practiceHas(characters: List<String>): List<String> = strings(JSONArray(run("practiceHas", JSONObject().put("characters", JSONArray(characters)))))

    /** A row of the kana table ([group]: "plain", "voiced", "small" or "alike"), its kana in each script */
    class KanaRow(val id: String, val group: String, val hiragana: List<String>, val katakana: List<String>)

    /** The kana table for writing practice: its [rows], each kana's [romaji] and its [other] script's */
    class KanaTable(val rows: List<KanaRow>, val romaji: Map<String, String>, val other: Map<String, String>)

    fun practiceKana(): KanaTable {
        val o = JSONObject(run("practiceKana"))
        val rows = o.getJSONArray("rows").let { a ->
            List(a.length()) { a.getJSONObject(it) }.map { KanaRow(it.getString("id"), it.getString("group"), strings(it.getJSONArray("hiragana")), strings(it.getJSONArray("katakana"))) }
        }
        fun map(m: JSONObject) = m.keys().asSequence().associateWith { m.getString(it) }
        return KanaTable(rows, map(o.getJSONObject("romaji")), map(o.getJSONObject("other")))
    }

    private fun lines(a: JSONArray): List<FloatArray> =
        List(a.length()) { a.getJSONArray(it) }.map { line -> FloatArray(line.length()) { line.getDouble(it).toFloat() } }

    private fun handwritingArgs(strokes: List<FloatArray>, width: Float, height: Float) = JSONObject()
        .put("strokes", JSONArray(strokes.map { stroke -> JSONArray().apply { stroke.forEach { put(it.toDouble()) } } }))
        .put("width", width.toDouble())
        .put("height", height.toDouble())

    /** Where a dictionary's updates come from, by its stored index.json ([summary]): its index's address; null if it has none */
    fun updateIndexUrl(summary: String?): String? =
        JSONArray("[" + run("updateSource", JSONObject().put("summary", summary ?: JSONObject.NULL)) + "]").optJSONObject(0)?.getString("indexUrl")

    /** What an update check found: dictionaries ([sources]' ids) with a newer revision (revision and download), up to date, failed (why), and how many could be checked */
    class Checked(val found: Map<Long, Pair<String, String>>, val current: List<Long>, val failed: Map<Long, String>, val updatable: Int)

    /** Checks each of [sources] (dictionary ids and their stored index.json) for a newer revision. Blocks. */
    fun checkUpdates(context: Context, sources: List<Pair<Long, String?>>): Checked {
        val args = JSONObject().put("sources", JSONArray(sources.map { (id, summary) -> JSONArray().put(id).put(summary ?: JSONObject.NULL) }))
        val o = JSONObject(ask(context, "updateCheck", args))
        val found = o.getJSONArray("found").let { a -> List(a.length()) { a.getJSONArray(it) }.associate { it.getLong(0) to (it.getString(1) to it.getString(2)) } }
        val current = o.getJSONArray("current").let { a -> List(a.length()) { a.getLong(it) } }
        val failed = o.getJSONArray("failed").let { a -> List(a.length()) { a.getJSONArray(it) }.associate { it.getLong(0) to it.getString(1) } }
        return Checked(found, current, failed, o.getInt("updatable"))
    }

    /** Whether a file starting with [head] (its first bytes) is a collection of dictionaries */
    fun isCollection(head: ByteArray): Boolean = run("isCollection", JSONObject().put("head", JSONArray(head.map { it.toInt() and 0xff }))).toBoolean()

    /** How many sentences the phone's file of Tatoeba's has; null if it can't be opened */
    fun examplesCount(file: File): Int? = run("examplesCount", JSONObject().put("file", file.path)).toIntOrNull()

    /** Tatoeba's downloads ([examples], [furigana], [audio]) made into the phone's file [out]; how many sentences. Blocks. */
    fun buildExamples(context: Context, examples: File, furigana: File, audio: File, out: File, onProgress: (Float) -> Unit): Int {
        val args = JSONObject().put("examples", examples.path).put("furigana", furigana.path).put("audio", audio.path).put("out", out.path)
        return ask(context, "examplesBuild", args, onProgress = onProgress).toInt()
    }

    /** Where Tatoeba's sentences the phone's file is made of are downloaded: the examples, their furigana, the recordings */
    fun exampleDownloads(): Triple<String, String, String> =
        strings(JSONObject(run("exampleSources")).getJSONArray("downloads")).let { Triple(it[0], it[1], it[2]) }

    /** The deck's words with more than one note (the card format's deck and note type): their word, context and notes. Blocks. */
    class Duplicate(val word: String, val context: String, val ids: List<Long>)

    fun duplicates(context: Context, anki: AnkiBackend, formatJson: String): List<Duplicate> {
        val a = JSONArray(ask(context, "duplicates", JSONObject().put("format", formatJson), { anki }))
        return List(a.length()) { i ->
            a.getJSONObject(i).let { o -> Duplicate(o.getString("word"), o.getString("context"), o.getJSONArray("ids").let { ids -> List(ids.length()) { ids.getLong(it) } }) }
        }
    }

    /** The dictionaries' stylesheets kept for the note type: how many, whether [model] still needs them, whether they changed since copied, and the section to copy */
    class Styles(val sheets: Int, val needsApplying: Boolean, val changedSinceCopied: Boolean, val section: String?)

    fun styles(context: Context, model: String): Styles {
        RustCore.start(context)
        val o = JSONObject(run("styles", JSONObject().put("model", model)))
        return Styles(o.getInt("sheets"), o.getBoolean("needsApplying"), o.getBoolean("changedSinceCopied"), if (o.isNull("section")) null else o.getString("section"))
    }

    /** The section was copied (or shared) to be added to the note type */
    fun stylesCopied(context: Context) {
        RustCore.start(context)
        run("stylesCopied")
    }

    /** The stylesheets put into note type [model] through [anki]: whether that changed it, or null if there was nothing to put. Blocks. */
    fun applyStyles(context: Context, anki: AnkiBackend, model: String): Boolean? =
        JSONArray("[" + ask(context, "stylesApply", JSONObject().put("model", model), { anki }) + "]").let { if (it.isNull(0)) null else it.getBoolean(0) }
}
