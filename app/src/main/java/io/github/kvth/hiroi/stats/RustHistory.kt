package io.github.kvth.hiroi.stats

import android.content.Context
import io.github.kvth.hiroi.HiroiNative
import io.github.kvth.hiroi.RustCore
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.CopyOnWriteArrayList

/**
 * The words looked up and the cards added (files/lookups.tsv), and the comments written on words
 * (files/comments.json), which the Rust core keeps (rust/crates/hiroi-android/src/stores.rs);
 * lookups record them there. Blocking calls: call them off the main thread where it matters.
 */
object RustHistory {
    /** Called after each lookup or card recorded, and after the history is cleared, on the thread that did it */
    val listeners = CopyOnWriteArrayList<() -> Unit>()

    private fun run(context: Context, kind: String, args: Any = ""): String? {
        RustCore.start(context)
        return HiroiNative.storeRun(kind, args.toString())
    }

    private fun period(o: JSONObject) = PeriodStats(o.getInt("lookups"), o.getInt("words"), o.getInt("cards"))

    /** Lookups, words and cards on the [days] days up to today (today included); all of them for null */
    fun period(context: Context, days: Int?): PeriodStats = period(JSONObject(run(context, "period", days ?: "")!!))

    /** Every word, most looked up first, then the one looked up last */
    fun words(context: Context): List<WordStats> {
        val a = JSONArray(run(context, "words"))
        return List(a.length()) { i ->
            a.getJSONObject(i).let { o -> WordStats(o.getString("word"), o.getString("reading"), o.getInt("lookups"), o.getLong("first"), o.getLong("last"), o.getInt("cards")) }
        }
    }

    /** The words looked up at least [min] times that no card was added for */
    fun lookedUpAtLeast(context: Context, min: Int): Set<String> =
        JSONArray(run(context, "lookedUpAtLeast", min)).let { a -> (0 until a.length()).mapTo(HashSet()) { a.getString(it) } }

    /** Forgets every lookup and card */
    fun clear(context: Context) {
        run(context, "clear")
    }

    /** The history's file: every lookup and card */
    fun text(context: Context): String = run(context, "text").orEmpty()

    /** The lookups and cards of [text] (a [text]) added to these; how many were new */
    fun merge(context: Context, text: String): Int = run(context, "merge", text)!!.toInt()

    /** Every comment, as their file keeps them */
    fun comments(context: Context): String = run(context, "comments").orEmpty()

    /** The comments of [json] (a [comments]) added, a word's there replacing the one here; how many were new or changed */
    fun mergeComments(context: Context, json: String): Int = run(context, "mergeComments", json)!!.toInt()

    /** What a settings file has: its comments ([comments]'s JSON, if it has them) and lookups ([text]'s) */
    class Summary(val comments: Int, val lookups: Int, val words: Int, val cards: Int)

    fun summary(context: Context, comments: String?, lookups: String): Summary =
        JSONObject(run(context, "summary", JSONObject().put("comments", comments ?: JSONObject.NULL).put("lookups", lookups))!!).let { o ->
            Summary(o.getInt("comments"), o.getInt("lookups"), o.getInt("words"), o.getInt("cards"))
        }
}
