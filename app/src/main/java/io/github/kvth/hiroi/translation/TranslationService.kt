package io.github.kvth.hiroi.translation

import org.json.JSONObject

/**
 * Where translations come from: [type] is "firefox" (Firefox's models, on the phone), "lfm2"
 * (LFM2, on the phone, single sentences), "deepl" (DeepL's API, with the user's [key]),
 * "libretranslate" (a LibreTranslate server at [url], with a [key] if it wants one), "custom" (a
 * URL with {text}, {source} and {target}) or "app" (sends the text to a translation app instead
 * of showing a translation).
 */
data class TranslationService(val type: String, val url: String = "", val key: String = "") {
    fun toJson(): JSONObject = JSONObject().put("type", type).put("url", url).put("key", key)

    /** Shows its translation in Hiroi (not "app"), so it can also fill a card. */
    val inPlace get() = type != "app"

    companion object {
        val TYPES = listOf("firefox", "lfm2", "deepl", "libretranslate", "custom", "app")

        /** Hiroi translated on the phone with Google's ML Kit before, now with Firefox's models. */
        private const val MLKIT = "mlkit"

        fun fromJson(o: JSONObject) = TranslationService(o.getString("type").let { if (it == MLKIT) "firefox" else it }, o.optString("url"), o.optString("key"))
    }
}

/** A language to translate into, by its ISO 639-1 code; all are there in Firefox's models and DeepL. */
data class TargetLanguage(val code: String, val name: String) {
    companion object {
        val ALL = listOf(
            TargetLanguage("en", "English"),
            TargetLanguage("de", "Deutsch"),
            TargetLanguage("fr", "Français"),
            TargetLanguage("es", "Español"),
            TargetLanguage("it", "Italiano"),
            TargetLanguage("pt", "Português"),
            TargetLanguage("nl", "Nederlands"),
            TargetLanguage("pl", "Polski"),
            TargetLanguage("cs", "Čeština"),
            TargetLanguage("sv", "Svenska"),
            TargetLanguage("tr", "Türkçe"),
            TargetLanguage("ru", "Русский"),
            TargetLanguage("uk", "Українська"),
            TargetLanguage("id", "Bahasa Indonesia"),
            TargetLanguage("ko", "한국어"),
            TargetLanguage("zh", "中文（简体）"),
        )

        fun of(code: String) = ALL.firstOrNull { it.code == code } ?: ALL.first()

        /** The language translated from, or into on the Translate page */
        const val JAPANESE = "ja"
    }
}

/** Why a service gave no translation, to show as it is. */
class TranslationException(message: String, cause: Throwable? = null) : Exception(message, cause)
