package io.github.kvth.hiroi.dictionary

import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/** A dictionary's update downloaded, as Yomitan does: the zip its index.json links to, followed through redirects */
object DictionaryDownload {
    /** [url] into [file], [onProgress] told the bytes so far and the whole (-1 if unknown) every 512 kB and at the end. Blocks. */
    fun download(url: String, file: File, onProgress: (Long, Long) -> Unit) {
        val connection = open(url)
        try {
            if (connection.responseCode !in 200..299) throw IOException("HTTP ${connection.responseCode}: $url")
            val total = connection.contentLengthLong
            var done = 0L
            var reported = 0L
            connection.inputStream.use { input ->
                file.outputStream().use { out ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        val n = input.read(buffer)
                        if (n < 0) break
                        out.write(buffer, 0, n)
                        done += n
                        if (done - reported >= 512 * 1024) {
                            reported = done
                            onProgress(done, total)
                        }
                    }
                }
            }
            onProgress(done, total)
        } finally {
            connection.disconnect()
        }
    }

    /** A GET of [url], following redirects to other hosts too (GitHub's downloads), which HttpURLConnection doesn't by itself across protocols */
    private fun open(url: String): HttpURLConnection {
        var address = url
        repeat(MAX_REDIRECTS) {
            val connection = URL(address).openConnection() as HttpURLConnection
            connection.connectTimeout = 15_000
            connection.readTimeout = 30_000
            connection.instanceFollowRedirects = false
            connection.setRequestProperty("User-Agent", "Hiroi")
            val code = connection.responseCode
            if (code !in 300..399) return connection
            val location = connection.getHeaderField("Location") ?: return connection
            connection.disconnect()
            address = URL(URL(address), location).toString()
        }
        throw IOException("Too many redirects: $url")
    }

    private const val MAX_REDIRECTS = 8
}
