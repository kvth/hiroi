package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.audio.WordAudio
import org.json.JSONArray
import org.json.JSONObject
import java.net.URI
import java.net.URLDecoder
import java.net.URLEncoder

/**
 * An example sentence with the word, for a card: the [sentence], where the [word] is in it (to
 * bold it), the sentence with [furigana] in Anki's format (食[た]べる), its English
 * [translation], the addresses of its [audio] and [image], and [credit], who made it and its
 * licenses (HTML). Its files go into Anki as [media] with their extension.
 */
data class Example(
    val source: String,
    val sentence: String,
    val word: IntRange?,
    val furigana: String,
    val translation: String,
    val audio: String?,
    val image: String?,
    val credit: String,
    val media: String,
)

/**
 * Finds example sentences for a word: Tatoeba's (sentences and recordings people contributed,
 * under CC licenses) and Immersion Kit's (lines from anime, dramas and games, with their audio
 * and a screenshot). [fetch] gets a URL's bytes, null if it fails; tests replace it.
 */
class ExampleSentences(private val fetch: (String) -> ByteArray? = WordAudio::httpFetch) {

    /** [source]'s example of [word] (its dictionary form); null if it has none. Throws if [source] can't be asked. */
    fun find(source: String, word: String): Example? = findAll(source, word, 1).firstOrNull()

    /**
     * [source]'s examples of [word] (its dictionary form), the best first, as many as it gives
     * (Tatoeba: up to 20 of each search); empty if it has none. Throws if [source] can't be asked.
     *
     * Tatoeba's with a recording that may be used come first: its search for sentences with a
     * recording and an English translation; if that has fewer than [count] such recordings (its
     * search can't tell those whose license keeps them on Tatoeba), recorded ones without a
     * translation too; and if there are still fewer than [count] sentences, those without a
     * recording.
     */
    fun findAll(source: String, word: String, count: Int): List<Example> = when (source) {
        TATOEBA -> {
            val found = ArrayList<Example>()
            fun add(examples: List<Example>) { found += examples.filter { e -> found.none { it.media == e.media } } }
            fun recorded() = found.count { it.audio != null }
            add(tatoebaExamples(ask(TATOEBA, tatoebaUrl(word, withAudio = true)), word))
            if (recorded() < count) add(tatoebaExamples(ask(TATOEBA, tatoebaUrl(word, withAudio = true, translated = false)), word).filter { it.audio != null })
            if (found.size < count) add(tatoebaExamples(ask(TATOEBA, tatoebaUrl(word, withAudio = false)), word))
            // Those with a recording first, each search's in its order
            found.sortedBy { it.audio == null }
        }
        IMMERSION_KIT -> immersionKitExamples(ask(IMMERSION_KIT, immersionKitUrl(word)), word)
        else -> emptyList()
    }

    /** An example's audio or image; null if it can't be had */
    fun download(url: String): ByteArray? = fetch(url)?.takeIf { it.isNotEmpty() }

    private fun ask(source: String, url: String): String = fetch(url)?.let { String(it) } ?: throw IllegalStateException("${label(source)} didn't answer")

    companion object {
        const val TATOEBA = "tatoeba"
        const val IMMERSION_KIT = "immersion-kit"

        /** The sources, in the order {example-sentence} tries them by default */
        val SOURCES = listOf(TATOEBA, IMMERSION_KIT)

        fun label(source: String) = if (source == TATOEBA) "Tatoeba" else "Immersion Kit"

        /**
         * Tatoeba's search for Japanese sentences with [word] and an English translation, shortest
         * first; [withAudio]: only those with a recording; not [translated]: also those without an
         * English translation (with it where there is one). Its search also finds inflected forms.
         */
        fun tatoebaUrl(word: String, withAudio: Boolean, translated: Boolean = true): String {
            val params = listOfNotNull(
                "lang" to "jpn",
                "q" to tatoebaQuery(word),
                ("has_audio" to "yes").takeIf { withAudio },
                ("trans:lang" to "eng").takeIf { translated },
                "showtrans:lang" to "eng",
                "is_unapproved" to "no",
                "sort" to "words",
                "limit" to "20",
                "include" to "audios,transcriptions",
            )
            return "https://api.tatoeba.org/v1/sentences?" + params.joinToString("&") { (k, v) -> "$k=${encode(v)}" }
        }

        /** [word] as a ManticoreSearch query: its operators escaped */
        private fun tatoebaQuery(word: String) = word.replace(Regex("""[\\!"$'()\-/<@^|~=*]""")) { "\\" + it.value }

        /**
         * The example in Tatoeba's answer: of the shortest sentences, one that has [word] as it's
         * written, else the shortest; with a recording whose license allows using it outside
         * Tatoeba (others aren't downloadable), if the answer has such sentences at all.
         */
        fun tatoebaExample(json: String, word: String): Example? = tatoebaExamples(json, word).firstOrNull()

        /**
         * The examples in Tatoeba's answer, the best first, as [tatoebaExample] picks one: those
         * with a recording that may be used outside Tatoeba first, and of each, those that have
         * [word] as it's written before the others, shortest first.
         */
        fun tatoebaExamples(json: String, word: String): List<Example> {
            val sentences = JSONObject(json).optJSONArray("data").objects()
            val (withAudio, without) = sentences.partition { reusableAudio(it) != null }
            fun best(list: List<JSONObject>) = list.partition { word in it.optString("text") }.let { (has, rest) -> has + rest }
            return (best(withAudio) + best(without)).map { tatoebaExample(it, word) }
        }

        /** [sentence], one of Tatoeba's, as an example of [word] */
        private fun tatoebaExample(sentence: JSONObject, word: String): Example {
            val text = sentence.getString("text")
            val id = sentence.getLong("id")
            val translations = sentence.optJSONArray("translations").objects().filter { it.optString("lang") == "eng" }
            val translation = (translations.firstOrNull { it.optBoolean("is_direct") } ?: translations.firstOrNull())?.optString("text").orEmpty()
            val furigana = sentence.optJSONArray("transcriptions").objects().firstOrNull { it.optString("script") == "Hrkt" }?.optString("text")
            val audio = reusableAudio(sentence)
            // Who wrote the sentence and who recorded it, under which licenses (CC BY asks to say so)
            val credit = buildString {
                append("<a href=\"https://tatoeba.org/sentences/show/").append(id).append("\">Tatoeba #").append(id).append("</a>")
                listOfNotNull(sentence.value("owner"), sentence.value("license")).takeIf { it.isNotEmpty() }
                    ?.let { append(" (").append(Html.escape(it.joinToString(", "))).append(")") }
                audio?.let { append(" · audio: ").append(Html.escape(listOfNotNull(it.value("author"), it.value("license")).joinToString(", "))) }
            }
            return Example(
                TATOEBA, text, wordIn(text, word), furigana?.let(::ankiFurigana).orEmpty(), translation,
                audio?.let { "https://api.tatoeba.org/v1/audios/${it.getLong("id")}/file" }, null, credit, "hiroi_tatoeba_$id",
            )
        }

        /**
         * A recording of [sentence] that may be used outside Tatoeba: one with a license. It's
         * downloaded from /v1/audios/{id}/file, as the API describes it: the download_url its
         * answers have (/v1/audio/…, singular) is not found.
         */
        private fun reusableAudio(sentence: JSONObject): JSONObject? =
            sentence.optJSONArray("audios").objects().firstOrNull { it.value("license") != null && it.optLong("id") > 0 }

        /** A JSON string that's there: not missing, empty or null */
        private fun JSONObject.value(key: String): String? = if (isNull(key)) null else optString(key).takeIf { it.isNotEmpty() }

        /**
         * Furigana in Anki's format ( 食[た]べる), already HTML, as ruby, as Anki's {{furigana:}}
         * filter makes it: each run of characters before a space or tag with its reading
         */
        fun rubyHtml(anki: String): String =
            Regex(""" ?([^ >]+?)\[(.+?)]""").replace(anki) { m -> "<ruby><rb>${m.groupValues[1]}</rb><rt>${m.groupValues[2]}</rt></ruby>" }

        /** Tatoeba's furigana ([食|た]べる, [日本|に|ほん]) in Anki's format ( 食[た]べる,  日本[にほん]) */
        fun ankiFurigana(tatoeba: String): String =
            Regex("""\[([^|\]]+)((?:\|[^|\]]*)+)]""").replace(tatoeba) { m -> " ${m.groupValues[1]}[${m.groupValues[2].replace("|", "")}]" }.trimStart()

        /** Immersion Kit's search for [word], with its media as addresses; its examples come shortest first. */
        fun immersionKitUrl(word: String) = "https://apiv2.immersionkit.com/search?q=${encode(word)}&showUrlInMedia=true"

        /**
         * The example in Immersion Kit's answer: the shortest with a recording and the word found
         * in it (as Immersion Kit finds it, inflected forms too).
         */
        fun immersionKitExample(json: String, word: String): Example? = immersionKitExamples(json, word).firstOrNull()

        /** The examples in Immersion Kit's answer with a recording and the word found in them, shortest first */
        fun immersionKitExamples(json: String, word: String): List<Example> =
            JSONObject(json).optJSONArray("examples").objects()
                .filter { it.value("sound") != null && (it.optJSONArray("matched_indexes")?.length() ?: 0) > 0 }
                .map { immersionKitExample(it, word) }

        /** [example], one of Immersion Kit's, as an example of [word]. The show's name comes from where its files are (…/media/anime/My%20Neighbor%20Totoro/media/…). */
        private fun immersionKitExample(example: JSONObject, word: String): Example {
            val text = example.getString("sentence")
            val sound = example.getString("sound")
            val path = runCatching { URI(sound).rawPath.split('/') }.getOrDefault(emptyList())
            val at = path.indexOf("media")
            val category = path.getOrNull(at + 1)?.let(::decode)
            val show = path.getOrNull(at + 2)?.let(::decode)
                ?: example.optString("title").split('_').joinToString(" ") { it.replaceFirstChar(Char::uppercaseChar) }
            val credit = "Immersion Kit · " + Html.escape(show) + (category?.let { " (${Html.escape(it)})" } ?: "")
            return Example(
                IMMERSION_KIT, text, matchedWord(example, text) ?: wordIn(text, word), example.optString("sentence_with_furigana"),
                example.optString("translation"), sound, example.value("image"), credit,
                "hiroi_immersionkit_" + example.optString("id").replace(Regex("[^A-Za-z0-9_-]"), "_"),
            )
        }

        /** Where Immersion Kit found the word: its first match, in the sentence's words (word_list), without the spaces it can take in */
        private fun matchedWord(example: JSONObject, text: String): IntRange? {
            val words = example.optJSONArray("word_list")?.let { a -> List(a.length()) { a.optString(it) } } ?: return null
            if (words.joinToString("") != text) return null
            val match = example.optJSONArray("matched_indexes")?.optJSONObject(0) ?: return null
            val index = match.optInt("index")
            val length = match.optInt("length")
            if (index < 0 || length <= 0 || index + length > words.size) return null
            var start = words.take(index).sumOf { it.length }
            var end = start + words.subList(index, index + length).sumOf { it.length }
            // Not the spaces or the brackets and punctuation it can take in (仕留め損なった》: 損なった)
            while (start < end && edge(text[start])) start++
            while (end > start && edge(text[end - 1])) end--
            return (start until end).takeIf { !it.isEmpty() }
        }

        /** Whether [c] is space, a bracket or punctuation, which a word in bold leaves out */
        private fun edge(c: Char) = c.isWhitespace() || c in EDGES

        /** Brackets and punctuation around a word, as Hiroi's note types leave them out of it */
        private const val EDGES = "《》「」『』（）()【】〈〉［］[]〔〕、。，．！？!?,.…・〜～\"“”‘’'"

        /** [word] in [text] as it's written, if it's there */
        private fun wordIn(text: String, word: String): IntRange? = text.indexOf(word).takeIf { it >= 0 && word.isNotEmpty() }?.let { it until it + word.length }

        private fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else List(length()) { optJSONObject(it) }.filterNotNull()

        private fun encode(text: String) = URLEncoder.encode(text, "UTF-8")

        private fun decode(text: String) = URLDecoder.decode(text.replace("+", "%2B"), "UTF-8")
    }
}
