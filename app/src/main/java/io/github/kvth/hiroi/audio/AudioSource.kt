package io.github.kvth.hiroi.audio

import org.json.JSONObject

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
