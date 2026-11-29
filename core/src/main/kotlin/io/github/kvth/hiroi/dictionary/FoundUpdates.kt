package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.settings.KeyValueStore
import org.json.JSONArray
import org.json.JSONObject

/**
 * The updates the last checks found, kept until they're installed, so the dictionaries page can
 * show them after a restart, and when the last check of all dictionaries was, for the weekly one.
 * Each is kept with the revision its dictionary had when checked: once that changes (updated, or
 * imported again) or the dictionary is gone, the update isn't offered any more.
 *
 * It's kept apart from the settings (and their backup), as it names dictionaries by their id on
 * this phone.
 */
class FoundUpdates(private val prefs: KeyValueStore) {
    /** An [update] of dictionary [id], found when it was at [revision] */
    private data class Found(val id: Long, val revision: String, val update: DictionaryUpdates.Update)

    private class State(val checked: Long, val found: List<Found>)

    private fun load(): State {
        val json = prefs.getString(KEY, null)?.let { runCatching { JSONObject(it) }.getOrNull() } ?: return State(0, emptyList())
        val list = json.optJSONArray("found") ?: JSONArray()
        val found = (0 until list.length()).mapNotNull { i ->
            val o = list.optJSONObject(i) ?: return@mapNotNull null
            Found(o.optLong("id"), o.optString("revision"), DictionaryUpdates.Update(o.optString("latest"), o.optString("downloadUrl")))
        }
        return State(json.optLong("checked"), found)
    }

    private fun save(state: State) {
        val found = JSONArray(state.found.map {
            JSONObject().put("id", it.id).put("revision", it.revision).put("latest", it.update.revision).put("downloadUrl", it.update.downloadUrl)
        })
        prefs.edit().putString(KEY, JSONObject().put("checked", state.checked).put("found", found).toString()).apply()
    }

    /** When all dictionaries were last checked, in milliseconds since 1970; 0 if never */
    val checked: Long get() = load().checked

    /** Whether the weekly check is due at [now]: a week after the last check of all dictionaries, or never checked */
    fun due(now: Long): Boolean = checked.let { it == 0L || now - it !in 0 until WEEK }

    /** The updates still to install, by dictionary id, of the [installed] dictionaries, in their order */
    fun pending(installed: List<DictionaryInfo>): Map<Long, DictionaryUpdates.Update> {
        val found = load().found.associateBy { it.id }
        return installed.mapNotNull { info -> found[info.id]?.takeIf { it.revision == info.revision }?.let { info.id to it.update } }.toMap()
    }

    /**
     * Keeps what a check of [checkedDictionaries] [found], in place of what earlier checks found
     * for them; [all] if that was all of them, then [now] is the time of the last check.
     */
    fun record(checkedDictionaries: Collection<DictionaryInfo>, found: Map<DictionaryInfo, DictionaryUpdates.Update>, all: Boolean, now: Long) {
        val state = load()
        val ids = checkedDictionaries.mapTo(HashSet()) { it.id }
        val kept = state.found.filter { it.id !in ids } + found.map { (info, update) -> Found(info.id, info.revision, update) }
        save(State(if (all) now else state.checked, kept))
    }

    /** Forgets dictionary [id]'s update, once it's installed */
    fun remove(id: Long) {
        val state = load()
        save(State(state.checked, state.found.filter { it.id != id }))
    }

    companion object {
        private const val KEY = "found"
        const val WEEK = 7 * 24 * 60 * 60 * 1000L
    }
}
