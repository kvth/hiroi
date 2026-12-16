package io.github.kvth.hiroi.audio

import io.github.kvth.hiroi.japanese.Japanese
import org.json.JSONObject
import java.net.URI
import java.net.URLEncoder
import java.security.MessageDigest
import java.util.Locale

/**
 * Where word audio comes from, as Yomitan's audio sources (settings → Audio → Sources): [type] is
 * "jpod101", "language-pod-101" (JapanesePod101's dictionary), "jisho", "lingua-libre" and
 * "wiktionary" (recordings on Wikimedia Commons), "custom" (a URL with {term}, {reading} and
 * {language}), "custom-json" (a URL answering with a list of audio URLs), "local" (the local
 * audio database, [LocalAudio]), "text-to-speech" or "text-to-speech-reading".
 */
data class AudioSource(val type: String, val url: String = "") {
    fun toJson(): JSONObject = JSONObject().put("type", type).put("url", url)

    companion object {
        val TYPES = listOf(
            "jpod101", "language-pod-101", "jisho", "lingua-libre", "wiktionary", "local", "custom", "custom-json", "text-to-speech", "text-to-speech-reading",
        )

        fun fromJson(o: JSONObject) = AudioSource(o.getString("type"), o.optString("url"))
    }
}

/** One recording a source offers: a URL to download, or text for the phone's text-to-speech. */
data class AudioInfo(val source: AudioSource, val url: String? = null, val speak: String? = null, val name: String? = null)

/**
 * Finds and downloads word audio as Yomitan's AudioDownloader does (audio-downloader.js), source
 * by source. [fetch] gets a URL's bytes (null if it fails) and [post] posts a form to one; tests
 * replace them, and [noAudio], the SHA-256 of JapanesePod101's "no audio" clip. [local] is the
 * local audio database, if there's one, and [localOrder] the order of its sources.
 */
class WordAudio(
    private val fetch: (String) -> ByteArray?,
    private val post: (url: String, form: String) -> ByteArray? = { url, form -> httpPost(url, form) },
    private val noAudio: String = JPOD101_NO_AUDIO,
    private val local: () -> LocalAudioStore? = { null },
    private val localOrder: () -> List<String> = { LocalAudio.DEFAULT_ORDER },
) {

    /** What [source] offers for a word; empty if it has nothing (or failed to say). */
    fun infos(source: AudioSource, term: String, reading: String): List<AudioInfo> = runCatching {
        when (source.type) {
            "jpod101" -> listOf(AudioInfo(source, url = jpod101Url(term, reading)))
            "language-pod-101" -> languagePod101(term, reading).map { AudioInfo(source, url = it) }
            "jisho" -> jishoUrl(term, reading)?.let { listOf(AudioInfo(source, url = it)) }.orEmpty()
            "lingua-libre" -> commons(source, "intitle:/-$term.wav/i incategory:\"Lingua_Libre_pronunciation-jpn\"") { title, user ->
                linguaLibreName(title, user, term)
            }
            "wiktionary" -> commons(source, "intitle:/ja(-[a-zA-Z]{2})?-$term[0123456789]*.ogg/i") { title, user -> wiktionaryName(title, user, term) }
            "custom" -> listOf(AudioInfo(source, url = customUrl(source.url, term, reading)))
            "custom-json" -> customJson(source, fetch(customUrl(source.url, term, reading))?.let { String(it) } ?: return@runCatching emptyList())
            "local" -> local()?.let { store ->
                LocalAudio.sorted(store.recordings(term, LocalAudio.readings(reading)), localOrder())
                    .map { AudioInfo(source, url = LocalAudio.url(it), name = LocalAudio.name(it)) }
            }.orEmpty()
            "text-to-speech" -> listOf(AudioInfo(source, speak = term))
            "text-to-speech-reading" -> listOf(AudioInfo(source, speak = reading.ifEmpty { term }))
            else -> emptyList()
        }
    }.getOrDefault(emptyList())

    /** The recording at [info], or null if there's none (JapanesePod101's "no audio" clip counts as none). */
    fun download(info: AudioInfo): ByteArray? {
        val url = info.url ?: return null
        // A recording in the local audio database is read from it
        LocalAudio.parse(url)?.let { (source, file) -> return runCatching { local()?.data(source, file) }.getOrNull()?.takeIf { it.isNotEmpty() } }
        val bytes = fetch(url)?.takeIf { it.isNotEmpty() } ?: return null
        return bytes.takeIf { info.source.type != "jpod101" || sha256(it) != noAudio }
    }

    /**
     * The first recording the [sources] have, in their order, as Yomitan's audio button plays it;
     * text-to-speech counts only if [speech] is allowed. Null if none has one. [download] gets a
     * recording's bytes, by default with [download].
     */
    fun first(
        sources: List<AudioSource>,
        term: String,
        reading: String,
        speech: Boolean = true,
        download: (AudioInfo) -> ByteArray? = ::download,
    ): Found? {
        for (source in sources) {
            for (info in infos(source, term, reading)) {
                if (info.speak != null) {
                    if (speech) return Found(info, null)
                    continue
                }
                download(info)?.let { return Found(info, it) }
            }
        }
        return null
    }

    /** A recording that's there: its bytes, or for text-to-speech none. */
    class Found(val info: AudioInfo, val bytes: ByteArray?)

    companion object {
        /** The SHA-256 of JapanesePod101's "the audio for this clip is currently not available" clip */
        const val JPOD101_NO_AUDIO = "ae6398b5a27bc8c0a771df6c907ade794be15518174773c58c7c7ddd17098906"

        /** JapanesePod101's audio for a word; a word written in kana alone goes by its reading only. */
        fun jpod101Url(term: String, reading: String): String {
            val kanaOnly = reading == term && Japanese.isKanaOnly(term)
            val params = listOfNotNull(
                ("kanji" to term).takeIf { !kanaOnly && term.isNotEmpty() },
                ("kana" to reading).takeIf { reading.isNotEmpty() },
            )
            return "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?" +
                params.joinToString("&") { (k, v) -> "$k=${URLEncoder.encode(v, "UTF-8")}" }
        }

        /** A custom source's URL with {term}, {reading} and {language} filled in (other {…} stay). */
        fun customUrl(template: String, term: String, reading: String): String =
            Regex("\\{([^}]*)\\}").replace(template) { m ->
                when (m.groupValues[1]) {
                    "term" -> term
                    "reading" -> reading
                    "language" -> "ja"
                    else -> m.value
                }
            }

        /** A custom JSON source's answer: {"type": "audioSourceList", "audioSources": [{"url", "name"?}]}. */
        fun customJson(source: AudioSource, json: String): List<AudioInfo> {
            val list = JSONObject(json)
            require(list.optString("type") == "audioSourceList") { "Not an audio source list" }
            val sources = list.getJSONArray("audioSources")
            return List(sources.length()) { sources.getJSONObject(it) }.map { item ->
                AudioInfo(source, url = item.getString("url"), name = item.optString("name").takeIf { it.isNotEmpty() })
            }
        }

        /** JapanesePod101's dictionary, which LanguagePod101 asks for a word (a form posted to it) */
        const val LANGUAGEPOD101_DICTIONARY = "https://www.japanesepod101.com/learningcenter/reference/dictionary_post"

        /** The form LanguagePod101 posts: an exact search for [term] */
        fun languagePod101Form(term: String): String =
            listOf("post" to "dictionary_reference", "match_type" to "exact", "search_query" to term, "vulgar" to "true")
                .joinToString("&") { (k, v) -> "$k=${URLEncoder.encode(v, "UTF-8")}" }

        /**
         * The recordings in JapanesePod101's dictionary answer: in each row (class dc-result-row),
         * its first <audio>'s <source>, if the row's kana (dc-vocab_kana) are [reading]; a word
         * written in kana alone takes every row.
         */
        fun languagePod101Audio(html: String, term: String, reading: String, pageUrl: String): List<String> {
            val starts = CLASS.findAll(html).filter { "dc-result-row" in it.groupValues[1].split(WHITESPACE) }.map { it.range.first }.toList()
            return starts.mapIndexedNotNull { i, start ->
                val row = html.substring(start, starts.getOrElse(i + 1) { html.length })
                val audio = row.indexOf("<audio").takeIf { it >= 0 } ?: return@mapIndexedNotNull null
                val src = SOURCE.find(row, audio)?.groupValues?.get(1) ?: return@mapIndexedNotNull null
                val kana = KANA.find(row)?.groupValues?.get(1)?.takeIf { it.isNotEmpty() } ?: return@mapIndexedNotNull null
                if (reading != term && reading != kana) return@mapIndexedNotNull null
                URI(pageUrl).resolve(src.replace("&amp;", "&")).toString()
            }.distinct()
        }

        /** Wikimedia Commons' API, as Yomitan asks it */
        private const val COMMONS_API = "https://commons.wikimedia.org/w/api.php?action=query&format=json"

        /** The file titles a Commons search found */
        fun commonsTitles(json: String): List<String> {
            val search = JSONObject(json).getJSONObject("query").getJSONArray("search")
            return List(search.length()) { search.getJSONObject(it).getString("title") }
        }

        /** Each file's address and who uploaded it, by title, from Commons' imageinfo */
        fun commonsFiles(json: String): Map<String, Pair<String, String>> {
            val pages = JSONObject(json).getJSONObject("query").getJSONObject("pages")
            return pages.keySet().mapNotNull { key ->
                val page = pages.getJSONObject(key)
                val info = page.optJSONArray("imageinfo")?.optJSONObject(0) ?: return@mapNotNull null
                page.getString("title") to (info.getString("url") to info.getString("user"))
            }.toMap()
        }

        /** A Lingua Libre recording of [term] is File:LL-Q…(jpn)-{who recorded it}-{term}.wav, and named by who that is */
        fun linguaLibreName(title: String, user: String, term: String): String? =
            user.takeIf { Regex("^File:LL-Q\\d+\\s+\\(jpn\\)-${Regex.escape(user)}-${Regex.escape(term)}\\.wav$", RegexOption.IGNORE_CASE).matches(title) }

        /**
         * A Wiktionary recording of [term] is File:ja-{term}.ogg (a number may follow), or with a
         * region, ja-JP-{term}.ogg; named by who recorded it, after the region's name if there's one.
         */
        fun wiktionaryName(title: String, user: String, term: String): String? {
            if (!Regex("^File:ja(-\\w\\w)?-${Regex.escape(term)}\\d*\\.ogg$", RegexOption.IGNORE_CASE).matches(title)) return null
            val region = Regex("^File:ja-(\\w\\w)-${Regex.escape(term)}", RegexOption.IGNORE_CASE).find(title)?.groupValues?.get(1)?.uppercase()
                ?: return user
            val name = runCatching { Locale.Builder().setRegion(region).build().getDisplayCountry(Locale.ENGLISH) }.getOrNull()
            return "(${name?.takeIf { it.isNotEmpty() } ?: region}) $user"
        }

        private val CLASS = Regex("""\bclass\s*=\s*["']([^"']*)["']""")
        private val WHITESPACE = Regex("\\s+")
        private val SOURCE = Regex("""<source[^>]*\bsrc\s*=\s*["']([^"']+)["']""")
        private val KANA = Regex("""\bclass\s*=\s*["'](?:[^"']*\s)?dc-vocab_kana(?:\s[^"']*)?["'][^>]*>([^<]*)<""")

        /** Jisho's word page lists its recording as <audio id="audio_{term}:{reading}"><source src="…">. */
        fun jishoAudio(html: String, term: String, reading: String, pageUrl: String): String? {
            val start = html.indexOf("id=\"audio_$term:$reading\"").takeIf { it >= 0 } ?: return null
            val end = html.indexOf("</audio>", start).takeIf { it >= 0 } ?: return null
            val src = Regex("<source[^>]*\\bsrc=\"([^\"]+)\"").find(html.substring(start, end))?.groupValues?.get(1) ?: return null
            return URI(pageUrl).resolve(src.replace("&amp;", "&")).toString()
        }

        /** Downloads [url] (up to 10 MB); null if it fails. */
        fun httpFetch(url: String): ByteArray? = request(url, null).body

        /** Posts [form] (application/x-www-form-urlencoded) to [url], and downloads the answer as [httpFetch] does */
        fun httpPost(url: String, form: String): ByteArray? = request(url, form).body

        /** Downloads [url] as [httpFetch] does, with why it failed */
        fun httpGet(url: String): HttpAnswer = request(url, null)

        private fun request(url: String, form: String?): HttpAnswer = try {
            val connection = java.net.URL(url).openConnection() as java.net.HttpURLConnection
            connection.connectTimeout = 5000
            connection.readTimeout = 10000
            // Wikimedia asks for a User-Agent that says what the app is and where to find it
            connection.setRequestProperty("User-Agent", "Hiroi (https://github.com/kvth/hiroi)")
            if (form != null) {
                connection.requestMethod = "POST"
                connection.doOutput = true
                connection.setRequestProperty("Content-Type", "application/x-www-form-urlencoded")
                connection.outputStream.use { it.write(form.toByteArray()) }
            }
            try {
                val code = connection.responseCode
                if (code !in 200..299) HttpAnswer(code, null, connection.getHeaderField("Retry-After")?.trim()?.toIntOrNull())
                else HttpAnswer(code, connection.inputStream.use { input -> input.readNBytesCompat(10 * 1024 * 1024) }, null)
            } finally {
                connection.disconnect()
            }
        } catch (e: Exception) {
            HttpAnswer(0, null, null)
        }

        private fun java.io.InputStream.readNBytesCompat(limit: Int): ByteArray {
            val out = java.io.ByteArrayOutputStream()
            val buffer = ByteArray(16 * 1024)
            while (out.size() < limit) {
                val n = read(buffer)
                if (n < 0) break
                out.write(buffer, 0, n)
            }
            return out.toByteArray()
        }

        private fun sha256(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
    }

    private fun languagePod101(term: String, reading: String): List<String> {
        val html = post(LANGUAGEPOD101_DICTIONARY, languagePod101Form(term))?.let { String(it) } ?: return emptyList()
        return languagePod101Audio(html, term, reading, LANGUAGEPOD101_DICTIONARY)
    }

    /**
     * The recordings a Commons [search] finds (up to 10, as Yomitan's), in its order, that [name]
     * names from their title and who uploaded them; it says null to those that aren't the word's.
     * Yomitan asks for each file's address on its own; one request asks for all of them here.
     */
    private fun commons(source: AudioSource, search: String, name: (title: String, user: String) -> String?): List<AudioInfo> {
        val titles = fetch("$COMMONS_API&list=search&srnamespace=6&srsearch=${encode(search)}")?.let { commonsTitles(String(it)) }.orEmpty()
        if (titles.isEmpty()) return emptyList()
        val files = fetch("$COMMONS_API&prop=imageinfo&iiprop=${encode("user|url")}&titles=${encode(titles.joinToString("|"))}")
            ?.let { commonsFiles(String(it)) }.orEmpty()
        return titles.mapNotNull { title ->
            val (url, user) = files[title] ?: return@mapNotNull null
            name(title, user)?.let { AudioInfo(source, url = url, name = it) }
        }
    }

    private fun encode(text: String) = URLEncoder.encode(text, "UTF-8")

    private fun jishoUrl(term: String, reading: String): String? {
        val page = "https://jisho.org/search/${URLEncoder.encode(term, "UTF-8").replace("+", "%20")}"
        val html = fetch(page)?.let { String(it) } ?: return null
        return jishoAudio(html, term, reading, page)
    }
}

/**
 * A server's answer: its status [code] (0: none, as when there's no network or it took too long),
 * the [body] if it's a success, and how many seconds it asked to wait before asking again
 * ([retryAfter], its Retry-After) if it said.
 */
class HttpAnswer(val code: Int, val body: ByteArray?, val retryAfter: Int?)
