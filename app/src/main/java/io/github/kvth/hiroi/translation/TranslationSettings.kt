package io.github.kvth.hiroi.translation

import io.github.kvth.hiroi.settings.KeyValueStore
import org.json.JSONArray

/** What translation uses. Kept out of backups: the services may have API keys. */
class TranslationSettings(private val prefs: KeyValueStore) {

    /** Tried in this order until one has a translation; by default Firefox's models on the phone. */
    var services: List<TranslationService>
        get() = prefs.getString("services", null)
            ?.let { runCatching { JSONArray(it).let { a -> List(a.length()) { i -> TranslationService.fromJson(a.getJSONObject(i)) } } }.getOrNull() }
            ?: listOf(TranslationService("firefox"))
        set(value) = prefs.edit().putString("services", JSONArray(value.map { it.toJson() }).toString()).apply()

    /** The language to translate into, as an ISO 639-1 code: in the background, by gestures and for cards too */
    var target: String
        get() = TargetLanguage.of(prefs.getString("target", "en") ?: "en").code
        set(value) = prefs.edit().putString("target", value).apply()

    /**
     * The other languages translations are offered in, each with a button of its own beside
     * [target]'s: German unless chosen otherwise. In [TargetLanguage.ALL]'s order, without [target].
     */
    var moreTargets: List<String>
        get() {
            val chosen = prefs.getStringSet("more_targets", null)
            val target = target
            return TargetLanguage.ALL.map { it.code }.filter { it != target && (chosen?.contains(it) ?: (it == "de")) }
        }
        set(value) = prefs.edit().putStringSet("more_targets", value.toSet()).apply()

    /** Every language translated into: [target] first, then [moreTargets] */
    val targets: List<String> get() = listOf(target) + moreTargets

    /** Translate what the panel shows right away, without a tap (never by sending it to an app) */
    var auto: Boolean
        get() = prefs.getBoolean("auto", false)
        set(value) = prefs.edit().putBoolean("auto", value).apply()

    /**
     * Translate every box with LFM2 in the background as soon as the overlay opens, one after
     * another, and show its translation instead of Firefox's models' wherever it's there: on by
     * default, where LFM2 runs.
     */
    var background: Boolean
        get() = prefs.getBoolean("background_lfm2", true)
        set(value) = prefs.edit().putBoolean("background_lfm2", value).apply()

    /**
     * How formal DeepL's translation is, where the language has a difference ([FORMALITIES]):
     * Japanese (です・ます or not), German, French and others; DeepL's own choice by default.
     */
    var formality: String
        get() = prefs.getString("formality", null)?.takeIf { it in FORMALITIES } ?: FORMALITY_DEFAULT
        set(value) = prefs.edit().putString("formality", value).apply()

    /** The Translate page's other language, translated into from Japanese and from into Japanese; the panel's by default */
    var pageLanguage: String
        get() = TargetLanguage.of(prefs.getString("page_language", null) ?: target).code
        set(value) = prefs.edit().putString("page_language", value).apply()

    /** The Translate page shows every service's translation, not only the first one's */
    var compare: Boolean
        get() = prefs.getBoolean("compare", false)
        set(value) = prefs.edit().putBoolean("compare", value).apply()

    /** The translation app chosen for "app": the intent action it takes, and its activity (Android's flattened component name) */
    var appComponent: Pair<String, String>?
        get() {
            val action = prefs.getString("app_action", null) ?: return null
            val component = prefs.getString("app_component", null) ?: return null
            return action to component
        }
        set(value) = prefs.edit().apply {
            if (value == null) remove("app_action").remove("app_component")
            else putString("app_action", value.first).putString("app_component", value.second)
        }.apply()

    companion object {
        const val PREFS = "translation"

        const val FORMALITY_DEFAULT = "default"
        const val FORMALITY_MORE = "more"
        const val FORMALITY_LESS = "less"
        val FORMALITIES = listOf(FORMALITY_DEFAULT, FORMALITY_MORE, FORMALITY_LESS)
    }
}
