package io.github.kvth.hiroi.japanese

import java.util.IdentityHashMap

/**
 * Each kanji's strokes in the order they're written, and what it's built from as a tree (働: 亻
 * and 動; 動: 重 and 力…), each part with the strokes it has: kanji-strokes.txt (a resource next
 * to this class), made by scripts/make-kanji-strokes.py from KanjiVG (CC BY-SA 3.0). [bytes] is
 * that file, as UTF-8; a kanji's line is only read when it's asked for.
 */
class KanjiStrokes(private val bytes: ByteArray) {
    /** Where each kanji's line starts in [bytes] */
    private val starts = HashMap<String, Int>()

    init {
        var start = 0
        while (start < bytes.size) {
            var end = start
            while (end < bytes.size && bytes[end] != '\n'.code.toByte()) end++
            if (end > start && bytes[start] != '#'.code.toByte()) {
                var tab = start
                while (tab < end && bytes[tab] != '\t'.code.toByte()) tab++
                starts[String(bytes, start, tab - start, Charsets.UTF_8)] = start
            }
            start = end + 1
        }
    }

    /** Whether [kanji]'s strokes are known */
    fun has(kanji: String): Boolean = kanji in starts

    /** [kanji]'s strokes and parts; null if they aren't known */
    fun get(kanji: String): Kanji? {
        val start = starts[kanji] ?: return null
        var end = start
        while (end < bytes.size && bytes[end] != '\n'.code.toByte()) end++
        val fields = String(bytes, start, end - start, Charsets.UTF_8).split('\t')
        if (fields.size < 3) return null
        val strokes = fields[2].split('|')
        val numbers = fields.getOrElse(3) { "" }.split(' ').map { position ->
            val (x, y) = position.split(',').map { it.toFloatOrNull() }.let { it.getOrNull(0) to it.getOrNull(1) }
            if (x != null && y != null) x to y else null
        }
        return Kanji(kanji, strokes, numbers.takeIf { it.size == strokes.size } ?: strokes.map { null }, parseTree(fields[1]))
    }

    /**
     * A kanji's [strokes] as SVG paths in a 109 × 109 box, in the order they're written, with
     * where each one's number goes ([numbers], null where it isn't known), and its [tree].
     */
    data class Kanji(val character: String, val strokes: List<String>, val numbers: List<Pair<Float, Float>?>, val tree: Part)

    /**
     * A part of a kanji ([text]: 亻), the kanji to look it up as ([kanji]: 人, the one it's a form
     * of), the [strokes] it has (numbered from 1, in order) and its own [parts]. The kanji itself
     * is the tree's root. A part fonts may not have (𠂊) has no text, and one that isn't a
     * character (KanjiVG's CDP-8BD0) no kanji either: only its strokes show what it is.
     */
    data class Part(val text: String, val kanji: String?, val strokes: List<Int>, val parts: List<Part>)

    /**
     * Where a part of a tree goes when it's drawn, in columns and rows: the parts without parts
     * of their own (the leaves) each in a column of their own, in order, all in the bottom row;
     * the others in the row of their depth, centred over the leaves under them ([column] is then
     * between two), as Akebi draws them. [parent] is where the part it's in is; null for the root.
     */
    data class Placed(val part: Part, val column: Double, val row: Int, val parent: Placed?)

    companion object {
        @Volatile
        private var loaded: KanjiStrokes? = null

        /** The app's kanji strokes, indexed once (on a background thread: it takes a moment) */
        fun get(): KanjiStrokes = loaded ?: synchronized(this) {
            loaded ?: KanjiStrokes(KanjiStrokes::class.java.getResourceAsStream("kanji-strokes.txt")!!.use { it.readBytes() }).also { loaded = it }
        }

        /** A tree as kanji-strokes.txt writes it: "働:1-13(亻=人:1-2,動:3-13(…))" */
        internal fun parseTree(text: String): Part {
            var i = 0
            fun part(): Part {
                val nameEnd = text.indexOf(':', i)
                val name = text.substring(i, nameEnd)
                i = nameEnd + 1
                var end = i
                while (end < text.length && text[end] != '(' && text[end] != ',' && text[end] != ')') end++
                val strokes = text.substring(i, end).split('.').filter { it.isNotEmpty() }.flatMap { range ->
                    val (from, to) = range.split('-').map(String::toInt).let { it.first() to it.last() }
                    (from..to).toList()
                }
                i = end
                val parts = ArrayList<Part>()
                if (i < text.length && text[i] == '(') {
                    i++
                    while (true) {
                        parts += part()
                        if (text[i++] == ')') break
                    }
                }
                val text = name.substringBefore('=')
                return Part(text, name.substringAfter('=', text).ifEmpty { null }, strokes, parts)
            }
            return part()
        }

        /** Where each part of [tree] goes ([Placed]), the root first, then each part before its own parts */
        fun layout(tree: Part): List<Placed> {
            fun depth(part: Part): Int = 1 + (part.parts.maxOfOrNull(::depth) ?: 0)
            val bottom = depth(tree) - 1
            // By identity: 林's two 木 are equal parts in different places
            val columns = IdentityHashMap<Part, Double>()
            var leaves = 0
            // The first and last leaf under each part
            fun span(part: Part): Pair<Int, Int> = (
                if (part.parts.isEmpty()) leaves.let { leaves++; it to it }
                else part.parts.map(::span).let { it.first().first to it.last().second }
            ).also { columns[part] = (it.first + it.second) / 2.0 }
            span(tree)
            val placed = ArrayList<Placed>()
            fun place(part: Part, row: Int, parent: Placed?) {
                val me = Placed(part, columns.getValue(part), if (part.parts.isEmpty()) bottom else row, parent)
                placed += me
                for (p in part.parts) place(p, row + 1, me)
            }
            place(tree, 0, null)
            return placed
        }
    }
}
