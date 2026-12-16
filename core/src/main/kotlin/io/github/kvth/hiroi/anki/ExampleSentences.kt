package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.audio.HttpAnswer
import io.github.kvth.hiroi.audio.WordAudio
import io.github.kvth.hiroi.japanese.Japanese
import io.github.kvth.hiroi.marks.WordMatcher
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
 * and a screenshot). Only sentences that have the word ([wordIn]): both also send ones with only
 * some of its parts, anywhere. [fetch] gets a URL's bytes, null if it fails ([httpFetch]: asked
 * again when the server is busy); tests replace it. Tatoeba's come from the sentences on the
 * phone ([corpus]), if it has them, without asking its website, which is only asked for a word
 * they have no example of. The last few answers are kept, so a card needn't ask again for the
 * examples the panel showed (Immersion Kit allows only a few searches in a row).
 */
class ExampleSentences(
    private val corpus: () -> ExampleCorpus? = { ExampleCorpus.installed },
    private val fetch: (String) -> ByteArray? = ::httpFetch,
) {

    /** [source]'s example of [word] (its dictionary form, read [reading]); null if it has none. Throws if [source] can't be asked. */
    fun find(source: String, word: String, reading: String? = null): Example? = findAll(source, word, 1, reading).firstOrNull()

    /**
     * [source]'s examples of [word] (its dictionary form), the best first, as many as it gives
     * (Tatoeba: up to 20 of each search); empty if it has none. Throws if [source] can't be asked.
     * A sentence with the word in kana, as its [reading], is one too.
     *
     * Tatoeba's with a recording that may be used come first: its search for sentences with a
     * recording and an English translation; if that has fewer than [count] such recordings (its
     * search can't tell those whose license keeps them on Tatoeba), recorded ones without a
     * translation too; and if there are still fewer than [count] sentences, those without a
     * recording.
     */
    fun findAll(source: String, word: String, count: Int, reading: String? = null): List<Example> = when (source) {
        TATOEBA -> corpus()?.let { c -> runCatching { c.best(word, reading, count) }.getOrNull()?.takeIf { it.isNotEmpty() } } ?: run {
            val found = ArrayList<Example>()
            fun add(examples: List<Example>) { found += examples.filter { e -> found.none { it.media == e.media } } }
            fun recorded() = found.count { it.audio != null }
            add(tatoebaExamples(ask(TATOEBA, tatoebaUrl(word, withAudio = true)), word, reading))
            if (recorded() < count) add(tatoebaExamples(ask(TATOEBA, tatoebaUrl(word, withAudio = true, translated = false)), word, reading).filter { it.audio != null })
            if (found.size < count) add(tatoebaExamples(ask(TATOEBA, tatoebaUrl(word, withAudio = false)), word, reading))
            // Those with a recording first, each search's in its order
            found.sortedBy { it.audio == null }
        }
        IMMERSION_KIT -> immersionKitExamples(ask(IMMERSION_KIT, immersionKitUrl(word)), word, reading)
        else -> emptyList()
    }

    /** An example's audio or image; null if it can't be had */
    fun download(url: String): ByteArray? = fetch(url)?.takeIf { it.isNotEmpty() }

    /** The last [KEPT_ANSWERS] answers, by URL */
    private val answers = object : LinkedHashMap<String, String>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, String>) = size > KEPT_ANSWERS
    }

    private fun ask(source: String, url: String): String = synchronized(answers) { answers[url] }
        ?: fetch(url)?.let { String(it) }?.also { synchronized(answers) { answers[url] = it } }
        ?: throw IllegalStateException("${label(source)} didn't answer")

    companion object {
        const val TATOEBA = "tatoeba"
        const val IMMERSION_KIT = "immersion-kit"

        /** The sources, in the order {example-sentence} tries them by default */
        val SOURCES = listOf(TATOEBA, IMMERSION_KIT)

        fun label(source: String) = if (source == TATOEBA) "Tatoeba" else "Immersion Kit"

        private const val KEPT_ANSWERS = 20

        /** How long to wait before asking again, in milliseconds, each time a server is busy or doesn't answer */
        private val RETRY_WAITS = listOf(1000L, 3000L)

        /** The longest wait a server's Retry-After is followed for, in seconds; Immersion Kit's is 10 */
        private const val MAX_RETRY_AFTER = 15

        /** [url]'s bytes, downloaded as [WordAudio.httpFetch] does, but asked again ([retrying]) when the server is busy */
        fun httpFetch(url: String): ByteArray? = retrying(url, WordAudio::httpGet, Thread::sleep)

        /**
         * [url]'s bytes from [get], asked again after a wait ([RETRY_WAITS], or the server's
         * Retry-After up to [MAX_RETRY_AFTER] seconds) if it didn't answer, asked to slow down
         * (429: Immersion Kit allows about ten searches in a row) or had a problem (5xx); not if it
         * said there's no such file. Null if it still fails, or if [sleep] is interrupted.
         */
        fun retrying(url: String, get: (String) -> HttpAnswer, sleep: (Long) -> Unit): ByteArray? {
            for (attempt in 0..RETRY_WAITS.size) {
                val answer = get(url)
                answer.body?.let { return it }
                val busy = answer.code == 0 || answer.code == 408 || answer.code == 429 || answer.code in 500..599
                if (!busy || attempt == RETRY_WAITS.size) return null
                val wait = answer.retryAfter?.takeIf { it in 0..MAX_RETRY_AFTER }?.let { it * 1000L } ?: RETRY_WAITS[attempt]
                try {
                    sleep(wait)
                } catch (e: InterruptedException) {
                    Thread.currentThread().interrupt()
                    return null
                }
            }
            return null
        }

        /**
         * Tatoeba's search for Japanese sentences with [word] and an English translation, shortest
         * first; [withAudio]: only those with a recording; not [translated]: also those without an
         * English translation (with it where there is one).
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

        /**
         * [word] as a ManticoreSearch query, its operators escaped. Tatoeba's search finds each of
         * a word's characters anywhere in a sentence or its reading (ずに: 静かに, まずい), so the
         * query is a phrase, the characters together: for a word that inflects, the part its forms
         * share (食べ for 食べる, 勉強 for 勉強する). A kana word that inflects (ある, する) shares
         * too little of its forms for that, so it's asked for as before, its characters anywhere.
         */
        fun tatoebaQuery(word: String): String {
            val stem = when {
                word.length > 2 && word.endsWith("する") -> word.dropLast(2)
                word.length > 1 && word.last() in INFLECTING_ENDS -> word.dropLast(1)
                else -> word
            }
            fun escape(text: String) = text.replace(Regex("""[\\!"$'()\-/<@^|~=*]""")) { "\\" + it.value }
            return if (stem != word && Japanese.isKanaOnly(stem)) escape(word) else "\"" + escape(stem) + "\""
        }

        /** The last kana of verbs and い-adjectives, which their forms change */
        private const val INFLECTING_ENDS = "うくぐすつぬぶむるい"

        /**
         * The example in Tatoeba's answer: of the shortest sentences with [word] ([wordIn]), one
         * that has it as it's written, else the shortest; with a recording whose license allows
         * using it outside Tatoeba (others aren't downloadable), if the answer has such sentences at all.
         */
        fun tatoebaExample(json: String, word: String, reading: String? = null): Example? = tatoebaExamples(json, word, reading).firstOrNull()

        /**
         * The examples in Tatoeba's answer with [word] ([wordIn]), the best first, as
         * [tatoebaExample] picks one: those with a recording that may be used outside Tatoeba
         * first, and of each, those that have [word] as it's written before the others, shortest first.
         */
        fun tatoebaExamples(json: String, word: String, reading: String? = null): List<Example> {
            val find = wordFinder(word, reading)
            val sentences = JSONObject(json).optJSONArray("data").objects().mapNotNull { s -> find(s.optString("text")) { true }?.let { s to it } }
            val (withAudio, without) = sentences.partition { reusableAudio(it.first) != null }
            fun best(list: List<Pair<JSONObject, IntRange>>) = list.partition { word in it.first.optString("text") }.let { (has, rest) -> has + rest }
            return (best(withAudio) + best(without)).map { (sentence, at) -> tatoebaExample(sentence, at) }
        }

        /** [sentence], one of Tatoeba's, as an example of the word [at] in it */
        private fun tatoebaExample(sentence: JSONObject, at: IntRange): Example {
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
                TATOEBA, text, at, furigana?.let(::ankiFurigana).orEmpty(), translation,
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

        /**
         * [example]'s furigana as ruby ([rubyHtml]) with the word in bold, if its furigana are
         * those of its sentence; else the sentence with the word in bold. Not yet HTML.
         */
        fun sentenceHtml(example: Example): String {
            val word = example.word
            val furigana = example.furigana
            if (furigana.isNotEmpty()) {
                // The furigana's text, each run of characters with its reading or none
                val parts = ArrayList<Pair<String, String?>>()
                var at = 0
                for (m in RUBY.findAll(furigana)) {
                    if (m.range.first > at) parts += furigana.substring(at, m.range.first) to null
                    parts += m.groupValues[1] to m.groupValues[2]
                    at = m.range.last + 1
                }
                if (at < furigana.length) parts += furigana.substring(at) to null
                if (parts.joinToString("") { it.first } == example.sentence) return buildString {
                    var position = 0
                    var bold = false
                    for ((text, reading) in parts) {
                        val end = position + text.length
                        // A run with furigana is bold as a whole; one without, by its characters
                        val pieces = if (reading != null || word == null) listOf(position until end)
                        else listOf(position until minOf(maxOf(word.first, position), end), maxOf(word.first, position) until minOf(word.last + 1, end), minOf(maxOf(word.last + 1, position), end) until end)
                        for (piece in pieces) {
                            if (piece.isEmpty()) continue
                            val inWord = word != null && piece.first <= word.last && piece.last >= word.first
                            if (inWord != bold) {
                                append(if (inWord) "<b>" else "</b>")
                                bold = inWord
                            }
                            val pieceText = example.sentence.substring(piece)
                            if (reading == null) append(Html.escape(pieceText))
                            else append("<ruby><rb>").append(Html.escape(pieceText)).append("</rb><rt>").append(Html.escape(reading)).append("</rt></ruby>")
                        }
                        position = end
                    }
                    if (bold) append("</b>")
                }
            }
            if (word == null) return Html.escape(example.sentence)
            return Html.escape(example.sentence.substring(0, word.first)) + "<b>" + Html.escape(example.sentence.substring(word)) + "</b>" +
                Html.escape(example.sentence.substring(word.last + 1))
        }

        /** A run of characters with its furigana in Anki's format ( 食[た]べる) */
        private val RUBY = Regex(""" ?([^ \[\]]+?)\[([^\]]+)]""")

        /** Tatoeba's furigana ([食|た]べる, [日本|に|ほん]) in Anki's format ( 食[た]べる,  日本[にほん]) */
        fun ankiFurigana(tatoeba: String): String =
            Regex("""\[([^|\]]+)((?:\|[^|\]]*)+)]""").replace(tatoeba) { m -> " ${m.groupValues[1]}[${m.groupValues[2].replace("|", "")}]" }.trimStart()

        /**
         * Immersion Kit's search for [word], with its media as addresses (show_url_in_media; it
         * ignores showUrlInMedia, as it was called, and sends only the files' names), without
         * counting its examples by show; its examples come shortest first.
         */
        fun immersionKitUrl(word: String) = "https://apiv2.immersionkit.com/search?q=${encode(word)}&show_url_in_media=true&is_get_count=false"

        /** The example in Immersion Kit's answer: the shortest with a recording and [word] in it ([wordIn]) */
        fun immersionKitExample(json: String, word: String, reading: String? = null): Example? = immersionKitExamples(json, word, reading).firstOrNull()

        /**
         * The examples in Immersion Kit's answer with a recording and [word] in them ([wordIn]),
         * shortest first. Immersion Kit finds each of the word's words on its own (ずに: ず, which
         * it takes for ぬ, and に), anywhere in the sentence: those are left out. So is the word
         * inside another of the sentence's words, as Immersion Kit splits it (ずに in あず|にゃん).
         */
        fun immersionKitExamples(json: String, word: String, reading: String? = null): List<Example> {
            val find = wordFinder(word, reading)
            return JSONObject(json).optJSONArray("examples").objects()
                .filter { it.value("sound") != null }
                .mapNotNull { e ->
                    val text = e.optString("sentence")
                    val bounds = wordBounds(e, text)
                    find(text) { bounds == null || (it.first in bounds && it.last + 1 in bounds) }?.let { immersionKitExample(e, it) }
                }
        }

        /** Where the sentence's words (word_list) start and end; null if they aren't the sentence */
        private fun wordBounds(example: JSONObject, text: String): Set<Int>? {
            val words = example.optJSONArray("word_list")?.let { a -> List(a.length()) { a.optString(it) } } ?: return null
            if (words.joinToString("") != text) return null
            return words.runningFold(0) { at, w -> at + w.length }.toSet()
        }

        /**
         * [example], one of Immersion Kit's, as an example of the word that's at [word] in it. The
         * show's name comes from where its files are (…/media/anime/My%20Neighbor%20Totoro/media/…),
         * else from its title (my_neighbor_totoro) and its category from its id (anime_…). Its
         * audio and image only if they're addresses: a file's name alone can't be downloaded.
         */
        private fun immersionKitExample(example: JSONObject, word: IntRange): Example {
            val text = example.getString("sentence")
            val sound = address(example.value("sound"))
            val path = sound?.let { runCatching { URI(it).rawPath.split('/') }.getOrNull() }.orEmpty()
            // media/{category}/{show}/media/{file}
            val at = path.indexOf("media").takeIf { it >= 0 && path.getOrNull(it + 3) == "media" }
            val category = at?.let { decode(path[it + 1]) } ?: example.optString("id").substringBefore('_', "").ifEmpty { null }
            val show = at?.let { decode(path[it + 2]) }
                ?: example.optString("title").split('_').joinToString(" ") { it.replaceFirstChar(Char::uppercaseChar) }.trim()
            val credit = "Immersion Kit · " + Html.escape(show) + (category?.let { " (${Html.escape(it)})" } ?: "")
            return Example(
                IMMERSION_KIT, text, word, example.optString("sentence_with_furigana"),
                example.optString("translation"), sound, address(example.value("image")), credit,
                "hiroi_immersionkit_" + example.optString("id").replace(Regex("[^A-Za-z0-9_-]"), "_"),
            )
        }

        /** [url] if it's an address that can be downloaded */
        private fun address(url: String?): String? = url?.takeIf { it.startsWith("https://") || it.startsWith("http://") }

        /**
         * Where [word] is in [text] first: as it's written, inflected (食べた for 食べる) or in the
         * other kana; or as its [reading] (ある for 有る), if that's more than one kana. Null if
         * it isn't, as in a sentence with only some of the word's characters (ずに: 静かに).
         */
        fun wordIn(text: String, word: String, reading: String? = null): IntRange? = wordFinder(word, reading)(text) { true }

        /** [wordIn] for [word] and [reading], for many sentences: the first place that [fits] */
        private fun wordFinder(word: String, reading: String?): (String, (IntRange) -> Boolean) -> IntRange? {
            if (word.isEmpty()) return { _, _ -> null }
            val words = listOfNotNull(word, reading?.takeIf { it.length > 1 && it != word })
            val matcher = WordMatcher(words.associateWith { }, WordMatcher.Options(kanaMinLen = 1))
            return { text, fits -> text.indices.firstNotNullOfOrNull { i -> matcher.matchAt(text, i)?.let { it.start until it.end }?.takeIf(fits) } }
        }

        private fun JSONArray?.objects(): List<JSONObject> = if (this == null) emptyList() else List(length()) { optJSONObject(it) }.filterNotNull()

        private fun encode(text: String) = URLEncoder.encode(text, "UTF-8")

        private fun decode(text: String) = URLDecoder.decode(text.replace("+", "%2B"), "UTF-8")
    }
}
