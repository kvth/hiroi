package io.github.kvth.hiroi.translation

import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

/** An HTTP answer: its status and body. */
class HttpResponse(val code: Int, val body: String)

/** Sends an HTTP request ([body] means POST with JSON); tests replace it. */
fun interface Http {
    fun request(url: String, headers: Map<String, String>, body: String?): HttpResponse

    companion object {
        val DEFAULT = Http { url, headers, body ->
            val connection = URL(url).openConnection() as HttpURLConnection
            try {
                connection.connectTimeout = 10000
                connection.readTimeout = 20000
                connection.setRequestProperty("User-Agent", "Hiroi")
                headers.forEach { (name, value) -> connection.setRequestProperty(name, value) }
                if (body != null) {
                    connection.requestMethod = "POST"
                    connection.doOutput = true
                    connection.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                    connection.outputStream.use { it.write(body.toByteArray()) }
                }
                val code = connection.responseCode
                val stream = if (code in 200..299) connection.inputStream else connection.errorStream
                HttpResponse(code, stream?.bufferedReader()?.use { it.readText() }.orEmpty())
            } finally {
                connection.disconnect()
            }
        }
    }
}

/** What DeepL's API Free or Pro key has used of its characters this month ([OnlineTranslation.deeplUsage]) */
class DeepLUsage(val used: Long, val limit: Long)

/**
 * The services that translate over the network: DeepL, LibreTranslate and custom URLs. Text goes
 * from [source] (Japanese, another language, or "" for the service to tell) into [target].
 */
class OnlineTranslation(private val http: Http = Http.DEFAULT) {

    /**
     * [text] in [target] by [service]; throws [TranslationException] when there's none. DeepL
     * also takes the text around it as [context] (which it doesn't count), and a [formality].
     */
    fun translate(
        service: TranslationService,
        text: String,
        target: String,
        source: String = TargetLanguage.JAPANESE,
        context: String? = null,
        formality: String = TranslationSettings.FORMALITY_DEFAULT,
    ): String = translateAll(service, listOf(text), target, source, context, formality).single().ifEmpty { throw TranslationException("Empty translation") }

    /**
     * Each of [texts] in [target], in their order (empty where the service had nothing): DeepL
     * takes them all in one request, the others one at a time. Throws [TranslationException] when
     * the service gives no answer.
     */
    fun translateAll(
        service: TranslationService,
        texts: List<String>,
        target: String,
        source: String = TargetLanguage.JAPANESE,
        context: String? = null,
        formality: String = TranslationSettings.FORMALITY_DEFAULT,
    ): List<String> = when (service.type) {
        "deepl" -> {
            if (service.key.isBlank()) throw TranslationException("No DeepL API key")
            texts.chunked(DEEPL_MAX_TEXTS).flatMap { chunk ->
                val body = send(service.type) { http.request(deeplUrl(service.key), deeplAuth(service.key), deeplBody(chunk, target, source, context, formality)) }
                answer(body) { deeplTranslations(it) }.also { if (it.size != chunk.size) throw TranslationException("DeepL sent ${it.size} translations for ${chunk.size} texts") }
            }
        }
        "libretranslate" -> texts.map { text ->
            answer(send(service.type) { http.request(libreUrl(service.url), emptyMap(), libreBody(text, target, service.key, source)) }) { JSONObject(it).getString("translatedText") }
        }
        "custom" -> texts.map { text ->
            answer(send(service.type) { http.request(customUrl(service.url, text, target, source), emptyMap(), null) }) { customTranslation(it) }
        }
        else -> throw TranslationException("Not an online service: ${service.type}")
    }.map { it.trim() }

    /** How much of its characters DeepL's [key] has used this month */
    fun deeplUsage(key: String): DeepLUsage {
        if (key.isBlank()) throw TranslationException("No DeepL API key")
        val body = send("deepl") { http.request(deeplUrl(key, "usage"), deeplAuth(key), null) }
        return answer(body) { JSONObject(it).let { o -> DeepLUsage(o.getLong("character_count"), o.getLong("character_limit")) } }
    }

    /** The answer's body to a [request], or why there's none */
    private fun send(type: String, request: () -> HttpResponse): String {
        val response = try {
            request()
        } catch (e: java.io.IOException) {
            throw TranslationException(e.message ?: e.javaClass.simpleName, e)
        }
        if (response.code !in 200..299) throw TranslationException(httpError(type, response))
        return response.body
    }

    private fun <T> answer(body: String, read: (String) -> T): T = try {
        read(body)
    } catch (e: org.json.JSONException) {
        throw TranslationException("Unexpected answer: ${body.take(200)}", e)
    }

    companion object {
        /** At most this many texts in one request to DeepL, as its API allows */
        const val DEEPL_MAX_TEXTS = 50

        /** DeepL API Free keys end in ":fx" and have their own server. */
        fun deeplUrl(key: String, endpoint: String = "translate") =
            if (key.trim().endsWith(":fx")) "https://api-free.deepl.com/v2/$endpoint" else "https://api.deepl.com/v2/$endpoint"

        private fun deeplAuth(key: String) = mapOf("Authorization" to "DeepL-Auth-Key ${key.trim()}")

        /** DeepL's codes: English and Portuguese need a variant, Chinese its script. */
        fun deeplTarget(code: String) = when (code) {
            "en" -> "EN-US"
            "pt" -> "PT-BR"
            "zh" -> "ZH-HANS"
            else -> code.uppercase()
        }

        /**
         * [texts] from [source] (none: DeepL tells the language) into [target], with the [context]
         * they're in, and the [formality] asked for: "prefer_", so languages without one don't
         * make it an error.
         */
        fun deeplBody(
            texts: List<String>,
            target: String,
            source: String = TargetLanguage.JAPANESE,
            context: String? = null,
            formality: String = TranslationSettings.FORMALITY_DEFAULT,
        ): String = JSONObject()
            .put("text", JSONArray(texts))
            .apply { if (source.isNotBlank()) put("source_lang", source.uppercase()) }
            .put("target_lang", deeplTarget(target))
            .apply { context?.trim()?.takeIf { it.isNotEmpty() }?.let { put("context", it) } }
            .apply {
                when (formality) {
                    TranslationSettings.FORMALITY_MORE -> put("formality", "prefer_more")
                    TranslationSettings.FORMALITY_LESS -> put("formality", "prefer_less")
                }
            }
            .toString()

        /** DeepL's translations, in the order of the texts sent */
        fun deeplTranslations(body: String): List<String> =
            JSONObject(body).getJSONArray("translations").let { list -> List(list.length()) { list.getJSONObject(it).getString("text") } }

        /** A server's address, or its /translate endpoint as it is. */
        fun libreUrl(url: String): String {
            val base = url.trim().trimEnd('/')
            if (base.isEmpty()) throw TranslationException("No LibreTranslate server")
            return if (base.endsWith("/translate")) base else "$base/translate"
        }

        fun libreBody(text: String, target: String, key: String, source: String = TargetLanguage.JAPANESE): String = JSONObject()
            .put("q", text)
            .put("source", libreCode(source.ifBlank { "auto" }))
            .put("target", libreCode(target))
            .put("format", "text")
            .apply { if (key.isNotBlank()) put("api_key", key.trim()) }
            .toString()

        private fun libreCode(code: String) = if (code == "zh") "zh-Hans" else code

        /** A custom URL with {text}, {source} and {target} filled in (URL-encoded); {source} is "auto" for the service to tell. */
        fun customUrl(template: String, text: String, target: String, source: String = TargetLanguage.JAPANESE): String =
            Regex("\\{(text|source|target)\\}").replace(template.trim()) { m ->
                val value = when (m.groupValues[1]) {
                    "text" -> text
                    "source" -> source.ifBlank { "auto" }
                    else -> target
                }
                URLEncoder.encode(value, "UTF-8").replace("+", "%20")
            }

        /**
         * A custom URL's answer: plain text, or JSON with the translation in "translatedText",
         * "translation", "text" or "result" (also inside a list or one level down), or Google's
         * [[["translation", "original", ...], ...]].
         */
        fun customTranslation(body: String): String {
            val trimmed = body.trim()
            if (!trimmed.startsWith("{") && !trimmed.startsWith("[") && !trimmed.startsWith("\"")) return trimmed
            return findText(JSONTokener(trimmed).nextValue()) ?: throw TranslationException("No translation in the answer: ${trimmed.take(200)}")
        }

        private val TEXT_KEYS = listOf("translatedText", "translation", "translated", "text", "result", "data", "translations")

        private fun findText(value: Any?, depth: Int = 0): String? {
            if (depth > 4) return null
            return when (value) {
                is String -> value
                is JSONObject -> TEXT_KEYS.firstNotNullOfOrNull { key -> value.opt(key)?.let { findText(it, depth + 1) } }
                is JSONArray -> {
                    // Google's answer: a list of [translation, original, ...] parts
                    val first = value.opt(0)
                    if (first is JSONArray && first.opt(0) is JSONArray) {
                        List(first.length()) { (first.opt(it) as? JSONArray)?.opt(0) as? String }.filterNotNull().joinToString("").takeIf { it.isNotEmpty() }
                    } else {
                        findText(first, depth + 1)
                    }
                }
                else -> null
            }
        }

        private fun httpError(type: String, response: HttpResponse): String {
            val detail = runCatching { JSONObject(response.body).let { it.optString("message").ifEmpty { it.optString("error") } } }.getOrNull()
                ?.takeIf { it.isNotEmpty() } ?: response.body.trim().takeUnless { it.startsWith("<") }?.take(200).orEmpty() // not an error page's HTML
            return when {
                type == "deepl" && response.code == 403 -> "DeepL refused the API key"
                type == "deepl" && response.code == 456 -> "DeepL: the month's quota is used up"
                response.code == 429 -> "Too many requests, try again later"
                else -> "HTTP ${response.code}${if (detail.isNotBlank()) ": $detail" else ""}"
            }
        }
    }
}
