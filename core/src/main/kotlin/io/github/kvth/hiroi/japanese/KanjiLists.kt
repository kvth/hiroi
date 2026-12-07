package io.github.kvth.hiroi.japanese

/** A kanji's JLPT level (5 for N5 to 1 for N1), school grade (8: the rest of the Jōyō kanji, 9 and 10: name kanji), strokes and frequency rank */
data class KanjiLevel(val kanji: String, val jlpt: Int?, val grade: Int?, val strokes: Int?, val frequency: Int?)

/**
 * The kanji page's lists: kanji-levels.txt (a resource next to this class), made by
 * scripts/make-kanji-lists.py from Jonathan Waller's JLPT lists (CC BY) and KANJIDIC (CC BY-SA).
 */
object KanjiLevels {
    val all: Map<String, KanjiLevel> by lazy {
        val text = KanjiLevels::class.java.getResourceAsStream("kanji-levels.txt")!!.bufferedReader().use { it.readText() }
        parse(text)
    }

    internal fun parse(text: String): Map<String, KanjiLevel> {
        val out = LinkedHashMap<String, KanjiLevel>()
        for (line in text.lineSequence()) {
            if (line.isEmpty() || line.startsWith("#")) continue
            val f = line.split('\t')
            if (f.size < 5) continue
            out[f[0]] = KanjiLevel(f[0], f[1].toIntOrNull(), f[2].toIntOrNull(), f[3].toIntOrNull(), f[4].toIntOrNull())
        }
        return out
    }

    /** A part of the grid: its [name] and its kanji, the commonest first */
    data class Section(val name: String, val kanji: List<String>)

    /**
     * The grid's sections: N5 to N1, then the Jōyō kanji the JLPT lists don't have (by school
     * grade, the commonest first), the name kanji (jinmeiyō), and every other kanji of [deck]
     * (the words you have in Anki), so none of yours is missing. Empty sections are left out.
     */
    fun sections(deck: Collection<String> = emptyList(), levels: Map<String, KanjiLevel> = all): List<Section> {
        val order = compareBy<KanjiLevel>({ it.frequency ?: Int.MAX_VALUE }, { it.strokes ?: Int.MAX_VALUE }, { it.kanji })
        val sections = mutableListOf<Section>()
        for (n in 5 downTo 1) sections += Section("N$n", levels.values.filter { it.jlpt == n }.sortedWith(order).map { it.kanji })
        val joyo = levels.values.filter { it.jlpt == null && it.grade != null && it.grade <= 8 }
        sections += Section(JOYO, joyo.sortedWith(compareBy<KanjiLevel> { it.grade }.then(order)).map { it.kanji })
        sections += Section(JINMEIYO, levels.values.filter { it.jlpt == null && (it.grade == 9 || it.grade == 10) }.sortedWith(order).map { it.kanji })
        val listed = sections.flatMap { it.kanji }.toSet()
        val others = deck.filter { it !in listed && it.length == 1 && Japanese.isKanji(it[0]) }.distinct()
        sections += Section(DECK, others.sortedWith(compareBy({ levels[it]?.frequency ?: Int.MAX_VALUE }, { levels[it]?.strokes ?: Int.MAX_VALUE }, { it })))
        return sections.filter { it.kanji.isNotEmpty() }
    }

    /**
     * The section of [sections] [kanji] is in: its JLPT level (N5…N1), [JOYO], [JINMEIYO], or
     * [DECK] if it's in none of the lists but [inDeck]; null if it's in none.
     */
    fun sectionOf(kanji: String, inDeck: Boolean, levels: Map<String, KanjiLevel> = all): String? {
        val level = levels[kanji]
        return when {
            level?.jlpt != null -> "N${level.jlpt}"
            level?.grade != null && level.grade <= 8 -> JOYO
            level?.grade == 9 || level?.grade == 10 -> JINMEIYO
            inDeck && kanji.length == 1 && Japanese.isKanji(kanji[0]) -> DECK
            else -> null
        }
    }

    const val JOYO = "Jōyō, not in the JLPT lists"
    const val JINMEIYO = "Name kanji (jinmeiyō)"
    const val DECK = "Others in your deck"
}

/** A radical to find kanji by: its [strokes], [names] to type (its meanings, its Japanese name) and the [kanji] it's in */
data class Radical(val glyph: String, val strokes: Int, val names: List<String>, val kanji: Set<String>)

/**
 * Finding kanji by their radicals, as Akebi and Jisho do: radicals.txt (a resource next to this
 * class), made by scripts/make-kanji-lists.py from EDRDG's RADKFILE (CC BY-SA).
 */
object Radicals {
    val all: List<Radical> by lazy {
        val text = Radicals::class.java.getResourceAsStream("radicals.txt")!!.bufferedReader().use { it.readText() }
        parse(text)
    }

    internal fun parse(text: String): List<Radical> = text.lineSequence().filter { it.isNotEmpty() && !it.startsWith("#") }.mapNotNull { line ->
        val f = line.split('\t')
        if (f.size < 4) return@mapNotNull null
        Radical(f[0], f[1].toInt(), f[2].split(',').map { it.trim() }.filter { it.isNotEmpty() }, f[3].codePoints().toArray().map { String(Character.toChars(it)) }.toSet())
    }.toList()

    /** Kanji that have all [chosen] radicals, and the radicals that can still be chosen with them */
    data class Search(val kanji: List<String>, val possible: Set<String>)

    /**
     * The kanji with every radical [chosen] (by glyph), the fewest strokes first and among those
     * the commonest ([levels]); and the radicals the next choice can be, those some of them have
     * besides. Nothing chosen: no kanji, every radical possible.
     */
    fun search(chosen: Set<String>, radicals: List<Radical> = all, levels: Map<String, KanjiLevel> = KanjiLevels.all): Search {
        if (chosen.isEmpty()) return Search(emptyList(), radicals.map { it.glyph }.toSet())
        val picked = radicals.filter { it.glyph in chosen }
        if (picked.size < chosen.size) return Search(emptyList(), chosen)
        val kanji = picked.map { it.kanji }.reduce { a, b -> a intersect b }
        val possible = radicals.filter { it.glyph in chosen || it.kanji.any(kanji::contains) }.map { it.glyph }.toSet()
        val order = compareBy<String>({ levels[it]?.strokes ?: Int.MAX_VALUE }, { levels[it]?.frequency ?: Int.MAX_VALUE }, { it })
        return Search(kanji.sortedWith(order), possible)
    }

    /**
     * The radicals [query] names: one of its [Radical.names] or the [nicknames] given (by glyph)
     * starts with it, or it's the radical itself. Kana as hiragana, Latin letters in any case.
     */
    fun named(query: String, nicknames: Map<String, List<String>> = emptyMap(), radicals: List<Radical> = all): Set<String> {
        val q = normalize(query)
        if (q.isEmpty()) return radicals.map { it.glyph }.toSet()
        return radicals.filter { r -> r.glyph == query.trim() || (r.names + nicknames[r.glyph].orEmpty()).any { normalize(it).startsWith(q) } }.map { it.glyph }.toSet()
    }

    private fun normalize(text: String) = Japanese.toHiragana(text.trim().lowercase())
}
