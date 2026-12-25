package io.github.kvth.hiroi.anki

import android.content.Context
import io.github.kvth.hiroi.HIROI_VERSION
import io.github.kvth.hiroi.HiroiNative
import io.github.kvth.hiroi.R
import io.github.kvth.hiroi.RustCore
import io.github.kvth.hiroi.StoreBridge
import io.github.kvth.hiroi.settings.preferences
import org.json.JSONArray
import org.json.JSONObject

/**
 * Fields filled for a test word, as a card would get them but without media, to try out markers
 * and templates: the Rust core looks the word up and fills them (rust/crates/hiroi-android/src/preview.rs),
 * Yomitan's templates running in the hidden WebView ([AnkiTemplates]).
 */
object FieldPreview {
    /** The fields filled, the word they're for, the template errors, and the media they'd need (left empty) */
    class Result(val word: String, val fields: Map<String, String>, val errors: List<String>, val media: List<String>)

    /**
     * Fills [fields] (names to values with markers) for the first word of [text] with [templates]
     * (null: Yomitan's default ones), with the settings of the profile in use; null if there's no
     * dictionary entry for it. Blocks: call it off the main thread.
     */
    fun fill(context: Context, text: String, fields: Map<String, String>, templates: String?): Result? {
        RustCore.start(context)
        val args = JSONObject()
            .put("text", text)
            .put("fields", JSONObject().apply { for ((name, value) in fields) put(name, value) })
            .put("templates", templates ?: JSONObject.NULL)
            .put("documentTitle", context.getString(R.string.app_name))
            // The word's comment, else one as an example, so {comment} shows something
            .put("commentSample", context.getString(R.string.comment_sample))
            .put("hiroiVersion", HIROI_VERSION)
        val call = HiroiNative.Bridge { method, a ->
            require(method == "templates") { "no such method: $method" }
            JSONObject(a).let { o -> JSONArray().put(AnkiTemplates.call(context, o.getString("method"), o.getJSONObject("args")) ?: JSONObject.NULL).toString() }
        }
        val answer = HiroiNative.fieldPreview(args.toString(), StoreBridge(context.preferences("dictionaries")), StoreBridge(context.preferences("anki")), call)
        val o = answer.takeIf { it != "null" }?.let(::JSONObject) ?: return null
        val filled = o.getJSONObject("fields")
        fun strings(key: String) = o.getJSONArray(key).let { a -> List(a.length()) { a.getString(it) } }
        return Result(o.getString("word"), filled.keys().asSequence().associateWithTo(LinkedHashMap()) { filled.getString(it) }, strings("errors"), strings("media"))
    }
}
