package io.github.kvth.hiroi.translation

import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * Downloads [url] into [into], checked against its [sha256]; [name] says which file in a
 * [TranslationException]. [into] is left out where it couldn't be downloaded whole.
 */
internal fun downloadModelFile(url: String, sha256: String, into: File, name: String) {
    val digest = MessageDigest.getInstance("SHA-256")
    try {
        // Hugging Face sends its files from another server, which HttpURLConnection follows
        val connection = URL(url).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = 10000
            connection.readTimeout = 30000
            connection.setRequestProperty("User-Agent", "Hiroi")
            if (connection.responseCode != 200) throw TranslationException("$name: HTTP ${connection.responseCode}")
            connection.inputStream.use { input ->
                into.outputStream().use { output ->
                    val buffer = ByteArray(1 shl 16)
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        digest.update(buffer, 0, n)
                        output.write(buffer, 0, n)
                    }
                }
            }
        } finally {
            connection.disconnect()
        }
    } catch (e: IOException) {
        into.delete()
        throw TranslationException("$name: ${e.message ?: e.javaClass.simpleName}", e)
    }
    if (digest.digest().joinToString("") { "%02x".format(it) } != sha256) {
        into.delete()
        throw TranslationException("$name came damaged")
    }
}
