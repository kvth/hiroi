package io.github.kvth.hiroi.share

import java.io.InputStream

/** Hiroi's zips say what they are by their first entry, which is read without reading on. */
object ZipStart {
    /**
     * The name of the first entry of the zip [input] gives, null if it isn't a zip. Only that
     * entry's header is read, and [input] is reset to where it was; it must support mark.
     */
    fun firstEntry(input: InputStream): String? {
        input.mark(HEADER + 0xffff)
        try {
            val header = input.readUpTo(HEADER) ?: return null
            fun short(at: Int) = (header[at].toInt() and 0xff) or ((header[at + 1].toInt() and 0xff) shl 8)
            // A zip entry's header: "PK\u0003\u0004", then its name's length at 26
            if (header[0] != 'P'.code.toByte() || header[1] != 'K'.code.toByte() || header[2] != 3.toByte() || header[3] != 4.toByte()) return null
            val name = input.readUpTo(short(26)) ?: return null
            return String(name, Charsets.UTF_8)
        } finally {
            input.reset()
        }
    }

    /** A zip entry's header before its name */
    private const val HEADER = 30

    /** The next [n] bytes, or null if the stream ends first */
    private fun InputStream.readUpTo(n: Int): ByteArray? {
        val bytes = ByteArray(n)
        var read = 0
        while (read < n) {
            val got = read(bytes, read, n - read)
            if (got < 0) return null
            read += got
        }
        return bytes
    }
}
