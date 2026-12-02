package io.github.kvth.hiroi.settings

/**
 * The searches made on the search page that found something, the latest first, for the list it
 * shows while nothing is typed. All profiles share it, and it isn't part of the settings file.
 */
class SearchHistory(private val prefs: KeyValueStore) {

    /** [query] as it was searched (in kana if typed in romaji), [word] and [reading] its first result's */
    data class Entry(val query: String, val word: String = "", val reading: String = "")

    fun list(): List<Entry> = prefs.getString(KEY_LIST, null)?.split('\n')?.mapNotNull { line ->
        val parts = line.split('\t')
        parts[0].takeIf { it.isNotEmpty() }?.let { Entry(it, parts.getOrElse(1) { "" }, parts.getOrElse(2) { "" }) }
    } ?: emptyList()

    /** Puts [entry] first, instead of an older one for its query and the one for [replacing] (a query it was typed on from) */
    fun add(entry: Entry, replacing: String? = null) {
        val new = Entry(clean(entry.query), clean(entry.word), clean(entry.reading))
        if (new.query.isEmpty()) return
        save(listOf(new) + list().filter { it.query != new.query && it.query != replacing })
    }

    /** Forgets the search for [query] */
    fun remove(query: String) = save(list().filter { it.query != query })

    /** Forgets every search */
    fun clear() = prefs.edit().remove(KEY_LIST).apply()

    private fun save(entries: List<Entry>) =
        prefs.edit().putString(KEY_LIST, entries.take(MAX).joinToString("\n") { "${it.query}\t${it.word}\t${it.reading}" }).apply()

    private fun clean(text: String) = text.replace(Regex("[\t\r\n]+"), " ").trim()

    companion object {
        /** The settings file it's kept in */
        const val PREFS = "search_history"

        /** How many searches it keeps */
        const val MAX = 100

        private const val KEY_LIST = "list"
    }
}
