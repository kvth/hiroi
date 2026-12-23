package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.settings.KeyValueStore
import io.github.kvth.hiroi.share.ShareTarget
import io.github.kvth.hiroi.translation.TargetLanguage
import org.json.JSONArray

/**
 * The share targets, as the phone's (its "share" settings, so a backup's come along): links that
 * open in the browser with the text in them (DeepL, ChatGPT, Jisho…). The phone's targets that
 * send text to an Android app have no meaning here and are left out of the menu, but kept.
 */
object ShareTargets {
    const val PREFS = "share"
    private const val KEY = "targets"

    fun load(prefs: KeyValueStore = Desktop.preferences(PREFS)): List<ShareTarget> =
        prefs.getString(KEY, null)
            ?.let { runCatching { JSONArray(it).let { a -> List(a.length()) { i -> ShareTarget.fromJson(a.getJSONObject(i)) } } }.getOrNull() }
            ?: ShareTarget.DEFAULTS

    fun save(targets: List<ShareTarget>, prefs: KeyValueStore = Desktop.preferences(PREFS)) {
        prefs.edit().putString(KEY, JSONArray(targets.map { it.toJson() }).toString()).apply()
    }

    /** The targets that work here: links */
    fun usable(prefs: KeyValueStore = Desktop.preferences(PREFS)): List<ShareTarget> = load(prefs).filter { it.type == "url" && it.url.isNotBlank() }

    /** [target]'s link for [text], the translation language's code and name in it */
    fun link(target: ShareTarget, text: String): String {
        val code = Desktop.translation().target
        return target.link(text, code, TargetLanguage.of(code).name)
    }

    fun send(target: ShareTarget, text: String) = ResultsView.openInBrowser(link(target, text))
}
