package io.github.kvth.hiroi

import android.content.Context
import android.graphics.BitmapFactory
import android.util.Log
import io.github.kvth.hiroi.anki.OfflineExamples
import io.github.kvth.hiroi.audio.AndroidLocalAudio
import io.github.kvth.hiroi.settings.KeyValueStore
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.stats.RustHistory
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.TimeZone

/**
 * The Rust core's side of the app ([HiroiNative.init]): what its dictionaries, history, word
 * audio and example sentences ask of the app, answered by [AppBridge]. [start] before anything
 * else of the Rust's but OCR; it's quick, and later calls do nothing.
 */
object RustCore {
    @Volatile
    private var started = false

    fun start(context: Context) {
        if (started) return
        synchronized(this) {
            if (started) return
            val app = context.applicationContext
            HiroiNative.init(AppBridge(app), app.filesDir.path)
            started = true
        }
    }

    private const val TAG = "HiroiRust"

    /** Up to how much of a body HTTP reads unless the request says otherwise, as Kotlin's WordAudio.httpGet */
    private const val MAX_BODY = 10 * 1024 * 1024

    /** How many redirects a request that follows them by hand follows, as Kotlin's DictionaryUpdates.open */
    private const val MAX_REDIRECTS = 8

    private class AppBridge(private val app: Context) : HiroiNative.BytesBridge {
        override fun call(method: String, args: String): String? = when (method) {
            "profile" -> app.activeProfile().toString()
            "log" -> null.also { Log.d(TAG, args) }
            // The history recorded a lookup or a card, or was cleared
            "lookupsChanged" -> null.also { RustHistory.listeners.forEach { it() } }
            "examplesFile" -> OfflineExamples.installedFile(app)?.path
            // The offset from UTC in seconds at an instant (milliseconds since 1970, else now)
            "zoneOffset" -> (TimeZone.getDefault().getOffset(args.toLongOrNull() ?: System.currentTimeMillis()) / 1000).toString()
            "recordings" -> {
                val a = JSONArray(args)
                val readings = a.getJSONArray(1).let { r -> List(r.length()) { r.getString(it) } }
                val found = AndroidLocalAudio.open(app)?.recordings(a.getString(0), readings).orEmpty()
                JSONArray(found.map { JSONObject().put("source", it.source).put("speaker", it.speaker).put("display", it.display).put("file", it.file).put("reading", it.reading) }).toString()
            }
            "counts" -> JSONObject(AndroidLocalAudio.open(app)?.counts().orEmpty() as Map<*, *>).toString()
            else -> throw IllegalArgumentException("no such method: $method")
        }

        override fun bytes(method: String, args: String): ByteArray? = when (method) {
            "request" -> request(JSONObject(args))
            "data" -> JSONArray(args).let { a -> AndroidLocalAudio.open(app)?.data(a.getString(0), a.getString(1)) }
            else -> throw IllegalArgumentException("no such method: $method")
        }

        override fun send(method: String, args: String, data: ByteArray): String? = when (method) {
            "rasterSize" -> {
                val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeByteArray(data, 0, data.size, options)
                if (options.outWidth > 0) "${options.outWidth} ${options.outHeight}" else null
            }
            else -> throw IllegalArgumentException("no such method: $method")
        }
    }

    /**
     * An HTTP request (`{url, headers, body}`: a GET, or with a body a POST of JSON unless the
     * headers say otherwise): its answer as a line of JSON (`{code, headers}`; code 0 and `error`
     * if there was none) and the body after it. The connection is as the request says, else as
     * Kotlin's WordAudio.httpGet made it: `userAgent`, `connectTimeout` and `readTimeout` (ms),
     * `maxBody` (bytes, null for all of it) and `redirectsAcrossHosts` (followed by hand, also to
     * another host or protocol, as Kotlin's DictionaryUpdates.open; else HttpURLConnection's own).
     */
    private fun request(r: JSONObject): ByteArray {
        val head = JSONObject()
        val maxBody = if (!r.has("maxBody")) MAX_BODY else if (r.isNull("maxBody")) Int.MAX_VALUE else r.getInt("maxBody")
        val byHand = r.optBoolean("redirectsAcrossHosts", false)
        val body = try {
            var url = URL(r.getString("url"))
            var redirects = 0
            var answer: ByteArray? = null
            while (answer == null) {
                val connection = url.openConnection() as HttpURLConnection
                try {
                    connection.connectTimeout = r.optInt("connectTimeout", 5000)
                    connection.readTimeout = r.optInt("readTimeout", 10000)
                    connection.instanceFollowRedirects = !byHand
                    // Wikimedia asks for a User-Agent that says what the app is and where to find it
                    connection.setRequestProperty("User-Agent", r.optString("userAgent", "Hiroi (https://github.com/kvth/hiroi)"))
                    val headers = r.optJSONObject("headers") ?: JSONObject()
                    headers.keys().forEach { connection.setRequestProperty(it, headers.getString(it)) }
                    if (!r.isNull("body")) {
                        connection.requestMethod = "POST"
                        connection.doOutput = true
                        if (headers.keys().asSequence().none { it.equals("Content-Type", ignoreCase = true) }) {
                            connection.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                        }
                        connection.outputStream.use { it.write(r.getString("body").toByteArray()) }
                    }
                    val code = connection.responseCode
                    val location = connection.getHeaderField("Location")
                    if (byHand && code in 300..399 && location != null) {
                        if (++redirects > MAX_REDIRECTS) throw IOException("Too many redirects: ${r.getString("url")}")
                        url = URL(url, location)
                        continue
                    }
                    head.put("code", code)
                    head.put("headers", JSONArray(connection.headerFields.filterKeys { it != null }.flatMap { (k, values) -> values.map { JSONArray().put(k).put(it) } }))
                    val stream = if (code in 200..299) connection.inputStream else connection.errorStream
                    answer = stream?.use { it.readUpTo(maxBody) } ?: ByteArray(0)
                } finally {
                    connection.disconnect()
                }
            }
            checkNotNull(answer)
        } catch (e: Exception) {
            head.put("code", 0).put("error", e.message ?: e.javaClass.simpleName)
            ByteArray(0)
        }
        return (head.toString() + "\n").toByteArray() + body
    }

    private fun InputStream.readUpTo(limit: Int): ByteArray {
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(16 * 1024)
        while (out.size() < limit) {
            val n = read(buffer)
            if (n < 0) break
            out.write(buffer, 0, minOf(n, limit - out.size()))
        }
        return out.toByteArray()
    }
}

/**
 * A settings store ([KeyValueStore]: one of the profile's SharedPreferences) as the Rust reads it
 * (rust/crates/hiroi-android/src/adapters.rs): `[key, default]` in, the value as JSON out;
 * "apply" takes `[kind, key, value]` changes
 */
internal class StoreBridge(private val store: KeyValueStore) : HiroiNative.Bridge {
    override fun call(method: String, args: String): String? {
        val a = JSONArray(args)
        if (method == "apply") return null.also { apply(a) }
        val key = a.getString(0)
        return when (method) {
            "getString" -> store.getString(key, a.opt(1) as? String)?.let(JSONObject::quote) ?: "null"
            "getStringSet" -> store.getStringSet(key, null)?.let { JSONArray(it.toList()).toString() } ?: "null"
            "getBoolean" -> store.getBoolean(key, a.getBoolean(1)).toString()
            "getInt" -> store.getInt(key, a.getInt(1)).toString()
            else -> throw IllegalArgumentException("no such method: $method")
        }
    }

    private fun apply(changes: JSONArray) {
        val editor = store.edit()
        for (i in 0 until changes.length()) {
            val c = changes.getJSONArray(i)
            val key = c.getString(1)
            when (c.getString(0)) {
                "string" -> editor.putString(key, if (c.isNull(2)) null else c.getString(2))
                "set" -> editor.putStringSet(key, if (c.isNull(2)) null else c.getJSONArray(2).let { s -> List(s.length()) { s.getString(it) }.toSet() })
                "boolean" -> editor.putBoolean(key, c.getBoolean(2))
                "int" -> editor.putInt(key, c.getInt(2))
                "remove" -> editor.remove(key)
            }
        }
        editor.apply()
    }
}
