package io.github.kvth.hiroi.translation

import org.json.JSONObject

/**
 * Firefox's translation models, which Hiroi translates with on the phone (Slimt in the app): one
 * for each language to or from English, taken as Firefox takes them, from Mozilla's Remote
 * Settings list of their files ([RECORDS_URL]).
 */
object FirefoxModels {
    const val RECORDS_URL = "https://firefox.settings.services.mozilla.com/v1/buckets/main/collections/translations-models/records"
    private const val ATTACHMENTS_URL = "https://firefox-settings-attachments.cdn.mozilla.net/"

    /** The language Firefox translates through: Japanese → English → German */
    const val PIVOT = "en"

    /**
     * A file of a model: what it is ([type]: "model", "lex" the shortlist, "vocab", or "srcvocab"
     * and "trgvocab" where the two languages have one each), and where it is.
     */
    data class File(val type: String, val name: String, val size: Long, val sha256: String, val location: String) {
        val url get() = ATTACHMENTS_URL + location
    }

    /** The model translating [from] into [to], in Firefox's codes ([code]) */
    data class Model(val from: String, val to: String, val version: String, val files: List<File>) {
        val size get() = files.sumOf { it.size }

        fun file(type: String) = files.firstOrNull { it.type == type }

        /** A model, a shortlist, and one vocabulary or both */
        val complete get() = file("model") != null && file("lex") != null && (file("vocab") != null || (file("srcvocab") != null && file("trgvocab") != null))
    }

    /** Firefox's code for one of Hiroi's languages ([TargetLanguage]): Chinese is simplified Chinese. */
    fun code(language: String) = if (language == "zh") "zh-Hans" else language

    /**
     * The language pairs [source] → [target] goes through, in Firefox's codes: one where either
     * is English, else to English and from it.
     */
    fun pairs(source: String, target: String): List<Pair<String, String>> {
        val from = code(source)
        val to = code(target)
        return if (from == PIVOT || to == PIVOT) listOf(from to to) else listOf(from to PIVOT, PIVOT to to)
    }

    /**
     * The model for each language pair in [records] (Remote Settings' answer) that desktop
     * Firefox's release would take: the newest complete one of the files meant for it. Firefox
     * for Android has smaller models for some pairs (Japanese → English), translating a little
     * worse.
     */
    fun models(records: String): Map<Pair<String, String>, Model> {
        val list = JSONObject(records).getJSONArray("data")
        val versions = HashMap<Triple<String, String, String>, MutableList<File>>()
        for (i in 0 until list.length()) {
            val record = list.getJSONObject(i)
            if (!forDesktop(record.optString("filter_expression"))) continue
            val version = record.optString("version")
            if (parse(version) == null) continue
            val attachment = record.optJSONObject("attachment") ?: continue
            val file = File(
                record.getString("fileType"),
                record.getString("name"),
                attachment.getLong("size"),
                attachment.getString("hash"),
                attachment.getString("location"),
            )
            versions.getOrPut(Triple(record.getString("fromLang"), record.getString("toLang"), version)) { mutableListOf() } += file
        }
        return versions.map { (key, files) -> Model(key.first, key.second, key.third, files) }
            .filter { it.complete }
            .groupBy { it.from to it.to }
            .mapValues { (_, models) -> models.maxWith(compareBy(VERSIONS) { parse(it.version)!! }) }
    }

    /**
     * Whether desktop Firefox's release takes a file with this condition: one with none, or one
     * that's only kept from Android's release; not those for Android, or for Nightly or Beta only.
     */
    fun forDesktop(filter: String): Boolean = filter.isBlank() || filter.contains("env.appinfo.OS != 'Android'")

    /** A version's numbers (2.1 → [2, 1]); none for a test version (2.0a1) */
    private fun parse(version: String): List<Int>? =
        version.split('.').map { it.toIntOrNull() ?: return null }.takeIf { it.isNotEmpty() }

    private val VERSIONS = Comparator<List<Int>> { a, b ->
        for (i in 0 until maxOf(a.size, b.size)) {
            val difference = a.getOrElse(i) { 0 } - b.getOrElse(i) { 0 }
            if (difference != 0) return@Comparator difference
        }
        0
    }
}
