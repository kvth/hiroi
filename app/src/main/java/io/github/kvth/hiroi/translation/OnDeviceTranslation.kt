package io.github.kvth.hiroi.translation

import android.content.Context
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * Translation on the phone with Firefox's models ([FirefoxModels]), run by slimt ([Slimt]): once
 * downloaded from Mozilla (Japanese → English about 70 MB, each other language about 40 MB more,
 * through English), translating needs no network. Everything here blocks; call it off the main
 * thread.
 */
object OnDeviceTranslation {
    private const val DIRECTORY = "firefox-models"
    private const val VERSION = "version"

    /** The language pairs' models open, the last used last, kept for the next sentence: loading them takes a moment. */
    private val open = LinkedHashMap<Pair<String, String>, Long>()
    private var service = 0L

    private fun root(context: Context) = File(context.applicationContext.noBackupFilesDir, DIRECTORY)

    private fun directory(context: Context, pair: Pair<String, String>) = File(root(context), "${pair.first}-${pair.second}")

    private fun installed(context: Context, pair: Pair<String, String>) = File(directory(context, pair), VERSION).isFile

    /** Whether [source] (Japanese by default) → [target] works without downloading. */
    fun isReady(context: Context, target: String, source: String = TargetLanguage.JAPANESE): Boolean =
        FirefoxModels.pairs(source, target).all { installed(context, it) }

    /** Downloads the models [source] → [target] needs, if they aren't there yet. */
    @Synchronized
    fun download(context: Context, target: String, source: String = TargetLanguage.JAPANESE) {
        val missing = FirefoxModels.pairs(source, target).filterNot { installed(context, it) }
        if (missing.isEmpty()) return
        deleteMlKitModels(context)
        val response = try {
            Http.DEFAULT.request(FirefoxModels.RECORDS_URL, emptyMap(), null)
        } catch (e: IOException) {
            throw TranslationException(e.message ?: e.javaClass.simpleName, e)
        }
        if (response.code != 200) throw TranslationException("Mozilla's list of models: HTTP ${response.code}")
        val models = try {
            FirefoxModels.models(response.body)
        } catch (e: org.json.JSONException) {
            throw TranslationException("Mozilla's list of models: ${e.message}", e)
        }
        for (pair in missing) {
            val model = models[pair] ?: throw TranslationException("Firefox can't translate ${pair.first} into ${pair.second}")
            install(model, directory(context, pair))
        }
    }

    /** [model]'s files into [directory], named by their type, each checked against its SHA-256; [VERSION] last, as the mark it's all there. */
    private fun install(model: FirefoxModels.Model, directory: File) {
        val part = File(directory.path + ".part")
        part.deleteRecursively()
        part.mkdirs()
        try {
            for (file in model.files) {
                val digest = MessageDigest.getInstance("SHA-256")
                val connection = URL(file.url).openConnection() as HttpURLConnection
                try {
                    connection.connectTimeout = 10000
                    connection.readTimeout = 30000
                    connection.setRequestProperty("User-Agent", "Hiroi")
                    if (connection.responseCode != 200) throw TranslationException("${file.name}: HTTP ${connection.responseCode}")
                    connection.inputStream.use { input ->
                        File(part, file.type).outputStream().use { output ->
                            val buffer = ByteArray(1 shl 16)
                            while (true) {
                                val n = input.read(buffer)
                                if (n < 0) break
                                digest.update(buffer, 0, n)
                                output.write(buffer, 0, n)
                            }
                        }
                    }
                } catch (e: IOException) {
                    throw TranslationException("${file.name}: ${e.message ?: e.javaClass.simpleName}", e)
                } finally {
                    connection.disconnect()
                }
                if (digest.digest().joinToString("") { "%02x".format(it) } != file.sha256) throw TranslationException("${file.name} came damaged")
            }
            File(part, VERSION).writeText(model.version)
            directory.deleteRecursively()
            if (!part.renameTo(directory)) throw TranslationException("Couldn't save the model")
        } finally {
            part.deleteRecursively()
        }
    }

    /**
     * [text] from [source] in [target]; downloads the models first if needed (unless not
     * [allowDownload]).
     */
    fun translate(context: Context, text: String, target: String, allowDownload: Boolean = true, source: String = TargetLanguage.JAPANESE): String =
        translateAll(context, listOf(text), target, allowDownload, source).single()

    /** Each of [texts] from [source] in [target], in one go, as [translate] does it. */
    fun translateAll(context: Context, texts: List<String>, target: String, allowDownload: Boolean = true, source: String = TargetLanguage.JAPANESE): List<String> {
        if (!isReady(context, target, source)) {
            if (!allowDownload) throw TranslationException("The on-device model isn't downloaded")
            download(context, target, source)
        }
        return synchronized(this) {
            val models = FirefoxModels.pairs(source, target).map { load(context, it) }
            try {
                if (service == 0L) service = Slimt.newService()
                Slimt.translate(service, models[0], models.getOrElse(1) { 0L }, texts.map { it.toByteArray() }.toTypedArray())
                    .map { String(it).trim() }
            } catch (e: RuntimeException) {
                throw TranslationException(e.message ?: e.javaClass.simpleName, e)
            }
        }
    }

    /** [pair]'s model, opened now if it isn't; all but the two used last are closed. */
    private fun load(context: Context, pair: Pair<String, String>): Long {
        open.remove(pair)?.let { model ->
            open[pair] = model
            return model
        }
        val directory = directory(context, pair)
        fun path(type: String) = File(directory, type).takeIf { it.isFile }?.path
        val modelPath = path("model") ?: throw TranslationException("The on-device model isn't downloaded")
        val vocabulary = path("vocab") ?: path("srcvocab") ?: throw TranslationException("The on-device model has no vocabulary")
        val shortlist = path("lex") ?: throw TranslationException("The on-device model has no shortlist")
        val model = try {
            Slimt.newModel(modelPath, vocabulary, path("trgvocab"), shortlist)
        } catch (e: RuntimeException) {
            throw TranslationException(e.message ?: e.javaClass.simpleName, e)
        }
        open[pair] = model
        while (open.size > 2) Slimt.freeModel(open.remove(open.keys.first())!!)
        return model
    }

    /**
     * Deletes the translation models Google's ML Kit downloaded, which Hiroi translated with
     * before (about 30 MB per language); ML Kit's other files are the handwriting pad's.
     */
    fun deleteMlKitModels(context: Context) {
        val app = context.applicationContext
        File(app.noBackupFilesDir, "com.google.mlkit.translate.models").takeIf { it.exists() }?.deleteRecursively()
        File(app.dataDir, "shared_prefs/com.google.mlkit.translate.download_manager.xml").delete()
    }

    /** Deletes the downloaded models. */
    fun deleteModels(context: Context) {
        synchronized(this) {
            open.values.forEach(Slimt::freeModel)
            open.clear()
            root(context).deleteRecursively()
        }
    }
}
