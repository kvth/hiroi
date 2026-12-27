package io.github.kvth.hiroi

import android.graphics.Rect
import android.graphics.RectF
import io.github.kvth.hiroi.anki.Furigana
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.InputStream

/**
 * The screen's text as the Rust core reads it (rust/crates/hiroi-android/src/screen.rs, HiroiNative's
 * screen*): the accessibility tree read into boxes, OCR's lines checked against the app's and put
 * together, saved screens compared with now, reading order, words, text edited by hand, pictures'
 * colours and inpainting, and saved screens' files. Boxes cross as [BlockJson] has them.
 */
object RustScreen {
    private fun run(kind: String, args: Any): String = HiroiNative.screenRun(kind, args.toString())

    /** What the views of a tree.json ([tree]) say: their boxes (not yet [boxes]), where the text is from, and the areas OCR leaves out */
    class Read(val blocks: List<TextBlock>, val source: ScreenSource, val ignored: List<Rect>)

    fun read(tree: String): Read {
        val o = JSONObject(HiroiNative.screenRun("read", tree))
        val (source, ignored) = BlockJson.source(o.getJSONObject("source"))
        return Read(BlockJson.blocks(o.getJSONArray("blocks")), source, ignored)
    }

    /** The boxes the overlay shows of [raw]: trimmed, only those with Japanese, one per text and place, a box per paragraph */
    fun boxes(raw: List<TextBlock>): List<TextBlock> = if (raw.isEmpty()) raw else BlockJson.blocks(JSONArray(run("boxes", BlockJson.blocks(raw))))

    /** For each view's character positions (null: none), whether they're Chrome's before it has them: all in the same place */
    fun placeholders(characters: List<List<RectF?>?>): List<Boolean> {
        if (characters.isEmpty()) return emptyList()
        val answer = JSONArray(run("placeholders", JSONArray(characters.map { c -> c?.let(BlockJson::characters) ?: JSONObject.NULL })))
        return List(answer.length()) { answer.getBoolean(it) }
    }

    /** Where the text is from, as the assistant's views ([roots], nested in "children") show it */
    fun assistSource(roots: JSONArray, windowTitle: String?): ScreenSource =
        BlockJson.source(JSONObject(run("assistSource", JSONObject().put("roots", roots).put("windowTitle", windowTitle ?: JSONObject.NULL)))).first

    /**
     * The app's boxes once OCR checked them (with [check]) and the boxes OCR's [lines] add
     * (ScreenOcr.scan). A box kept as it is is the same TextBlock, so what holds it (the box shown
     * in the sheet, the one selected) still finds it among them.
     */
    fun scan(app: List<TextBlock>, lines: List<TextBlock>, ignored: List<Rect>, check: Boolean): Pair<List<TextBlock>, List<TextBlock>> {
        val args = JSONObject().put("app", BlockJson.blocks(app)).put("lines", BlockJson.blocks(lines))
            .put("ignored", JSONArray(ignored.map(BlockJson::box))).put("check", check)
        val o = JSONObject(run("scan", args))
        val fates = o.getJSONArray("app")
        val kept = app.indices.flatMap { i ->
            when (val fate = fates.opt(i)) {
                true -> listOf(app[i])
                is JSONArray -> BlockJson.blocks(fate)
                else -> emptyList()
            }
        }
        return kept to BlockJson.blocks(o.getJSONArray("added"))
    }

    /** OCR's [lines] put together into the blocks they're lines of */
    fun group(lines: List<TextBlock>): List<TextBlock> = if (lines.isEmpty()) lines else BlockJson.blocks(JSONArray(run("group", BlockJson.blocks(lines))))

    /**
     * How the screen's boxes [now] differ from those [saved] with it, box by box: the same text in
     * the same place, changed text in the same place (saved to now), boxes gone since or added.
     * The app's and OCR's are only matched with their own kind.
     */
    class Comparison(val same: List<TextBlock>, val changed: List<Pair<TextBlock, TextBlock>>, val gone: List<TextBlock>, val added: List<TextBlock>)

    fun compare(saved: List<TextBlock>, now: List<TextBlock>): Comparison {
        val o = JSONObject(run("compare", JSONObject().put("saved", BlockJson.blocks(saved)).put("now", BlockJson.blocks(now))))
        fun ints(key: String) = o.getJSONArray(key).let { a -> List(a.length()) { a.getInt(it) } }
        val changed = o.getJSONArray("changed").let { a -> List(a.length()) { a.getJSONArray(it).let { p -> saved[p.getInt(0)] to now[p.getInt(1)] } } }
        return Comparison(ints("same").map(now::get), changed, ints("gone").map(saved::get), ints("added").map(now::get))
    }

    /** The index of the box after [from] (or before it) in reading order among [boxes] (and whether each is vertical); null at either end */
    fun order(boxes: List<Pair<Rect, Boolean>>, from: Int, next: Boolean): Int? {
        val items = JSONArray(boxes.map { (r, vertical) -> JSONArray().put(r.left).put(r.top).put(r.right).put(r.bottom).put(vertical) })
        val answer = run("order", JSONObject().put("items", items).put("from", from).put("next", next))
        return answer.toIntOrNull()
    }

    /**
     * A text in words ([segments], as the dictionaries split it): the readings over each word's
     * kanji ([Words.rubies]), none for a word in [known] nor over text the page reads already
     * ([given]), and where each word is ([Words.words])
     */
    class Words(val rubies: List<Ruby>, val words: List<IntRange>)

    fun words(segments: List<List<Furigana.Segment>>, known: List<IntRange> = emptyList(), given: List<Ruby> = emptyList()): Words {
        val o = JSONObject(run("words", wordsArgs(segments, known, given)))
        val rubies = o.getJSONArray("rubies").let { a -> List(a.length()) { a.getJSONArray(it).let { r -> Ruby(r.getInt(0), r.getInt(1), r.getString(2)) } } }
        val words = o.getJSONArray("words").let { a -> List(a.length()) { a.getJSONArray(it).let { r -> r.getInt(0) until r.getInt(1) } } }
        return Words(rubies, words)
    }

    /**
     * The word of [segments] after [word] (start and end), or before it: the first that starts at
     * its end or later, or the last that starts before it; without [word], the first or last.
     * Null at either end.
     */
    fun stepWord(segments: List<List<Furigana.Segment>>, word: Pair<Int, Int>?, next: Boolean): IntRange? {
        val step = JSONObject().put("word", word?.let { JSONArray().put(it.first).put(it.second) } ?: JSONObject.NULL).put("next", next)
        val o = JSONObject(run("words", wordsArgs(segments, emptyList(), emptyList()).put("step", step)))
        return o.optJSONArray("to")?.let { it.getInt(0) until it.getInt(1) }
    }

    private fun wordsArgs(segments: List<List<Furigana.Segment>>, known: List<IntRange>, given: List<Ruby>) = JSONObject()
        .put("segments", JSONArray(segments.map { word -> JSONArray(word.map { JSONArray().put(it.text).put(it.reading ?: JSONObject.NULL) }) }))
        .put("known", JSONArray(known.map { JSONArray().put(it.first).put(it.last + 1) }))
        .put("given", JSONArray(given.map { JSONArray().put(it.start).put(it.end).put(it.reading) }))

    /**
     * [old] edited by hand into [new]: what came of [places] (characters' boxes of [old], each list
     * with whether its text is vertical), of [unchanged] and [spans] (ranges of [old]) and of
     * [offsets] in [new], and where each character of [new] came from ([Edit.origins], -1 for one
     * typed) and whether it was kept as it was ([Edit.kept]). As core's TextEdit.
     */
    class Edit(val places: List<List<RectF?>>, val unchanged: List<IntRange?>, val spans: List<IntRange?>, val offsets: List<Int>, val origins: IntArray, val kept: BooleanArray)

    fun edit(old: String, new: String, places: List<Pair<List<RectF?>, Boolean>> = emptyList(), unchanged: List<IntRange> = emptyList(), spans: List<IntRange> = emptyList(), offsets: List<Int> = emptyList()): Edit {
        fun ranges(all: List<IntRange>) = JSONArray(all.map { JSONArray().put(it.first).put(it.last + 1) })
        val args = JSONObject().put("old", old).put("new", new)
            .put("places", JSONArray(places.map { (boxes, vertical) -> JSONObject().put("boxes", BlockJson.characters(boxes)).put("vertical", vertical) }))
            .put("unchanged", ranges(unchanged)).put("spans", ranges(spans)).put("offsets", JSONArray(offsets))
        val o = JSONObject(run("edit", args))
        fun answers(key: String) = o.getJSONArray(key).let { a -> List(a.length()) { i -> a.optJSONArray(i)?.let { it.getInt(0) until it.getInt(1) } } }
        val origins = o.getJSONArray("origins").let { a -> IntArray(a.length()) { if (a.isNull(it)) -1 else a.getInt(it) } }
        val kept = o.getJSONArray("kept").let { a -> BooleanArray(a.length()) { a.getBoolean(it) } }
        val placed = o.getJSONArray("places").let { a -> List(a.length()) { BlockJson.characters(a.getJSONArray(it)) } }
        return Edit(placed, answers("unchanged"), answers("spans"), o.getJSONArray("offsets").let { a -> List(a.length()) { a.getInt(it) } }, origins, kept)
    }

    /** The colours of the ink and the background of the text in [pixels] (ARGB, [width] × [height]); null without any ink */
    fun textColors(pixels: IntArray, width: Int, height: Int): Pair<Int, Int>? {
        val answer = HiroiNative.screenPixels("textColors", "null", pixels, width, height) as String
        return JSONArray("[$answer]").optJSONArray(0)?.let { it.getInt(0) to it.getInt(1) }
    }

    /**
     * [pixels] (ARGB, [width] × [height], at [left], [top] on the screen) with the ink of [glyphs]
     * (on the screen, the text turned [angle] degrees, [margin] around them) painted over with
     * what's around it
     */
    fun inpaint(pixels: IntArray, width: Int, height: Int, left: Int, top: Int, glyphs: List<RectF>, angle: Float, margin: Float): IntArray {
        val args = JSONObject().put("left", left).put("top", top).put("glyphs", BlockJson.characters(glyphs)).put("angle", angle).put("margin", margin)
        return HiroiNative.screenPixels("inpaint", args.toString(), pixels, width, height) as IntArray
    }

    /** Writes a saved screen's [file]: [image] (a WebP) with [entries] (names to their text) in Hiroi's chunk */
    fun writeSaved(file: File, image: ByteArray, entries: Map<String, String>) {
        HiroiNative.savedScreen("write", JSONObject().put("file", file.path).put("entries", JSONObject(entries)).toString(), image)
    }

    /** Whether the file [input] reads is a saved screen: a WebP with Hiroi's chunk (reading past the other chunks) */
    fun isSaved(input: InputStream): Boolean = HiroiNative.savedScreenIn(object : HiroiNative.BytesBridge {
        override fun call(method: String, args: String): String? = null

        override fun bytes(method: String, args: String): ByteArray {
            val buffer = ByteArray(args.toInt())
            val n = input.read(buffer)
            return if (n <= 0) ByteArray(0) else buffer.copyOf(n)
        }

        override fun send(method: String, args: String, data: ByteArray): String? = throw IllegalArgumentException("no such method: $method")
    })

    /** The entries (names to their text) in a saved screen's [file]; null if it's a picture alone */
    fun savedEntries(file: File): Map<String, String>? {
        val answer = HiroiNative.savedScreen("entries", JSONObject().put("file", file.path).toString(), null)
        if (answer == "null") return null
        val o = JSONObject(answer)
        return o.keys().asSequence().associateWith { o.getString(it) }
    }
}

/**
 * Boxes ([TextBlock]) as they cross to the Rust core and are kept in saved screens' blocks.json:
 * rectangles [left, top, right, bottom], positions in the text's characters (UTF-16 units), a box
 * corrected by hand as the one it was read as with the text it was corrected to ("edited"), and
 * how OCR's text looks ("look", which blocks.json leaves out). And source.json's source.
 */
object BlockJson {
    /** [blocks], and [removed] (marked by hand as not text), with how OCR's text looks unless not [look] (blocks.json) */
    fun blocks(blocks: List<TextBlock>, removed: List<TextBlock> = emptyList(), look: Boolean = true) =
        JSONArray(blocks.map { block(it, look) } + removed.map { block(it, look).put("removed", true) })

    fun blocks(a: JSONArray): List<TextBlock> = List(a.length()) { block(a.getJSONObject(it)) }

    /** blocks.json's boxes, and those marked as not text */
    fun savedBlocks(a: JSONArray): Pair<List<TextBlock>, List<TextBlock>> {
        val all = List(a.length()) { a.getJSONObject(it) }
        return all.filterNot { it.optBoolean("removed") }.map(::block) to all.filter { it.optBoolean("removed") }.map(::block)
    }

    private fun block(block: TextBlock, includeLook: Boolean = true): JSONObject {
        // A box corrected by hand: the box it was read as, with the text it was corrected to
        block.original?.takeIf { block.parts.isEmpty() }?.let { return block(it, includeLook).put("edited", block.text) }
        return JSONObject()
            .put("text", block.text)
            .put("bounds", box(block.bounds))
            .put("characters", block.characters?.let(::characters) ?: JSONObject.NULL)
            .put("textOffset", block.textOffset)
            .put("ocr", block.ocr)
            .apply { block.selection?.let { put("selection", JSONArray().put(it.first).put(it.last + 1)) } }
            .apply { block.cursor?.let { put("cursor", it) } }
            .apply { if (block.rubies.isNotEmpty()) put("rubies", JSONArray(block.rubies.map { JSONArray().put(it.start).put(it.end).put(it.reading) })) }
            .apply { if (block.links.isNotEmpty()) put("links", JSONArray(block.links.map { JSONArray().put(it.start).put(it.end).put(it.url) })) }
            .putOpt("anchor", block.anchor)
            .apply { block.area?.let { put("area", box(it)) } }
            .apply { if (block.description) put("description", true) }
            .apply { if (includeLook) block.look?.let { put("look", look(it)) } }
    }

    private fun block(o: JSONObject): TextBlock {
        fun triples(key: String) = o.optJSONArray(key)?.let { a -> List(a.length()) { a.getJSONArray(it) } }.orEmpty()
        val block = TextBlock(
            text = o.getString("text"),
            bounds = rect(o.getJSONArray("bounds")),
            characters = o.optJSONArray("characters")?.let(::characters),
            textOffset = o.optInt("textOffset"),
            ocr = o.optBoolean("ocr"),
            selection = o.optJSONArray("selection")?.let { it.getInt(0) until it.getInt(1) },
            cursor = if (o.has("cursor") && !o.isNull("cursor")) o.getInt("cursor") else null,
            rubies = triples("rubies").map { Ruby(it.getInt(0), it.getInt(1), it.getString(2)) },
            links = triples("links").map { PageLink(it.getInt(0), it.getInt(1), it.getString(2)) },
            anchor = o.string("anchor"),
            area = o.optJSONArray("area")?.let(::rect),
            look = o.optJSONObject("look")?.let(::look),
            description = o.optBoolean("description"),
        )
        return o.string("edited")?.let(block::editedTo) ?: block
    }

    private fun look(look: TextLook): JSONObject = JSONObject()
        .put("ink", look.ink)
        .put("background", look.background)
        .put("glyphs", JSONArray(look.glyphs.map { g -> g?.let { JSONArray(listOf(it.left, it.top, it.right, it.bottom)) } ?: JSONObject.NULL }))
        .put("stroke", look.stroke)
        .put("outline", look.outline ?: JSONObject.NULL)
        .put("outlineWidth", look.outlineWidth)
        .put("angle", look.angle)
        .put("shadow", look.shadow ?: JSONObject.NULL)
        .put("alternatives", JSONArray(look.alternatives.map { JSONArray(it) }))

    private fun look(o: JSONObject): TextLook {
        fun color(key: String) = if (o.isNull(key)) null else o.getInt(key)
        val glyphs = o.getJSONArray("glyphs").let { a -> List(a.length()) { i -> a.optJSONArray(i)?.let { BoxF(it.getDouble(0).toFloat(), it.getDouble(1).toFloat(), it.getDouble(2).toFloat(), it.getDouble(3).toFloat()) } } }
        val alternatives = o.optJSONArray("alternatives")?.let { a -> List(a.length()) { i -> a.getJSONArray(i).let { s -> List(s.length()) { s.getString(it) } } } }.orEmpty()
        return TextLook(
            o.getInt("ink"), o.getInt("background"), glyphs, o.optDouble("stroke", 0.0).toFloat(), color("outline"),
            o.optDouble("outlineWidth", 0.0).toFloat(), o.optDouble("angle", 0.0).toFloat(), color("shadow"), alternatives,
        )
    }

    /** source.json's: where the text is from, and the areas left out */
    fun source(source: ScreenSource, ignored: List<Rect>): JSONObject = JSONObject()
        .putOpt("title", source.title)
        .putOpt("url", source.url)
        .put("pictures", JSONArray(source.pictures.map { JSONArray().put(it.left).put(it.top).put(it.right).put(it.bottom) }))
        .putOpt("playbackTime", source.playbackTime)
        .put("ignored", JSONArray(ignored.map(::box)))

    fun source(o: JSONObject): Pair<ScreenSource, List<Rect>> {
        fun rects(key: String) = o.optJSONArray(key)?.let { a -> List(a.length()) { rect(a.getJSONArray(it)) } }.orEmpty()
        val source = ScreenSource(o.string("title"), o.string("url"), rects("pictures").map(Rect::box), o.string("playbackTime"))
        return source to rects("ignored")
    }

    fun characters(characters: List<RectF?>) =
        JSONArray(characters.map { c -> c?.let { JSONArray(listOf(it.left, it.top, it.right, it.bottom)) } ?: JSONObject.NULL })

    fun characters(a: JSONArray): List<RectF?> = List(a.length()) { i ->
        a.optJSONArray(i)?.let { RectF(it.getDouble(0).toFloat(), it.getDouble(1).toFloat(), it.getDouble(2).toFloat(), it.getDouble(3).toFloat()) }
    }

    fun box(r: Rect) = JSONArray().put(r.left).put(r.top).put(r.right).put(r.bottom)

    fun rect(a: JSONArray) = Rect(a.getInt(0), a.getInt(1), a.getInt(2), a.getInt(3))

    /** The string under [key]; null if there's none. An empty one stays empty. */
    private fun JSONObject.string(key: String): String? = if (!has(key) || isNull(key)) null else getString(key)
}
