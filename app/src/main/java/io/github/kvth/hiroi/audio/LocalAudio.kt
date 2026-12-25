package io.github.kvth.hiroi.audio

/**
 * A recording in the local audio database: its [source] (nhk16, jpod, forvo…), [speaker], what
 * the add-on shows with it ([display]: a Forvo speaker, an NHK accent…), its [file] in the
 * database and the [reading] it's for (null: any).
 */
data class LocalRecording(val source: String, val speaker: String?, val display: String?, val file: String, val reading: String? = null)

/** The local audio database's contents (Android's SQLite reads it on the phone, a fake in tests) */
interface LocalAudioStore {
    /** The recordings of [term], for one of [readings] or for any */
    fun recordings(term: String, readings: List<String>): List<LocalRecording>

    /** A recording's bytes, null if the database lacks them */
    fun data(source: String, file: String): ByteArray?

    /** How many recordings each source has */
    fun counts(): Map<String, Int>
}

/**
 * Word audio from the database of the "Local Audio Server for Yomitan" Anki add-on
 * (local-audio-yomichan), as its Android version (android.db) has it: the entries table
 * (expression, reading, source, speaker, display, file) and the android table with each file's
 * bytes (the Rust core finds a word's recordings in it through [LocalAudioStore]).
 */
object LocalAudio {
    /** The add-on's sources in its default order */
    val DEFAULT_ORDER = listOf("nhk16", "shinmeikai8", "forvo", "jpod", "jpod_alternate", "ozk5")

    /** How the add-on names each source's recordings (default_config.json); %s is a recording's display */
    private val NAMES = mapOf(
        "nhk16" to "NHK16 %s", "shinmeikai8" to "SMK8 %s", "forvo" to "Forvo (%s)",
        "jpod" to "JPod101", "jpod_alternate" to "JPod101 Alt", "ozk5" to "OZK5 %s",
    )

    /** A source's name without a recording's details: NHK16, Forvo */
    fun sourceName(source: String): String = (NAMES[source] ?: source).replace(Regex("\\s*\\(?%s\\)?"), "")

    /** [recordings] in [order] of their sources (others after, by name), each source's by its order in the database */
    fun sorted(recordings: List<LocalRecording>, order: List<String>): List<LocalRecording> =
        recordings.withIndex().sortedWith(
            compareBy<IndexedValue<LocalRecording>>({ order.indexOf(it.value.source).let { i -> if (i < 0) order.size else i } }, { it.value.source }, { it.index }),
        ).map { it.value }
}
