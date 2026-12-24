package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.settings.SettingsBackup
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.FilterInputStream
import java.io.IOException
import java.io.InputStream
import java.io.InputStreamReader
import java.io.OutputStream
import java.util.UUID
import java.util.concurrent.Callable
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.Future
import java.util.zip.Deflater
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/**
 * The imported Yomitan dictionaries: each in a file of its own ([DictionaryFile]) in [folder], and
 * their list in [list], a JSON file, with their order (their priority: the first comes first) and
 * switches. The list is kept in memory, so a lookup only opens the files of the dictionaries it
 * needs; each change writes the file anew. [rasterSize] tells a PNG's, JPEG's… width and height
 * (null if it can't), for the images some dictionaries come with.
 *
 * Each settings profile ([io.github.kvth.hiroi.settings.Profiles]) has its own order and
 * switches, as in Yomitan: [profileInUse] is the one in use. Profile 0's are the list's own; the
 * others' are kept beside it, by the dictionaries' ids ([Layout]).
 */
class DictionaryDb(
    private val folder: File,
    private val list: File,
    private val profileInUse: () -> Int = { 0 },
    private val rasterSize: (ByteArray) -> Pair<Int, Int>?,
) : DictionaryStore {

    // ---- The list ------------------------------------------------------------------------------

    /**
     * A dictionary in the list; [file] is its file's name in [folder], [position] its place (1
     * the first). [styles] is its styles.css, [summary] its index.json (with its update links).
     */
    private class Entry(val info: DictionaryInfo, val position: Int, val file: String, val styles: String?, val summary: String?) {
        fun with(info: DictionaryInfo = this.info, position: Int = this.position) = Entry(info, position, file, styles, summary)
    }

    /** A profile's order of the dictionaries (their ids; those it leaves out go after them, in the list's order) and those it has off */
    private class Layout(val order: List<Long>, val off: Set<Long>)

    /** The list as stored: the dictionaries in profile 0's order with its switches, and the other profiles' [Layout]s by id */
    private class Stored(val entries: List<Entry>, val layouts: Map<Int, Layout>)

    @Volatile
    private var cached: Stored? = null

    private fun stored(): Stored = cached ?: synchronized(this) {
        cached ?: load().also { cached = it }
    }

    /** [entries] and what they're of: the list and the profile */
    @Volatile
    private var arranged: Triple<Stored, Int, List<Entry>>? = null

    /** The dictionaries in the order of profile [id] (the one in use), with its switches */
    private fun entries(id: Int = profileInUse()): List<Entry> {
        val stored = stored()
        val layout = stored.layouts[id] ?: return stored.entries
        arranged?.let { (of, profile, entries) -> if (of === stored && profile == id) return entries }
        return arrange(stored.entries, layout).also { arranged = Triple(stored, id, it) }
    }

    private fun arrange(entries: List<Entry>, layout: Layout): List<Entry> {
        val place = layout.order.withIndex().associate { (i, id) -> id to i }
        return entries.sortedBy { place[it.info.id] ?: (layout.order.size + it.position) }
            .mapIndexed { i, e -> e.with(e.info.copy(enabled = e.info.id !in layout.off), i + 1) }
    }

    /** Whether files no dictionary has (left by an import that didn't finish) were deleted, as they are on first use */
    private var tidied = false

    private fun load(): Stored {
        val stored = if (list.isFile) parseList(list.readText()) else Stored(emptyList(), emptyMap())
        val entries = stored.entries
        if (!tidied) {
            tidied = true
            // A dictionary's file and its suffix search keys ("x.hd.rev"); not what imports leave
            // behind ("x.hd.importing", files they sort in).
            val known = entries.flatMapTo(HashSet()) { listOf(it.file, it.file + ".rev") }
            folder.listFiles()?.filter { it.name !in known }?.forEach { it.delete() }
        }
        return stored
    }

    /**
     * Changes the list with [change], which gets the dictionaries in profile 0's order to put
     * them as they're to be, and the other profiles' layouts; then writes it ([save]).
     */
    private fun update(layouts: (MutableMap<Int, Layout>) -> Unit = {}, change: (MutableList<Entry>) -> Unit = {}) = synchronized(this) {
        val stored = stored()
        val entries = stored.entries.toMutableList().also(change)
            .mapIndexed { i, e -> if (e.position == i + 1) e else e.with(position = i + 1) }
        val ids = entries.mapTo(HashSet()) { it.info.id }
        // Those of dictionaries that are gone are left out, as ids are used again.
        val changed = stored.layouts.toMutableMap().also(layouts)
            .mapValues { (_, l) -> Layout(l.order.filter { it in ids }, l.off.filterTo(HashSet()) { it in ids }) }
        val next = Stored(entries, changed)
        save(list, next)
        cached = next
    }

    /**
     * Changes the order and switches of the profile in use with [change], which gets the
     * dictionaries in its order with its switches to put them as they're to be.
     */
    private fun rearrange(id: Int = profileInUse(), change: (MutableList<Entry>) -> Unit) = synchronized(this) {
        // Profile 0's order and switches are the list's own.
        if (id == 0) return@synchronized update(change = change)
        val entries = entries(id).toMutableList().also(change)
        update(layouts = { it[id] = layout(entries) })
    }

    private fun layout(entries: List<Entry>) = Layout(entries.map { it.info.id }, entries.filter { !it.info.enabled }.mapTo(HashSet()) { it.info.id })

    /** Gives profile [to] the order and switches of profile [from] (a new profile copied from it). */
    fun copyProfile(from: Int, to: Int) = synchronized(this) {
        if (to == 0) return@synchronized
        val stored = stored()
        val source = stored.layouts[from]?.let { arrange(stored.entries, it) } ?: stored.entries
        update(layouts = { it[to] = layout(source) })
    }

    /** Forgets profile [id]'s order and switches (it was removed). Profile 0's are the list's own and stay. */
    fun removeProfile(id: Int) = update(layouts = { it.remove(id) })

    /** [change]d entry [id], if it's there */
    private fun updateEntry(id: Long, change: (Entry) -> Entry) = update { entries ->
        val i = entries.indexOfFirst { it.info.id == id }
        if (i >= 0) entries[i] = change(entries[i])
    }

    /** The dictionaries in the order of [profile] (the one in use), with its switches */
    fun dictionaries(profile: Int = profileInUse()): List<DictionaryInfo> = entries(profile).map { it.info }

    fun hasDictionaries(): Boolean = entries().isNotEmpty()

    /** The dictionaries lookups use, in their order: those turned on. */
    fun enabledDictionaries(): List<DictionaryInfo> = dictionaries().filter { it.enabled }

    /** Each dictionary's styles.css by title, for showing its definitions as Yomitan does. */
    fun styles(): Map<String, String> = entries().mapNotNull { e -> e.styles?.let { e.info.title to it } }.toMap()

    /** What dictionary [id]'s file says about it, with the counts Yomitan's details show; null if it's gone. */
    fun facts(id: Long): DictionaryFacts? {
        val entry = entries().firstOrNull { it.info.id == id } ?: return null
        return runCatching { file(entry).facts() }.getOrNull()
    }

    /** Dictionary [id]'s index.json as stored (with its update links), if it was stored. */
    fun summary(id: Long): String? = entries().firstOrNull { it.info.id == id }?.summary

    /** [summaries] and the list they're of */
    @Volatile
    private var summaries: Pair<List<Entry>, Map<String, DictionarySummary>>? = null

    /** What each dictionary's tag in the results says about it, by title; read from their index.json once per change to the list */
    fun summaries(): Map<String, DictionarySummary> {
        val entries = entries()
        summaries?.let { (of, map) -> if (of === entries) return map }
        return entries.associate { e ->
            val index = e.summary?.let { runCatching { JSONObject(it) }.getOrNull() }
            fun text(key: String) = index?.optString(key).orEmpty()
            e.info.title to DictionarySummary(e.info.title, e.info.revision, text("author"), text("description"), text("url"), e.info.terms, e.info.kanji, e.info.frequencies)
        }.also { summaries = entries to it }
    }

    /**
     * Turns dictionary [id] on or off, as Yomitan's switch per dictionary: one that's off stays
     * installed but is left out of lookups, frequency sorting and Anki's per-dictionary markers.
     */
    fun setEnabled(id: Long, enabled: Boolean) = rearrange { entries ->
        val i = entries.indexOfFirst { it.info.id == id }
        if (i >= 0) entries[i] = entries[i].with(entries[i].info.copy(enabled = enabled))
    }

    /**
     * Moves dictionary [id] up ([by] < 0) or down in the order, which is their priority as in
     * Yomitan: results show the definitions and frequencies of dictionaries higher up first.
     */
    fun move(id: Long, by: Int) {
        val from = dictionaries().indexOfFirst { it.id == id }
        if (from >= 0) moveTo(id, from + by)
    }

    /** Moves dictionary [id] to place [to] in the order (0 the first), as Yomitan's "Move to…"; one past either end goes to it. */
    fun moveTo(id: Long, to: Int) {
        val order = dictionaries().map { it.id }.toMutableList()
        val from = order.indexOf(id)
        if (from < 0) return
        val place = to.coerceIn(order.indices)
        if (place == from) return
        order.add(place, order.removeAt(from))
        setOrder(order)
    }

    /** Puts the dictionaries in [order] (their ids); any it leaves out go after them. */
    private fun setOrder(order: List<Long>) = rearrange { entries ->
        entries.sortBy { e -> order.indexOf(e.info.id).let { if (it < 0) order.size else it } }
    }

    /**
     * Puts the dictionaries [states] names first, in its order and switched on or off as it
     * says; the others keep their order after them, in [profile]'s order (the one in use).
     * Returns the titles that aren't installed.
     */
    fun applyOrder(states: List<SettingsBackup.DictionaryState>, profile: Int = profileInUse()): List<String> {
        val installed = dictionaries(profile)
        val byTitle = installed.associateBy { it.title }
        val listed = states.mapNotNull { state -> byTitle[state.title]?.let { it to state.enabled } }
        val order = listed.map { it.first.id }.distinct() + installed.map { it.id }.filter { id -> listed.none { it.first.id == id } }
        val switches = listed.associate { (info, enabled) -> info.id to enabled }
        rearrange(profile) { entries ->
            entries.sortBy { order.indexOf(it.info.id) }
            entries.replaceAll { e -> switches[e.info.id]?.let { e.with(e.info.copy(enabled = it)) } ?: e }
        }
        return states.map { it.title }.filter { it !in byTitle }
    }

    /**
     * Adds the dictionary in file [name] (in [folder]) to the end of the list, with what the file
     * says about it: last in every profile's order, and on or off in all of them.
     */
    private fun register(facts: DictionaryFacts, name: String, enabled: Boolean = true): DictionaryInfo {
        lateinit var info: DictionaryInfo
        val id = (stored().entries.maxOfOrNull { it.info.id } ?: 0) + 1
        update(
            layouts = { layouts -> if (!enabled) layouts.replaceAll { _, l -> Layout(l.order, l.off + id) } },
        ) { entries ->
            require(entries.none { it.info.title == facts.title }) { "\"${facts.title}\" is already imported" }
            info = DictionaryInfo(id, facts.title, facts.revision, facts.terms, facts.meta, facts.kanji, facts.frequencies, facts.frequencyMode, enabled, facts.images, facts.forms)
            entries += Entry(info, entries.size + 1, name, facts.styles, facts.index)
        }
        return dictionaries().first { it.id == id }
    }

    /** A name for a new dictionary file; while it's written, it has ".importing" after it. */
    private fun newFile(): String {
        folder.mkdirs()
        return UUID.randomUUID().toString() + ".hd"
    }

    private fun writing(name: String) = File(folder, "$name.importing")

    private fun finishWriting(name: String) {
        if (!writing(name).renameTo(File(folder, name))) throw IOException("Couldn't move $name into place")
    }

    // ---- Lookups -----------------------------------------------------------------------------

    /** The dictionary files opened so far, by name; they stay open. */
    private val files = ConcurrentHashMap<String, DictionaryFile>()

    private fun file(entry: Entry): DictionaryFile = files.computeIfAbsent(entry.file) { DictionaryFile.open(File(folder, it)) }

    /** The dictionaries lookups search: those turned on */
    private fun searchable(): List<Entry> = entries().filter { it.info.enabled }

    /** The term dictionaries lookups search: those turned on, and of them only [scope]'s titles if there is one */
    private fun termDictionaries(scope: Set<String>? = null): List<Entry> =
        searchable().filter { it.info.terms > 0 && (scope == null || it.info.title in scope) }

    private fun byTitle(title: String): Entry? = entries().firstOrNull { it.info.title == title }

    /**
     * Runs [query] on each of [entries] and gives their rows in the dictionaries' order. A
     * dictionary removed meanwhile (its file closed) gives none. One after the other: with the
     * files' filters, a dictionary without the forms looked up takes microseconds.
     */
    private fun <T> each(entries: List<Entry>, query: (Entry, DictionaryFile) -> List<T>): List<T> =
        entries.flatMap { entry ->
            try {
                query(entry, file(entry))
            } catch (e: IllegalStateException) {
                emptyList()
            }
        }

    override fun findTerms(forms: Collection<String>): List<TermEntry> = findTerms(forms, termDictionaries())

    private fun findTerms(forms: Collection<String>, entries: List<Entry>): List<TermEntry> {
        if (forms.isEmpty()) return emptyList()
        return each(entries) { e, f -> f.findTerms(forms, e.info.title, e.position) }
    }

    override fun dictionariesWithForms(): Set<String> = searchable().filter { (it.info.forms ?: 0) > 0 }.mapTo(HashSet()) { it.info.title }

    override fun unnumberedDictionaries(): Set<String> = unnumberedDictionaries(termDictionaries())

    override fun termDictionaryTitles(): List<String> = termDictionaries().map { it.info.title }

    private fun unnumberedDictionaries(entries: List<Entry>): Set<String> =
        each(entries) { e, f -> if (f.numbered) emptyList() else listOf(e.info.title) }.toHashSet()

    override fun withGlossaries(entries: List<TermEntry>): List<TermEntry> {
        val missing = entries.filter { it.glossary.isEmpty() }
        if (missing.isEmpty()) return entries
        val loaded = HashMap<Pair<String, Long>, String>()
        for ((title, rows) in missing.groupBy { it.dictionary }) {
            val entry = byTitle(title) ?: continue
            val glossaries = try {
                file(entry).glossaries(rows.map { it.id })
            } catch (e: IllegalStateException) {
                continue
            }
            for ((id, glossary) in glossaries) loaded[title to id] = glossary
        }
        // One whose dictionary was removed meanwhile shows no definitions.
        return entries.map { e -> if (e.glossary.isNotEmpty()) e else e.copy(glossary = loaded[e.dictionary to e.id] ?: "[]") }
    }

    override fun findTermsBySequence(dictionary: String, sequences: Collection<Long>): List<TermEntry> {
        if (sequences.isEmpty()) return emptyList()
        val entry = byTitle(dictionary) ?: return emptyList()
        return each(listOf(entry)) { e, f -> f.findTermsBySequence(sequences, e.info.title, e.position) }
    }

    /** Suffix search's keys are made on its first use, in each dictionary ([DictionaryFile.buildReverseKeys]). */
    override fun findTermsByAffix(affix: String, suffix: Boolean, limit: Int): List<TermEntry> = findTermsByAffix(affix, suffix, limit, termDictionaries())

    private fun findTermsByAffix(affix: String, suffix: Boolean, limit: Int, entries: List<Entry>): List<TermEntry> {
        if (affix.isEmpty()) return emptyList()
        if (suffix) synchronized(writing) { for (entry in entries) file(entry).buildReverseKeys() }
        return each(entries) { e, f -> f.findTermsByAffix(affix, suffix, limit, e.info.title, e.position) }
            .sortedBy { it.second }.take(limit).map { it.first }
            .sortedBy { it.expression.length }
    }

    /** A pattern without text at its start but with some at its end looks at suffix search's keys, made on its first use */
    override fun findTermsMatching(wildcard: Wildcard, limit: Int): List<TermEntry> = findTermsMatching(wildcard, limit, termDictionaries())

    private fun findTermsMatching(wildcard: Wildcard, limit: Int, entries: List<Entry>): List<TermEntry> {
        if (wildcard.literal.isEmpty()) return emptyList()
        if (needsSuffixKeys(wildcard)) synchronized(writing) { for (entry in entries) file(entry).buildReverseKeys() }
        return each(entries) { e, f -> f.findTermsMatching(wildcard, limit, e.info.title, e.position) }
            .sortedBy { it.second }.take(limit).map { it.first }
            .sortedBy { it.expression.length }
    }

    /** Whether [wildcard] is searched by suffix search's keys */
    fun needsSuffixKeys(wildcard: Wildcard): Boolean = wildcard.prefix.isEmpty() && wildcard.suffix.isNotEmpty()

    override fun findKeys(affix: String, suffix: Boolean, limit: Int, accepts: (String) -> Boolean): List<String> =
        findKeys(affix, suffix, limit, accepts, termDictionaries())

    private fun findKeys(affix: String, suffix: Boolean, limit: Int, accepts: (String) -> Boolean, entries: List<Entry>): List<String> {
        if (affix.isEmpty()) return emptyList()
        return each(entries) { _, f -> f.findKeys(affix, suffix, limit, accepts) }.distinct()
    }

    override fun findTermsByMeaning(query: String, limit: Int): List<Pair<TermEntry, Int>> = findTermsByMeaning(query, limit, termDictionaries())

    private fun findTermsByMeaning(query: String, limit: Int, entries: List<Entry>): List<Pair<TermEntry, Int>> {
        val words = Meanings.words(query)
        if (words.isEmpty()) return emptyList()
        return each(entries) { e, f -> f.findTermsByMeaning(words, true, limit, e.info.title, e.position) }
            .sortedBy { it.second }.take(limit)
    }

    override fun meaningWordCounts(words: Collection<String>): Map<String, Int> = meaningWordCounts(words, termDictionaries())

    private fun meaningWordCounts(words: Collection<String>, entries: List<Entry>): Map<String, Int> {
        val out = HashMap<String, Int>()
        for ((word, count) in each(entries) { _, f -> if (f.hasMeanings()) words.map { it to f.meaningWordCount(it) } else emptyList() }) {
            if (count > 0) out.merge(word, count, Int::plus)
        }
        return out
    }

    override fun existingForms(forms: Collection<String>): Set<String> = existingForms(forms, termDictionaries())

    private fun existingForms(forms: Collection<String>, entries: List<Entry>): Set<String> =
        each(entries) { _, f -> forms.filter(f::hasForm) }.toSet()

    /**
     * The dictionaries as lookups see them with only the term dictionaries [titles] of those
     * turned on searched (the search page's choice of dictionaries): the words and definitions
     * are theirs, found up to each search's limit among them alone. The frequencies, pitch
     * accents and kanji stay those of all the dictionaries turned on.
     */
    fun scoped(titles: Set<String>): DictionaryStore = Scoped(titles)

    private inner class Scoped(private val titles: Set<String>) : DictionaryStore by this@DictionaryDb {
        private fun terms() = termDictionaries(titles)

        override fun findTerms(forms: Collection<String>) = findTerms(forms, terms())

        override fun dictionariesWithForms() = this@DictionaryDb.dictionariesWithForms().filterTo(HashSet()) { it in titles }

        override fun unnumberedDictionaries() = unnumberedDictionaries(terms())

        override fun termDictionaryTitles() = terms().map { it.info.title }

        override fun findTermsBySequence(dictionary: String, sequences: Collection<Long>) =
            if (dictionary in titles) this@DictionaryDb.findTermsBySequence(dictionary, sequences) else emptyList()

        override fun findTermsByAffix(affix: String, suffix: Boolean, limit: Int) = findTermsByAffix(affix, suffix, limit, terms())

        override fun findKeys(affix: String, suffix: Boolean, limit: Int, accepts: (String) -> Boolean) = findKeys(affix, suffix, limit, accepts, terms())

        override fun findTermsMatching(wildcard: Wildcard, limit: Int) = findTermsMatching(wildcard, limit, terms())

        override fun findTermsByMeaning(query: String, limit: Int) = findTermsByMeaning(query, limit, terms())

        override fun meaningWordCounts(words: Collection<String>) = meaningWordCounts(words, terms())

        override fun existingForms(forms: Collection<String>) = existingForms(forms, terms())
    }

    /** Each dictionary's tab by its language ([ResultTabs.forLanguage]), by file: it doesn't change */
    private val languageTabCache = ConcurrentHashMap<String, String>()

    /** Each term dictionary's tab by the language of its definitions ([ResultTabs.forLanguage]), by title: those turned on, or all */
    fun languageTabs(enabledOnly: Boolean = true): Map<String, String> =
        (if (enabledOnly) searchable() else entries()).filter { it.info.terms > 0 }.associate { e ->
            e.info.title to languageTabCache.getOrPut(e.file) {
                runCatching { file(e).let { ResultTabs.forLanguage(it.targetLanguage(), it.hasMeanings(), e.info.title) } }.getOrDefault(ResultTabs.JAPANESE)
            }
        }

    /** Each dictionary's kind as detected ([DictionaryKind.detect]), by file: it doesn't change */
    private val kindCache = ConcurrentHashMap<String, DictionaryKind>()

    /** Each term dictionary's kind as detected ([DictionaryKind.detect]), by title: those turned on, or all */
    fun detectedKinds(enabledOnly: Boolean = true): Map<String, DictionaryKind> =
        (if (enabledOnly) searchable() else entries()).filter { it.info.terms > 0 }.associate { e ->
            e.info.title to kindCache.getOrPut(e.file) {
                runCatching { file(e).let { DictionaryKind.detect(e.info.title, it.description(), it.nameShare()) } }.getOrDefault(DictionaryKind.WORDS)
            }
        }

    /** Whether dictionary [id] can be searched by meaning */
    fun meaningSearchAvailableFor(id: Long): Boolean = entries().firstOrNull { it.info.id == id }?.let { it.info.terms > 0 && file(it).hasMeanings() } ?: false

    /** Whether a dictionary turned on (of [scope]'s, if there is one) can be searched by meaning (English, German…) */
    fun meaningSearchAvailable(scope: Set<String>? = null): Boolean = termDictionaries(scope).any { file(it).hasMeanings() }

    /** Whether suffix search is ready (in [scope]'s dictionaries, if there is one); if not, the first one takes a while on big dictionaries. */
    fun suffixSearchReady(scope: Set<String>? = null): Boolean = termDictionaries(scope).all { file(it).hasReverseKeys() }

    override fun findTermMeta(expressions: Collection<String>): List<TermMeta> {
        if (expressions.isEmpty()) return emptyList()
        return each(searchable().filter { it.info.meta > 0 }) { e, f -> f.findTermMeta(expressions, e.info.title, e.position) }
    }

    override fun findKanji(character: String): List<KanjiEntry> =
        each(searchable().filter { it.info.kanji > 0 }) { e, f -> f.findKanji(character, e.info.title) }

    override fun findKanjiMeta(character: String): List<TermMeta> =
        each(searchable().filter { it.info.meta > 0 }) { e, f -> f.findKanjiMeta(character, e.info.title, e.position) }

    override fun findTags(dictionary: String, names: Collection<String>): List<TagInfo> {
        val entry = byTitle(dictionary) ?: return emptyList()
        return each(listOf(entry)) { e, f -> f.findTags(names, e.info.title) }
    }

    override fun findMedia(dictionary: String, path: String): DictionaryMedia? {
        val entry = byTitle(dictionary) ?: return null
        return try {
            file(entry).findMedia(path)
        } catch (e: IllegalStateException) {
            null
        }
    }

    /**
     * Whether lower values mean more common words in frequency dictionary [title] (ranks), as
     * Yomitan decides it: from the dictionary's frequencyMode, else by comparing its values for
     * common and rare words. Null if it can't tell.
     */
    fun frequencyAscending(title: String): Boolean? {
        val entry = entries().firstOrNull { it.info.title == title } ?: return null
        when (entry.info.frequencyMode) {
            "rank-based" -> return true
            "occurrence-based" -> return false
        }
        val values = file(entry).findTermMeta(MORE_COMMON + LESS_COMMON, title, 0)
            .mapNotNull { meta -> Yomitan.frequency(meta, null)?.value?.let { meta.expression to it } }
            .groupBy({ it.first }, { it.second })
        var result = 0
        for (common in MORE_COMMON.mapNotNull { values[it] }) {
            for (rare in LESS_COMMON.mapNotNull { values[it] }) {
                result += Integer.signum(common.max() - rare.min()) + Integer.signum(common.min() - rare.max())
            }
        }
        return if (result > 0) false else if (result < 0) true else null
    }

    // ---- Importing -----------------------------------------------------------------------------

    /** Held while a dictionary file is made for suffix search after its import, so it isn't exported meanwhile */
    private val writing = Any()

    /** How far a long piece of work is: a short status line, and [done] of [total]; a [total] of 0 is unknown. */
    class Progress(val text: String, val done: Long = 0, val total: Long = 0)

    /**
     * Imports a Yomitan dictionary zip into a file of its own ([write]); [onProgress] gets how
     * far it is. A failed import leaves nothing behind.
     */
    fun import(zip: File, onProgress: (Progress) -> Unit): DictionaryInfo {
        val title = ZipFile(zip).use { file ->
            val indexEntry = file.getEntry("index.json") ?: throw IllegalArgumentException("Not a Yomitan dictionary (no index.json)")
            Yomitan.parseIndex(file.getInputStream(indexEntry).use { String(it.readBytes(), Charsets.UTF_8) }).title
        }
        require(entries().none { it.info.title == title }) { "\"$title\" is already imported" }
        // Once suffix search was used, imports make its keys too.
        val reverseKeys = searchable().any { runCatching { file(it).hasReverseKeys() }.getOrDefault(false) }
        val name = newFile()
        try {
            val facts = write(zip, writing(name), reverseKeys, rasterSize, onProgress)
            if (reverseKeys) File(writing(name).path + ".rev").renameTo(File(folder, "$name.rev"))
            finishWriting(name)
            return register(facts, name)
        } catch (e: Exception) {
            for (f in listOf(writing(name), File(folder, name), File(writing(name).path + ".rev"), File(folder, "$name.rev"))) f.delete()
            throw e
        }
    }

    /**
     * Replaces dictionary [oldId] with the one in [zip] (its update): the new one takes the old
     * one's place in the order and its on/off switch, and the old one goes once the new one is
     * imported. Its title may differ (Jitendex and JMdict have their date in it), and may be the
     * same: the old one is renamed meanwhile, and gets its title back if the import fails.
     */
    fun replace(oldId: Long, zip: File, onProgress: (Progress) -> Unit): DictionaryInfo {
        val old = stored().entries.firstOrNull { it.info.id == oldId } ?: throw IllegalArgumentException("The dictionary to update is gone")
        val title = old.info.title
        fun rename(to: String) = updateEntry(oldId) { e -> e.with(e.info.copy(title = to)) }
        rename("$title (updating)")
        val info = try {
            import(zip, onProgress)
        } catch (e: Exception) {
            rename(title)
            throw e
        }
        // In each profile, where the old one was and on or off as it was
        update(layouts = { layouts ->
            layouts.replaceAll { _, l ->
                val order = l.order.filter { it != info.id }.toMutableList()
                val at = order.indexOf(oldId)
                if (at >= 0) order.add(at, info.id)
                Layout(order, if (oldId in l.off) l.off + info.id else l.off - info.id)
            }
        }) { entries ->
            val new = entries.first { it.info.id == info.id }
            entries.remove(new)
            entries.add(entries.indexOfFirst { it.info.id == oldId }.coerceAtLeast(0), new.with(new.info.copy(enabled = old.info.enabled), 0))
        }
        delete(oldId)
        return dictionaries().first { it.id == info.id }
    }

    fun delete(id: Long) {
        val name = stored().entries.firstOrNull { it.info.id == id }?.file
        update { entries -> entries.removeAll { it.info.id == id } }
        if (name != null) {
            files.remove(name)?.close()
            File(folder, name).delete()
            File(folder, "$name.rev").delete()
        }
    }

    // ---- Collections ---------------------------------------------------------------------------

    /** What importing a collection did: the dictionaries it added, and those it left out because they were already there. */
    class CollectionImport(val added: List<String>, val skipped: List<String>)

    /**
     * Writes every dictionary, in their order and with their switches, as a [HiroiCollection]:
     * their files as [DictionaryFile.writePortable] writes them, zipped. [onProgress] gets the MB
     * written and the total. Returns how many dictionaries it wrote.
     */
    fun exportCollection(out: OutputStream, onProgress: (Long, Long) -> Unit): Int = synchronized(writing) {
        val list = entries()
        val items = list.mapIndexed { i, entry -> HiroiCollection.Item(entry.info.title, HiroiCollection.path(i + 1), entry.info.enabled) }
        val total = list.sumOf { file(it).portableSize() }
        var written = 0L
        ZipOutputStream(out.buffered(BUFFER)).use { zip ->
            // Glossaries and images are deflated already; the fastest level does the rest nearly as well as the best.
            zip.setLevel(Deflater.BEST_SPEED)
            zip.putNextEntry(ZipEntry(HiroiCollection.MANIFEST))
            zip.write(HiroiCollection.manifest(items).toByteArray())
            zip.closeEntry()
            for ((entry, item) in list.zip(items)) {
                zip.putNextEntry(ZipEntry(item.path))
                file(entry).writePortable(object : OutputStream() {
                    override fun write(b: Int) = write(byteArrayOf(b.toByte()), 0, 1)
                    override fun write(b: ByteArray, off: Int, len: Int) {
                        zip.write(b, off, len)
                        written += len
                        onProgress(written shr 20, total shr 20)
                    }
                })
                zip.closeEntry()
            }
        }
        list.size
    }

    /**
     * Adds the dictionaries of a [HiroiCollection] after the ones here, with their switches;
     * those already here (by title) are left as they are. [onProgress] gets the bytes of [input]
     * read so far. A failed import leaves nothing behind.
     */
    fun importCollection(input: InputStream, onProgress: (Long) -> Unit): CollectionImport {
        val titles = entries().mapTo(HashSet()) { it.info.title }
        var items: Map<String, HiroiCollection.Item>? = null
        val added = mutableListOf<DictionaryInfo>()
        val skipped = mutableListOf<String>()
        var read = 0L
        try {
            val counted = object : FilterInputStream(input) {
                override fun read(): Int = super.read().also { if (it >= 0) onProgress(++read) }
                override fun read(b: ByteArray, off: Int, len: Int): Int = super.read(b, off, len).also { n ->
                    if (n > 0) {
                        read += n
                        onProgress(read)
                    }
                }
            }
            ZipInputStream(counted.buffered(BUFFER)).use { zip ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    if (entry.name == HiroiCollection.MANIFEST) {
                        items = HiroiCollection.items(String(zip.readBytes(), Charsets.UTF_8)).associateBy { it.path }
                        continue
                    }
                    if (entry.isDirectory || !entry.name.endsWith(HiroiCollection.EXTENSION)) continue
                    val listed = items ?: throw IllegalArgumentException("Not a Hiroi dictionary collection")
                    val name = newFile()
                    val portable = File(folder, "$name.portable")
                    try {
                        portable.outputStream().use { out -> zip.copyTo(out, BUFFER) }
                        // The keys again, which the collection leaves out
                        DictionaryFile.restore(portable, writing(name))
                        portable.delete()
                        val facts = DictionaryFile.open(writing(name)).use { it.facts() }
                        if (facts.title in titles) {
                            skipped += facts.title
                            writing(name).delete()
                        } else {
                            finishWriting(name)
                            added += register(facts, name, listed[entry.name]?.enabled ?: true)
                            titles += facts.title
                        }
                    } catch (e: Exception) {
                        portable.delete()
                        writing(name).delete()
                        throw e
                    }
                }
            }
            if (items == null) throw IllegalArgumentException("Not a Hiroi dictionary collection")
        } catch (e: Exception) {
            added.forEach { delete(it.id) }
            throw e
        }
        return CollectionImport(added.map { it.title }, skipped)
    }

    companion object {
        private val BANK = Regex("(term_bank|term_meta_bank|kanji_bank|kanji_meta_bank|tag_bank)_(\\d+)\\.json")

        // Yomitan's words for telling ranks from occurrence counts (sort-frequency-dictionary-controller.js)
        private val MORE_COMMON = listOf("来る", "言う", "出る", "入る", "方", "男", "女", "今", "何", "時")
        private val LESS_COMMON = listOf("行なう", "論じる", "過す", "行方", "人口", "猫", "犬", "滝", "理", "暁")

        private val CORES = Runtime.getRuntime().availableProcessors()

        /** Threads parsing banks while another writes them */
        private val PARSE_THREADS = (CORES - 1).coerceIn(1, 4)

        /** Rows a bank is read in at a time, and how many the glossaries' deflate dictionary is made from */
        private const val CHUNK = 2000
        private const val SAMPLE = 8000

        private const val BUFFER = 1 shl 16

        private class EnoughForSample : RuntimeException()

        /** A zip entry's size, guessed from its compressed size if the zip doesn't say */
        private fun size(entry: ZipEntry): Long = entry.size.takeIf { it > 0 } ?: (entry.compressedSize * 10)

        private fun <T> Future<T>.result(): T = try {
            get()
        } catch (e: ExecutionException) {
            throw e.cause ?: e
        }

        /** An image's size: an SVG's from its attributes, else the image's own ([rasterSize]); 100 × 100 (Yomitan's default) if it can't tell. */
        private fun imageSize(type: String, bytes: ByteArray, rasterSize: (ByteArray) -> Pair<Int, Int>?): Pair<Int, Int> =
            if (type == "image/svg+xml") DictionaryImages.svgSize(String(bytes)) ?: (100 to 100)
            else rasterSize(bytes)?.takeIf { it.first > 0 && it.second > 0 } ?: (100 to 100)

        /**
         * Writes the Yomitan dictionary in [zip] as a [DictionaryFile] at [out] (and its suffix
         * search keys if [reverseKeys]); [onProgress] gets how far it is, by the bytes of the images
         * and banks done, then (of no telling how long) the index being written. The banks are read
         * as they're read, a chunk of rows at a time: some are 50 MB of JSON, some have a million
         * rows. Several threads parse them and deflate the glossaries while this one writes, in
         * their order.
         */
        fun write(zip: File, out: File, reverseKeys: Boolean, rasterSize: (ByteArray) -> Pair<Int, Int>?, onProgress: (Progress) -> Unit): DictionaryFacts = ZipFile(zip).use { file ->
            val indexJson = file.getInputStream(file.getEntry("index.json")).use { String(it.readBytes(), Charsets.UTF_8) }
            val index = Yomitan.parseIndex(indexJson)
            val styles = file.getEntry("styles.css")?.let { entry -> file.getInputStream(entry).use { String(it.readBytes(), Charsets.UTF_8) } }
            val banks = file.entries().asSequence()
                .mapNotNull { entry -> BANK.matchEntire(entry.name)?.let { entry to it } }
                .sortedWith(compareBy({ it.second.groupValues[1] }, { it.second.groupValues[2].toInt() }))
                .map { (entry, match) -> entry to match.groupValues[1] }
                .toList()
            val images = file.entries().asSequence().filter { !it.isDirectory && DictionaryImages.mediaType(it.name) != null }.toList()
            val total = images.sumOf(::size) + banks.sumOf { size(it.first) }
            var done = 0L
            fun advance(entry: ZipEntry, step: String) {
                done += size(entry)
                onProgress(Progress("${index.title}: $step", done, total))
            }
            onProgress(Progress("${index.title}: reading entries", 0, total))
            fun reader(entry: ZipEntry) = InputStreamReader(file.getInputStream(entry), Charsets.UTF_8)
            fun json(entry: ZipEntry) = file.getInputStream(entry).use { String(it.readBytes(), Charsets.UTF_8) }

            // What every glossary block starts from, from the start of the first term bank
            val sample = ArrayList<String>()
            banks.firstOrNull { it.second == "term_bank" }?.let { (entry, _) ->
                try {
                    reader(entry).use { r ->
                        Yomitan.parseTermBank(r, index.format, CHUNK) { rows ->
                            sample += rows.map { it.glossary }
                            if (sample.size >= SAMPLE) throw EnoughForSample()
                        }
                    }
                } catch (e: EnoughForSample) {
                }
            }

            // Definitions in English, German… are indexed by their words, for searching by meaning
            val meanings = Meanings.inLatinLetters(JSONObject(indexJson).optString("targetLanguage").ifEmpty { null }, sample)
            DictionaryFile.Writer(out, DictionaryFile.trainDictionary(sample), meanings = meanings).use { writer ->
                // Images first, so the definitions can get their sizes as Yomitan stores them.
                val sizes = HashMap<String, Pair<Int, Int>>()
                for (entry in images) {
                    val bytes = file.getInputStream(entry).use { it.readBytes() }
                    val type = DictionaryImages.mediaType(entry.name)!!
                    val size = imageSize(type, bytes, rasterSize)
                    writer.media(entry.name, bytes, type, size)
                    sizes[entry.name] = size
                    advance(entry, "reading images")
                }

                /** Reads bank [entry], of [kind], on a parsing thread; what it returns writes its rows. */
                fun parse(entry: ZipEntry, kind: String): () -> Unit = when (kind) {
                    "term_bank" -> {
                        val prepared = ArrayList<DictionaryFile.PreparedTerms>()
                        reader(entry).use { r ->
                            Yomitan.parseTermBank(r, index.format, CHUNK) { rows ->
                                val withSizes = if (sizes.isEmpty()) rows else rows.map { it.copy(glossary = DictionaryImages.prepare(it.glossary, sizes::get)) }
                                prepared += writer.prepareTerms(withSizes)
                            }
                        }
                        ({ prepared.forEach(writer::terms) })
                    }
                    "term_meta_bank", "kanji_meta_bank" -> {
                        val prepared = ArrayList<DictionaryFile.PreparedMeta>()
                        reader(entry).use { r -> Yomitan.parseTermMetaBank(r, CHUNK) { rows -> prepared += writer.prepareMeta(rows, kind == "kanji_meta_bank") } }
                        ({ prepared.forEach(writer::meta) })
                    }
                    "kanji_bank" -> Yomitan.parseKanjiBank(json(entry), index.format).let { rows -> { writer.kanji(rows) } }
                    "tag_bank" -> Yomitan.parseTagBank(json(entry)).let { rows -> { writer.tags(rows) } }
                    else -> ({})
                }

                val parsers = Executors.newFixedThreadPool(PARSE_THREADS)
                try {
                    // A few banks ahead of the writer, as many as the memory allows: a bank being
                    // read takes a chunk's rows and what the rows before it became.
                    val budget = Runtime.getRuntime().maxMemory() / 3
                    val pending = ArrayDeque<Pair<Long, Future<() -> Unit>>>()
                    var next = 0
                    var parsing = 0L
                    fun parseMore() {
                        while (next < banks.size && pending.size < PARSE_THREADS * 2) {
                            val (entry, kind) = banks[next]
                            val cost = minOf(4 * size(entry), 24L shl 20)
                            if (pending.isNotEmpty() && parsing + cost > budget) return
                            parsing += cost
                            next++
                            pending += cost to parsers.submit(Callable { parse(entry, kind) })
                        }
                    }
                    parseMore()
                    var written = 0
                    while (pending.isNotEmpty()) {
                        val (cost, parsed) = pending.removeFirst()
                        parsed.result()()
                        parsing -= cost
                        parseMore()
                        advance(banks[written++].first, "reading entries")
                    }
                } finally {
                    parsers.shutdownNow()
                }
                onProgress(Progress("${index.title}: writing the index…"))
                writer.finish(DictionaryFacts(index.title, index.revision, index.frequencyMode, indexJson, styles), reverseKeys)
            }
        }

        /**
         * Writes [entries] as the list at [list]: to a file beside it first, which then takes its
         * place, so the list is either as it was or as it's to be.
         */
        private fun save(list: File, stored: Stored) {
            val temporary = File(list.path + ".new")
            FileOutputStream(temporary).use { out ->
                out.write(listJson(stored).toByteArray())
                out.fd.sync()
            }
            if (!temporary.renameTo(list)) throw IOException("Couldn't write the dictionary list")
        }

        /** The list as [DictionaryDb] keeps it: the dictionaries in their order, and the profiles' layouts */
        private fun listJson(stored: Stored): String = JSONObject()
            .put("version", 1)
            .put("profiles", JSONObject().also { profiles ->
                for ((id, layout) in stored.layouts.toSortedMap()) {
                    profiles.put(id.toString(), JSONObject().put("order", JSONArray(layout.order)).put("off", JSONArray(layout.off.sorted())))
                }
            })
            .put("dictionaries", JSONArray(stored.entries.map { e ->
                val info = e.info
                JSONObject()
                    .put("id", info.id)
                    .put("title", info.title)
                    .put("revision", info.revision)
                    .put("file", e.file)
                    .put("enabled", info.enabled)
                    .put("terms", info.terms)
                    .put("meta", info.meta)
                    .put("kanji", info.kanji)
                    .put("frequencies", info.frequencies)
                    .put("frequencyMode", info.frequencyMode ?: JSONObject.NULL)
                    .put("images", info.images)
                    .put("forms", info.forms ?: JSONObject.NULL)
                    .put("styles", e.styles ?: JSONObject.NULL)
                    .put("index", e.summary ?: JSONObject.NULL)
            }))
            .toString(1)

        private fun parseList(json: String): Stored {
            val list = JSONObject(json)
            val array = list.getJSONArray("dictionaries")
            val entries = List(array.length()) { i ->
                val o = array.getJSONObject(i)
                fun string(key: String) = if (o.isNull(key)) null else o.getString(key)
                val info = DictionaryInfo(
                    o.getLong("id"), o.getString("title"), o.optString("revision"), o.optInt("terms"), o.optInt("meta"), o.optInt("kanji"),
                    o.optInt("frequencies"), string("frequencyMode"), o.optBoolean("enabled", true), o.optInt("images"),
                    if (o.isNull("forms")) null else o.getInt("forms"),
                )
                Entry(info, i + 1, o.getString("file"), string("styles"), string("index"))
            }
            val profiles = list.optJSONObject("profiles") ?: JSONObject()
            fun ids(array: JSONArray?) = if (array == null) emptyList() else List(array.length()) { array.getLong(it) }
            val layouts = profiles.keys().asSequence().associate { key ->
                val o = profiles.getJSONObject(key)
                key.toInt() to Layout(ids(o.optJSONArray("order")), ids(o.optJSONArray("off")).toSet())
            }
            return Stored(entries, layouts)
        }
    }
}
