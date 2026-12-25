package io.github.kvth.hiroi.dictionary

import android.content.Context
import io.github.kvth.hiroi.HiroiNative
import io.github.kvth.hiroi.RustCore
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import java.io.OutputStream

/**
 * The phone's dictionaries, which the Rust core has (rust/crates/hiroi-android/src/dictionaries.rs,
 * HiroiNative's dictionary*): their files in files/dictionaries, their list in
 * files/dictionaries.json, in the order and with the switches of the profile in use. Lookups
 * read the same ones, so a change here shows in the next lookup. [get] them first.
 */
object RustDictionaries : DictionaryList {
    /** How far an import, update or collection is: [done] of [total] (0 if unknown) */
    class Progress(val text: String, val done: Long = 0, val total: Long = 0)

    /** What importing a collection did: the dictionaries it added, and those it left out because they were already here */
    class CollectionImport(val added: List<String>, val skipped: List<String>)

    /** These, the Rust core started */
    fun get(context: Context): RustDictionaries {
        RustCore.start(context)
        return this
    }

    private fun run(kind: String, args: Any = ""): String? = HiroiNative.dictionaryRun(kind, args.toString())

    private fun list(kind: String, args: Any = ""): List<DictionaryInfo> {
        val list = JSONArray(run(kind, args))
        return List(list.length()) { info(list.getJSONObject(it)) }
    }

    override fun dictionaries(): List<DictionaryInfo> = list("list")

    /** Those of profile [profile], in its order and with its switches */
    fun dictionaries(profile: Int): List<DictionaryInfo> = list("list", profile)

    /** The dictionaries lookups use, in their order: those turned on */
    fun enabledDictionaries(): List<DictionaryInfo> = list("enabled")

    fun setEnabled(id: Long, enabled: Boolean) {
        run("setEnabled", JSONArray().put(id).put(enabled))
    }

    /** Moves dictionary [id] [by] places, up for less than 0 */
    fun move(id: Long, by: Int) {
        run("move", JSONArray().put(id).put(by))
    }

    /** Moves dictionary [id] to place [to] (from 0) */
    fun moveTo(id: Long, to: Int) {
        run("moveTo", JSONArray().put(id).put(to))
    }

    /** Deletes dictionary [id] and its file */
    fun delete(id: Long) {
        run("delete", id)
    }

    /**
     * The dictionaries that can't be used, wholly or in part, by id: their files are opened if
     * they weren't yet, so it can take a moment; call it off the main thread
     */
    fun problems(): Map<Long, DictionaryProblem> = run("problems")?.let(::JSONArray)?.let { a ->
        List(a.length()) { a.getJSONObject(it) }.associate { o -> o.getLong("id") to DictionaryProblem(o.getString("kind") == "damaged", o.getString("reason")) }
    }.orEmpty()

    /** What dictionary [id]'s file says about it, with the counts Yomitan's details show; null if it's gone */
    fun facts(id: Long): DictionaryFacts? = run("facts", id)?.takeIf { it != "null" }?.let(::JSONObject)?.let { o ->
        DictionaryFacts(
            o.getString("title"), o.getString("revision"), o.stringOrNull("frequencyMode"), o.stringOrNull("index"), o.stringOrNull("styles"),
            o.optInt("terms"), o.optInt("meta"), o.optInt("kanji"), o.optInt("frequencies"), o.optInt("images"),
            o.intOrNull("forms"), o.intOrNull("kanjiMeta"), o.intOrNull("tags"),
        )
    }

    /** Dictionary [id]'s index.json as stored (with its update links), if it was stored */
    fun summary(id: Long): String? = run("summary", id)

    override fun detectedKinds(enabledOnly: Boolean): Map<String, DictionaryKind> =
        JSONObject(run("detectedKinds", enabledOnly)!!).let { o -> o.keys().asSequence().associateWith { DictionaryKind.of(o.getString(it)) ?: DictionaryKind.WORDS } }

    override fun languageTabs(enabledOnly: Boolean): Map<String, String> =
        JSONObject(run("languageTabs", enabledOnly)!!).let { o -> o.keys().asSequence().associateWith { o.getString(it) } }

    override fun frequencyAscending(title: String): Boolean? = run("frequencyAscending", title)?.toBoolean()

    /** Gives profile [to] a copy of profile [from]'s order and switches */
    fun copyProfile(from: Int, to: Int) {
        run("copyProfile", JSONArray().put(from).put(to))
    }

    /** Forgets profile [id]'s order and switches */
    fun removeProfile(id: Int) {
        run("removeProfile", id)
    }

    /**
     * Puts the dictionaries here that [states] (titles and switches) names in its order, with its
     * switches, in profile [profile], those it doesn't name after them; the titles it names that
     * aren't here.
     */
    fun applyOrder(states: List<Pair<String, Boolean>>, profile: Int): List<String> {
        val args = JSONObject().put("profile", profile).put("states", JSONArray(states.map { (title, enabled) -> JSONArray().put(title).put(enabled) }))
        return JSONArray(run("applyOrder", args)).let { a -> List(a.length()) { a.getString(it) } }
    }

    /** Imports the Yomitan dictionary in [zip], [onProgress] told how far it is. Blocks: call it off the main thread. */
    fun import(zip: File, onProgress: (Progress) -> Unit): DictionaryInfo =
        info(JSONObject(HiroiNative.dictionaryImport(zip.path, progress(onProgress))))

    /** Dictionary [oldId] replaced by its update in [zip], in its place and with its switch, as [import] */
    fun replace(oldId: Long, zip: File, onProgress: (Progress) -> Unit): DictionaryInfo =
        info(JSONObject(HiroiNative.dictionaryReplace(oldId, zip.path, progress(onProgress))))

    /** Every dictionary, in their order and with their switches, as one file written to [out]; how many. [onProgress] gets the MB written and the total. Blocks. */
    fun exportCollection(out: OutputStream, onProgress: (Long, Long) -> Unit): Int = HiroiNative.dictionaryCollection("export", object : HiroiNative.BytesBridge {
        override fun call(method: String, args: String): String? = null.also { JSONArray(args).let { a -> onProgress(a.getLong(0), a.getLong(1)) } }

        override fun bytes(method: String, args: String): ByteArray? = throw IllegalArgumentException("no such method: $method")

        override fun send(method: String, args: String, data: ByteArray): String? = null.also { out.write(data) }
    }).toInt()

    /** Adds the dictionaries of the collection [input] reads after the ones here; [onProgress] gets the bytes read. Blocks. */
    fun importCollection(input: InputStream, onProgress: (Long) -> Unit): CollectionImport {
        val result = JSONObject(HiroiNative.dictionaryCollection("import", object : HiroiNative.BytesBridge {
            override fun call(method: String, args: String): String? = null.also { onProgress(JSONArray(args).getLong(0)) }

            override fun bytes(method: String, args: String): ByteArray {
                val buffer = ByteArray(args.toInt())
                val n = input.read(buffer)
                return if (n <= 0) ByteArray(0) else buffer.copyOf(n)
            }

            override fun send(method: String, args: String, data: ByteArray): String? = throw IllegalArgumentException("no such method: $method")
        }))
        fun titles(key: String) = result.getJSONArray(key).let { a -> List(a.length()) { a.getString(it) } }
        return CollectionImport(titles("added"), titles("skipped"))
    }

    private fun progress(onProgress: (Progress) -> Unit) = HiroiNative.Bridge { _, args ->
        val a = JSONArray(args)
        onProgress(Progress(a.getString(0), a.getLong(1), a.getLong(2)))
        null
    }

    private fun JSONObject.stringOrNull(key: String): String? = if (isNull(key)) null else getString(key)

    private fun JSONObject.intOrNull(key: String): Int? = if (isNull(key)) null else getInt(key)

    private fun info(o: JSONObject) = DictionaryInfo(
        o.getLong("id"), o.getString("title"), o.getString("revision"), o.getInt("terms"), o.getInt("meta"), o.getInt("kanji"),
        o.optInt("frequencies"), o.stringOrNull("frequencyMode"), o.optBoolean("enabled", true),
        o.optInt("images"), o.intOrNull("forms"),
    )
}

/**
 * Why a dictionary can't be used: its file can't be opened (lookups leave it out), or a lookup
 * found it [damaged] (what doesn't read is left out); [reason] is the file's error
 */
data class DictionaryProblem(val damaged: Boolean, val reason: String)
