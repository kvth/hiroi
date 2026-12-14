package io.github.kvth.hiroi

import org.json.JSONArray
import org.json.JSONObject

/**
 * A saved screen's JSON files: blocks.json (the boxes), source.json (where the text is from, and
 * the areas left out) and tree.json (the windows and views as captured, [RawScreen]). Rectangles
 * are [left, top, right, bottom].
 */
object ScreenJson {
    fun blocks(blocks: List<ScreenBlock>) = JSONArray(blocks.map(::block))

    fun blocks(json: JSONArray): List<ScreenBlock> = List(json.length()) { block(json.getJSONObject(it)) }

    fun source(source: ScreenSource, ignored: List<Box>): JSONObject = JSONObject()
        .putOpt("title", source.title)
        .putOpt("url", source.url)
        .put("pictures", JSONArray(source.pictures.map(::box)))
        .putOpt("playbackTime", source.playbackTime)
        .put("ignored", JSONArray(ignored.map(::box)))

    /** source.json's source and the areas left out */
    fun source(json: JSONObject): Pair<ScreenSource, List<Box>> = ScreenSource(
        title = json.string("title"),
        url = json.string("url"),
        pictures = boxes(json.optJSONArray("pictures")),
        playbackTime = json.string("playbackTime"),
    ) to boxes(json.optJSONArray("ignored"))

    fun tree(screen: RawScreen): JSONObject = JSONObject()
        .putOpt("accessibilityButtonLabel", screen.accessibilityButtonLabel)
        .put("windows", JSONArray(screen.windows.map { window ->
            JSONObject()
                .put("type", window.type)
                .put("active", window.active)
                .putOpt("title", window.title)
                .putOpt("package", window.packageName)
                .put("box", box(window.box))
                .put("root", node(window.root))
        }))

    fun tree(json: JSONObject): RawScreen {
        val windows = json.getJSONArray("windows")
        return RawScreen(
            List(windows.length()) { i ->
                val window = windows.getJSONObject(i)
                RawWindow(
                    window.getInt("type"), window.optBoolean("active"), window.string("title"), window.string("package"),
                    box(window.getJSONArray("box")), node(window.getJSONObject("root")),
                )
            },
            json.string("accessibilityButtonLabel"),
        )
    }

    private fun block(block: ScreenBlock) = JSONObject()
        .put("text", block.text)
        .put("bounds", box(block.bounds))
        .put("characters", block.characters?.let(::characters) ?: JSONObject.NULL)
        .put("textOffset", block.textOffset)
        .put("ocr", block.ocr)
        .apply { block.selection?.let { put("selection", range(it)) } }
        .apply { block.cursor?.let { put("cursor", it) } }
        .apply { if (block.rubies.isNotEmpty()) put("rubies", JSONArray(block.rubies.map { JSONArray(listOf(it.start, it.end, it.reading)) })) }
        .apply { if (block.links.isNotEmpty()) put("links", JSONArray(block.links.map { JSONArray(listOf(it.start, it.end, it.url)) })) }
        .putOpt("anchor", block.anchor)
        .putOpt("edited", block.edited)
        .apply { block.area?.let { put("area", box(it)) } }
        .apply { if (block.removed) put("removed", true) }

    private fun block(o: JSONObject) = ScreenBlock(
        text = o.getString("text"),
        bounds = box(o.getJSONArray("bounds")),
        characters = o.optJSONArray("characters")?.let(::characters),
        textOffset = o.optInt("textOffset"),
        ocr = o.optBoolean("ocr"),
        selection = o.optJSONArray("selection")?.let(::range),
        cursor = if (o.has("cursor")) o.getInt("cursor") else null,
        rubies = o.optJSONArray("rubies")?.let { a -> List(a.length()) { i -> a.getJSONArray(i).let { Ruby(it.getInt(0), it.getInt(1), it.getString(2)) } } }.orEmpty(),
        links = o.optJSONArray("links")?.let { a -> List(a.length()) { i -> a.getJSONArray(i).let { PageLink(it.getInt(0), it.getInt(1), it.getString(2)) } } }.orEmpty(),
        anchor = o.string("anchor"),
        edited = o.string("edited"),
        area = o.optJSONArray("area")?.let(::box),
        removed = o.optBoolean("removed"),
    )

    /** A view, leaving out what's as usual (visible, not editable…) and what it hasn't (no text, no children) */
    private fun node(node: RawNode): JSONObject = JSONObject()
        .putOpt("class", node.className)
        .putOpt("id", node.viewId)
        .putOpt("text", node.text)
        .putOpt("description", node.description)
        .putOpt("state", node.state)
        .put("box", box(node.box))
        .apply {
            if (!node.visible) put("visible", false)
            if (node.editable) put("editable", true)
            if (node.clickable) put("clickable", true)
            if (node.hint) put("hint", true)
            node.characters?.let { put("characters", characters(it)) }
            node.selection?.let { put("selection", range(it)) }
            node.cursor?.let { put("cursor", it) }
            if (node.extras.isNotEmpty()) put("extras", JSONObject(node.extras))
            if (node.children.isNotEmpty()) put("children", JSONArray(node.children.map(::node)))
        }

    private fun node(o: JSONObject): RawNode = RawNode(
        className = o.string("class"),
        viewId = o.string("id"),
        text = o.string("text"),
        description = o.string("description"),
        state = o.string("state"),
        box = box(o.getJSONArray("box")),
        visible = o.optBoolean("visible", true),
        editable = o.optBoolean("editable"),
        clickable = o.optBoolean("clickable"),
        hint = o.optBoolean("hint"),
        characters = o.optJSONArray("characters")?.let(::characters),
        selection = o.optJSONArray("selection")?.let(::range),
        cursor = if (o.has("cursor")) o.getInt("cursor") else null,
        extras = o.optJSONObject("extras")?.let { e -> e.keys().asSequence().associateWith { e.getString(it) } }.orEmpty(),
        children = o.optJSONArray("children")?.let { a -> List(a.length()) { node(a.getJSONObject(it)) } }.orEmpty(),
    )

    private fun characters(characters: List<BoxF?>) =
        JSONArray(characters.map { c -> c?.let { JSONArray(listOf(it.left, it.top, it.right, it.bottom)) } ?: JSONObject.NULL })

    private fun characters(a: JSONArray): List<BoxF?> = List(a.length()) { i ->
        a.optJSONArray(i)?.let { BoxF(it.getDouble(0).toFloat(), it.getDouble(1).toFloat(), it.getDouble(2).toFloat(), it.getDouble(3).toFloat()) }
    }

    /** A range of characters as [start, end), as Android's selections */
    private fun range(range: IntRange) = JSONArray(listOf(range.first, range.last + 1))

    private fun range(a: JSONArray) = a.getInt(0) until a.getInt(1)

    private fun box(box: Box) = JSONArray(listOf(box.left, box.top, box.right, box.bottom))

    private fun box(a: JSONArray) = Box(a.getInt(0), a.getInt(1), a.getInt(2), a.getInt(3))

    private fun boxes(a: JSONArray?): List<Box> = if (a == null) emptyList() else List(a.length()) { box(a.getJSONArray(it)) }

    /** The string under [key]; null if there's none. An empty one stays empty: a view's empty text isn't no text. */
    private fun JSONObject.string(key: String): String? = if (!has(key) || isNull(key)) null else getString(key)
}
