package io.github.kvth.hiroi

import org.json.JSONArray
import org.json.JSONObject

/**
 * How the sentence around a word is cut out of its text, as Yomitan's "Sentence parsing"
 * options: [scanExtent] characters are looked at either way, and [mode] says what ends it
 * ([MODES]): the [characters] and line breaks ("custom", the default), the characters only
 * ("custom-no-newlines"), line breaks only ("newlines") or nothing ("none"). The settings page's;
 * the Rust core cuts the sentences out.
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
