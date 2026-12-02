package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.dictionary.TermEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import org.json.JSONArray
import org.json.JSONObject

/**
 * The definitions marked in the results, for {marked-glossary}: a tap on a definition's number
 * marks it, one on the number or bullet of a list item in a definition marks only that item. A
 * dictionary like Jitendex has one definition per word with all its senses (①, ②…) in it, so
 * marking ② marks that sense only.
 */
object MarkedGlossary {
    /**
     * {marked-glossary} and its kinds: Yomitan's {glossary}, {glossary-brief}… of only what's
     * marked, the marker without "marked-"; empty if nothing is.
     */
    val MARKERS = listOf(
        "marked-glossary", "marked-glossary-brief", "marked-glossary-no-dictionary", "marked-glossary-plain", "marked-glossary-plain-no-dictionary",
    )

    /** The Yomitan marker [marker] (one of [MARKERS]) is made with */
    fun glossaryMarker(marker: String) = "{" + marker.removePrefix("marked-") + "}"

    /**
     * What's marked of a result: definition [definition] (in the results' order, the Full entry's
     * after the result's own), and in it glossary item [item] (-1: the whole definition), and in
     * that its [listItem]th list item, counting all its list items (li) in order (-1: the whole item).
     */
    data class Mark(val definition: Int, val item: Int = -1, val listItem: Int = -1) {
        companion object {
            /** Marks as the results page sends them: [{definition, item, li}…] */
            fun list(json: JSONArray?): List<Mark> = if (json == null) emptyList() else (0 until json.length()).mapNotNull { i ->
                json.optJSONObject(i)?.let { Mark(it.optInt("definition", -1), it.optInt("item", -1), it.optInt("li", -1)) }
            }.filter { it.definition >= 0 }
        }
    }

    /**
     * [term] with only its definitions that have a mark, and of those only what's marked; null
     * if nothing is. A list item kept keeps what leads to it (its lists, and what's before them in
     * those, such as Jitendex's part-of-speech tags), but not the other items of its lists, nor
     * what comes after them (Jitendex's forms).
     */
    fun term(term: TermGroup, marks: List<Mark>): TermGroup? {
        val definitions = term.definitions + term.copy(entries = term.more, more = emptyList()).definitions
        val glossaries = HashMap<Triple<String, String, String>, String>()
        for ((index, mine) in marks.groupBy { it.definition }.toSortedMap()) {
            val entry = definitions.getOrNull(index)?.entry ?: continue
            glossary(entry.glossary, mine)?.let { glossaries.putIfAbsent(key(entry), it) }
        }
        if (glossaries.isEmpty()) return null
        val entries = term.full().entries.mapNotNull { entry -> glossaries[key(entry)]?.let { entry.copy(glossary = it) } }
        return term.copy(entries = entries, more = emptyList())
    }

    /** What makes entries one definition ([TermGroup.definitions]) */
    private fun key(entry: TermEntry) = Triple(entry.dictionary, entry.definitionTags, entry.glossary)

    /** A definition's [glossary] (its JSON array of items) with only what [marks] mark; null if they mark nothing in it */
    private fun glossary(glossary: String, marks: List<Mark>): String? {
        if (marks.any { it.item < 0 }) return glossary
        val items = runCatching { JSONArray(glossary) }.getOrNull() ?: return null
        val out = JSONArray()
        for (i in 0 until items.length()) {
            val mine = marks.filter { it.item == i }
            if (mine.isEmpty()) continue
            val item = items.get(i)
            if (mine.any { it.listItem < 0 }) {
                out.put(item)
            } else {
                val content = (item as? JSONObject)?.takeIf { it.optString("type") == "structured-content" } ?: continue
                val pruned = Pruner(mine.map { it.listItem }.toSet()).prune(content.opt("content")) ?: continue
                out.put(copy(content).put("content", pruned))
            }
        }
        return if (out.length() == 0) null else out.toString()
    }

    /**
     * Structured content with only the list items [marked] (by their place among its list items,
     * as the results page counts them) and what leads to them.
     */
    private class Pruner(private val marked: Set<Int>) {
        private var count = 0

        /** [node] with only the marked list items in it, and what leads to them; null if it has none */
        fun prune(node: Any?): Any? = when (node) {
            is JSONArray -> {
                val children = (0 until node.length()).map { node.get(it) }
                val pruned = children.map { prune(it) }
                val last = pruned.indexOfLast { it != null }
                if (last < 0) {
                    null
                } else {
                    // What's before the list item kept, unless it's another list item; nothing after it
                    JSONArray().also { out ->
                        for ((j, child) in children.withIndex()) {
                            val kept = pruned[j]
                            if (kept != null) out.put(kept) else if (j < last && !hasListItem(child)) out.put(child)
                        }
                    }
                }
            }
            is JSONObject -> {
                val index = if (node.optString("tag") == "li") count++ else -1
                // Its own list items are counted all the same
                val content = prune(node.opt("content"))
                when {
                    index >= 0 && index in marked -> node
                    content != null -> copy(node).put("content", content)
                    else -> null
                }
            }
            else -> null
        }

        private fun hasListItem(node: Any?): Boolean = when (node) {
            is JSONArray -> (0 until node.length()).any { hasListItem(node.get(it)) }
            is JSONObject -> node.optString("tag") == "li" || hasListItem(node.opt("content"))
            else -> false
        }
    }

    private fun copy(node: JSONObject) = JSONObject().also { out -> node.keys().forEach { out.put(it, node.get(it)) } }
}
