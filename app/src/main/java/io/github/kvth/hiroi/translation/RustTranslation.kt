package io.github.kvth.hiroi.translation

import android.content.Context
import io.github.kvth.hiroi.HiroiNative
import io.github.kvth.hiroi.RustCore
import org.json.JSONArray
import org.json.JSONObject

/**
 * What the Rust core works out for translating (rust/crates/hiroi-android/src/translation.rs): the
 * online services over the app's HTTP, Firefox's models' list and the pairs a translation takes,
 * LFM2's steps, prompt and cleaning, and the Translate page's direction. The engines on the phone
 * (slimt, llama.cpp) stay the app's own ([Slimt], [Llm]).
 */
object RustTranslation {
    private fun run(kind: String, args: JSONObject): String = HiroiNative.translationRun(kind, args.toString())

    /**
     * What [kind] asks over the network, its JSON; the reason it failed as a [TranslationException].
     * Blocks: call it off the main thread.
     */
    private fun ask(context: Context, kind: String, args: JSONObject): String {
        RustCore.start(context)
        return try {
            HiroiNative.translationAsk(kind, args.toString())
        } catch (e: RuntimeException) {
            throw TranslationException(e.message ?: e.javaClass.simpleName, e)
        }
    }

    private fun service(service: TranslationService) = JSONObject().put("type", service.type).put("url", service.url).put("key", service.key)

    /** The Firefox models [source] → [target] takes, through English where neither is: their language pairs */
    fun pairs(source: String, target: String): List<Pair<String, String>> {
        val a = JSONArray(run("pairs", JSONObject().put("source", source).put("target", target)))
        return List(a.length()) { a.getJSONArray(it).let { p -> p.getString(0) to p.getString(1) } }
    }

    /** A step of a translation with LFM2: by LFM2, or by Firefox's models */
    class Step(val lfm2: Boolean, val from: String, val to: String)

    /** LFM2's steps from [source] to [target]; null if LFM2 can't take part (neither is Japanese) */
    fun lfm2Steps(source: String, target: String): List<Step>? {
        val answer = run("lfm2Steps", JSONObject().put("source", source).put("target", target))
        val a = JSONArray("[$answer]").optJSONArray(0) ?: return null
        return List(a.length()) { a.getJSONObject(it).let { s -> Step(s.getBoolean("lfm2"), s.getString("from"), s.getString("to")) } }
    }

    /** LFM2's model in the APK's assets, its answer's most tokens, and its prompt for [target] */
    class Lfm2(val asset: String, val maxTokens: Int, val prompt: String)

    fun lfm2(target: String): Lfm2 = JSONObject(run("lfm2", JSONObject().put("target", target))).let { o ->
        Lfm2(o.getString("asset"), o.getInt("maxTokens"), o.getString("prompt"))
    }

    /**
     * The threads to run LFM2 with: one per fast core, at most 4, from the cores' [capacity] (the
     * scheduler's measure) and highest clock rates ([maxKhz]), each empty where Linux doesn't say
     */
    fun lfm2Threads(capacity: List<Long>, maxKhz: List<Long>, cores: Int): Int =
        run("lfm2Threads", JSONObject().put("capacity", JSONArray(capacity)).put("maxKhz", JSONArray(maxKhz)).put("cores", cores)).trim().toInt()

    /** LFM2's [answer] as a translation: what it adds around one taken away */
    fun lfm2Clean(answer: String): String = JSONArray("[" + run("lfm2Clean", JSONObject().put("text", answer)) + "]").getString(0)

    /** The language the Translate page's [text] is in: Japanese, or [other] */
    fun direction(text: String, other: String): String = JSONArray("[" + run("direction", JSONObject().put("text", text).put("other", other)) + "]").getString(0)

    /** [text] translated by the online [service] from [source] into [target] */
    fun translate(context: Context, service: TranslationService, text: String, target: String, source: String): String {
        val args = JSONObject().put("service", service(service)).put("text", text).put("target", target).put("source", source)
        return JSONArray("[" + ask(context, "translate", args) + "]").getString(0)
    }

    /** Each of [texts] by [service] (DeepL's in one request, with the [context] they're in and the [formality]) */
    fun translateAll(context: Context, service: TranslationService, texts: List<String>, target: String, source: String, around: String?, formality: String): List<String> {
        val args = JSONObject().put("service", service(service)).put("texts", JSONArray(texts)).put("target", target).put("source", source)
            .put("context", around ?: JSONObject.NULL).put("formality", formality)
        val a = JSONArray(ask(context, "translateAll", args))
        return List(a.length()) { a.getString(it) }
    }

    /** How many characters DeepL's [key] translated this month, of how many */
    class DeepLUsage(val used: Long, val limit: Long)

    fun deeplUsage(context: Context, key: String): DeepLUsage =
        JSONObject(ask(context, "deeplUsage", JSONObject().put("key", key))).let { DeepLUsage(it.getLong("used"), it.getLong("limit")) }

    /** A Firefox model's file: what it is ("model", "lex", "vocab"…), its name, where and its SHA-256 */
    class ModelFile(val type: String, val name: String, val url: String, val sha256: String)

    class Model(val version: String, val files: List<ModelFile>)

    /** The models of [pairs] from Mozilla's list (Remote Settings), each pair's newest the phone takes */
    fun firefoxModels(context: Context, pairs: List<Pair<String, String>>): Map<Pair<String, String>, Model> {
        val args = JSONObject().put("pairs", JSONArray(pairs.map { JSONArray().put(it.first).put(it.second) }))
        val a = JSONArray(ask(context, "firefoxModels", args))
        return List(a.length()) { a.getJSONObject(it) }.associate { o ->
            val files = o.getJSONArray("files").let { f ->
                List(f.length()) { i -> f.getJSONObject(i).let { ModelFile(it.getString("type"), it.getString("name"), it.getString("url"), it.getString("sha256")) } }
            }
            (o.getString("from") to o.getString("to")) to Model(o.getString("version"), files)
        }
    }
}
