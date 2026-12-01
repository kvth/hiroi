package io.github.kvth.hiroi

import org.json.JSONArray
import org.json.JSONObject

/**
 * How the sentence around a word is cut out of its text, as Yomitan's "Sentence parsing"
 * options: [scanExtent] characters are looked at either way, and [mode] says what ends it
 * ([MODES]): the [characters] and line breaks ("custom", the default), the characters only
 * ("custom-no-newlines"), line breaks only ("newlines") or nothing ("none").
 */
data class SentenceParsing(
    val scanExtent: Int = DEFAULT_EXTENT,
    val mode: String = "custom",
    val characters: List<Terminator> = DEFAULT_CHARACTERS,
) {
    /**
     * A character that ends a sentence ([character2] null), or a pair of quote marks
     * ([character1] opens, [character2] closes), as Yomitan's termination characters.
     * [includeAtStart]: the sentence after it starts with it (for a quote, with its opening
     * mark); [includeAtEnd]: the sentence before it ends with it (with its closing mark).
     */
    data class Terminator(
        val character1: Char,
        val character2: Char? = null,
        val includeAtStart: Boolean = false,
        val includeAtEnd: Boolean = character2 == null,
        val enabled: Boolean = true,
    ) {
        val isQuote get() = character2 != null

        fun toJson(): JSONObject = JSONObject()
            .put("enabled", enabled)
            .put("character1", character1.toString())
            .put("character2", character2?.toString() ?: JSONObject.NULL)
            .put("includeCharacterAtStart", includeAtStart)
            .put("includeCharacterAtEnd", includeAtEnd)

        companion object {
            /** Yomitan's JSON for one, as its settings have it; null if it isn't one */
            fun fromJson(o: JSONObject): Terminator? {
                val first = o.optString("character1").singleOrNull() ?: return null
                val second = if (o.isNull("character2")) null else o.optString("character2").singleOrNull() ?: return null
                return Terminator(
                    first,
                    second,
                    includeAtStart = o.optBoolean("includeCharacterAtStart", false),
                    includeAtEnd = o.optBoolean("includeCharacterAtEnd", second == null),
                    enabled = o.optBoolean("enabled", true),
                )
            }
        }
    }

    /**
     * The sentence around [wordStart]..[wordEnd] in [text], as Yomitan's extractSentence cuts it:
     * from the word, outwards, until a line break or an ending character (taken along if it's
     * included at that end, with any more after it that are too), or a quote mark it doesn't
     * open and close itself (left out unless included). A quote inside it is passed over whole,
     * its 。 and all: in 「行くぞ！」と叫んだ, 叫んだ's sentence is all of it, 行く's 行くぞ！.
     * Spaces at its ends are left out.
     *
     * Quotes in quotes are passed over innermost first. (Yomitan takes the outer quote off its
     * stack at the inner one's end, so in 「あ『い』う」。え the sentence of あ runs on past 。.)
     */
    fun sentence(text: String, wordStart: Int, wordEnd: Int): Pair<Int, Int> {
        val extent = scanExtent.coerceAtLeast(0)
        val from = maxOf(0, wordStart - extent)
        val to = minOf(text.length, wordEnd + 2 * extent - (wordStart - from))
        val atNewlines = mode == "custom" || mode == "newlines"
        val custom = mode == "custom" || mode == "custom-no-newlines"
        val enders = if (!custom) emptyMap() else characters.filter { it.enabled && !it.isQuote }.associateBy { it.character1 }
        val openings = if (!custom) emptyMap() else characters.filter { it.enabled && it.isQuote }.associateBy { it.character1 }
        val closings = if (!custom) emptyMap() else characters.filter { it.enabled && it.isQuote }.associateBy { it.character2!! }

        // The quotes being passed over, innermost first: the mark each ends at, in the direction of the scan
        val quotes = ArrayDeque<Char>()
        var start = wordStart
        while (start > from) {
            val c = text[start - 1]
            if (c == '\n' && atNewlines) break
            if (quotes.isEmpty()) {
                val ender = enders[c]
                if (ender != null) {
                    // It and the enders before it, while each starts the sentence after it
                    while (start > from && enders[text[start - 1]]?.includeAtStart == true) start--
                    break
                }
            }
            val opening = openings[c]
            if (opening != null) {
                if (quotes.isEmpty()) {
                    while (start > from && openings[text[start - 1]]?.includeAtStart == true) start--
                    break
                }
                if (quotes.first() == c) {
                    quotes.removeFirst()
                    start--
                    continue
                }
            }
            closings[c]?.let { quotes.addFirst(it.character1) }
            start--
        }
        quotes.clear()
        var end = wordEnd
        while (end < to) {
            val c = text[end]
            if (c == '\n' && atNewlines) break
            if (quotes.isEmpty()) {
                val ender = enders[c]
                if (ender != null) {
                    while (end < to && enders[text[end]]?.includeAtEnd == true) end++
                    break
                }
            }
            val closing = closings[c]
            if (closing != null) {
                if (quotes.isEmpty()) {
                    while (end < to && closings[text[end]]?.includeAtEnd == true) end++
                    break
                }
                if (quotes.first() == c) {
                    quotes.removeFirst()
                    end++
                    continue
                }
            }
            openings[c]?.let { quotes.addFirst(it.character2!!) }
            end++
        }
        while (start < wordStart && text[start].isWhitespace()) start++
        while (end > wordEnd && text[end - 1].isWhitespace()) end--
        return start to end
    }

    /** As Yomitan's settings have it (sentenceParsing), so its settings files can be read */
    fun toJson(): JSONObject = JSONObject()
        .put("scanExtent", scanExtent)
        .put("terminationCharacterMode", mode)
        .put("terminationCharacters", JSONArray(characters.map { it.toJson() }))

    companion object {
        /** Yomitan's: how far around the word a sentence is looked for */
        const val DEFAULT_EXTENT = 200

        /** Yomitan's modes of what ends a sentence */
        val MODES = listOf("custom", "custom-no-newlines", "newlines", "none")

        /** Yomitan's default termination characters: quote pairs, left out, then the characters that end a sentence, part of it */
        val DEFAULT_CHARACTERS: List<Terminator> =
            listOf('「' to '」', '『' to '』', '"' to '"', '\'' to '\'').map { (open, close) -> Terminator(open, close) } +
                ".!?．。！？…︒︕︖︙".map { Terminator(it) }

        /** Yomitan's JSON (sentenceParsing); what it lacks or has wrong is the default */
        fun fromJson(o: JSONObject?): SentenceParsing {
            if (o == null) return SentenceParsing()
            val characters = o.optJSONArray("terminationCharacters")?.let { a ->
                (0 until a.length()).mapNotNull { i -> a.optJSONObject(i)?.let(Terminator::fromJson) }
            }
            return SentenceParsing(
                scanExtent = o.optInt("scanExtent", DEFAULT_EXTENT).coerceAtLeast(0),
                mode = o.optString("terminationCharacterMode").takeIf { it in MODES } ?: "custom",
                characters = characters ?: DEFAULT_CHARACTERS,
            )
        }

        fun fromJson(json: String?): SentenceParsing = fromJson(json?.let { runCatching { JSONObject(it) }.getOrNull() })
    }
}
