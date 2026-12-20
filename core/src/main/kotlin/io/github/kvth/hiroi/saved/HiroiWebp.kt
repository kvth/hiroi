package io.github.kvth.hiroi.saved

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.io.RandomAccessFile
import java.util.zip.ZipEntry
import java.util.zip.ZipInputStream
import java.util.zip.ZipOutputStream

/**
 * A saved screen's file: a WebP picture of the screen, which any image viewer shows, with what
 * Hiroi read of it in a chunk of its own ([CHUNK]) after the picture, which viewers skip. The
 * chunk holds a zip of the files ([entries]), so one of them is read without the others.
 *
 * A WebP is a RIFF file: "RIFF", its size, "WEBP", then chunks, each a four-letter name, its
 * size and its bytes (padded to an even length). A chunk of its own needs the extended format,
 * whose first chunk (VP8X) says the picture's size and what else the file has; the simple one
 * Android writes, a single VP8 (lossy) or VP8L (lossless) chunk, gets one.
 */
object HiroiWebp {
    const val CHUNK = "HIRO"

    /** [image] (a WebP) with [entries] in the [CHUNK], written to [out] */
    fun write(image: ByteArray, entries: Map<String, ByteArray>, out: OutputStream) {
        val chunks = chunks(image).filter { it.name != CHUNK }
        require(chunks.isNotEmpty()) { "Not a WebP picture" }
        val body = ByteArrayOutputStream()
        if (chunks.first().name != "VP8X") body.chunk("VP8X", extendedHeader(image, chunks.first()))
        for (c in chunks) body.chunk(c.name, image.copyOfRange(c.start, c.start + c.size))
        body.chunk(CHUNK, zip(entries))
        val bytes = body.toByteArray()
        out.write("RIFF".toByteArray())
        out.write(int32(bytes.size + 4))
        out.write("WEBP".toByteArray())
        out.write(bytes)
    }

    /** The files in [file]'s [CHUNK]; null if it isn't a WebP or has no such chunk */
    fun entries(file: File): Map<String, ByteArray>? = data(file)?.let(::unzip)

    /** The bytes of [file]'s [CHUNK]; null if it isn't a WebP or has no such chunk */
    fun data(file: File): ByteArray? = RandomAccessFile(file, "r").use { f ->
        val header = ByteArray(12)
        if (f.length() < 12 || f.read(header) < 12 || !isWebp(header)) return null
        val chunk = ByteArray(8)
        while (f.filePointer + 8 <= f.length()) {
            f.readFully(chunk)
            val size = int32(chunk, 4).toLong() and 0xffffffffL
            if (String(chunk, 0, 4, Charsets.US_ASCII) == CHUNK) {
                if (f.filePointer + size > f.length()) return null
                return ByteArray(size.toInt()).also { f.readFully(it) }
            }
            f.seek(f.filePointer + size + (size and 1))
        }
        null
    }

    /** Whether the file [input] gives is a WebP with a [CHUNK], skipping the other chunks' bytes */
    fun hasData(input: InputStream): Boolean {
        val header = ByteArray(12)
        if (!input.readFully(header) || !isWebp(header)) return false
        val chunk = ByteArray(8)
        while (input.readFully(chunk)) {
            if (String(chunk, 0, 4, Charsets.US_ASCII) == CHUNK) return true
            val size = int32(chunk, 4).toLong() and 0xffffffffL
            if (!input.skipFully(size + (size and 1))) return false
        }
        return false
    }

    /** Whether [header], a file's first 12 bytes or more, starts a WebP */
    fun isWebp(header: ByteArray) = header.size >= 12 &&
        String(header, 0, 4, Charsets.US_ASCII) == "RIFF" && String(header, 8, 4, Charsets.US_ASCII) == "WEBP"

    /** The size of the picture in WebP [image]: width and height */
    fun size(image: ByteArray): Pair<Int, Int> {
        val first = chunks(image).firstOrNull() ?: error("Not a WebP picture")
        val (width, height, _) = picture(image, first)
        return width to height
    }

    private class Chunk(val name: String, val start: Int, val size: Int)

    private fun chunks(image: ByteArray): List<Chunk> {
        require(isWebp(image)) { "Not a WebP picture" }
        val list = mutableListOf<Chunk>()
        var at = 12
        while (at + 8 <= image.size) {
            val size = int32(image, at + 4)
            require(size >= 0 && at + 8 + size <= image.size) { "A broken WebP picture" }
            list += Chunk(String(image, at, 4, Charsets.US_ASCII), at + 8, size)
            at += 8 + size + (size and 1)
        }
        return list
    }

    /** The extended format's header for a simple WebP whose picture is [chunk]: its size, and whether it has alpha */
    private fun extendedHeader(image: ByteArray, chunk: Chunk): ByteArray {
        val (width, height, alpha) = picture(image, chunk)
        val header = ByteArray(10)
        if (alpha) header[0] = 0x10
        int24(header, 4, width - 1)
        int24(header, 7, height - 1)
        return header
    }

    /** The width, height and whether it has alpha of the picture in VP8X, VP8L or VP8 [chunk] */
    private fun picture(image: ByteArray, chunk: Chunk): Triple<Int, Int, Boolean> {
        val at = chunk.start
        fun u8(i: Int) = image[at + i].toInt() and 0xff
        return when (chunk.name) {
            "VP8X" -> Triple((u8(4) or (u8(5) shl 8) or (u8(6) shl 16)) + 1, (u8(7) or (u8(8) shl 8) or (u8(9) shl 16)) + 1, u8(0) and 0x10 != 0)
            "VP8L" -> {
                // 0x2f, then 14 bits of width - 1, 14 of height - 1 and one saying there's alpha
                require(chunk.size >= 5 && u8(0) == 0x2f) { "A broken WebP picture" }
                val bits = u8(1) or (u8(2) shl 8) or (u8(3) shl 16) or (u8(4) shl 24)
                Triple((bits and 0x3fff) + 1, ((bits ushr 14) and 0x3fff) + 1, (bits ushr 28) and 1 == 1)
            }
            "VP8 " -> {
                // A key frame: 3 bytes of frame tag, 9d 01 2a, then 14 bits of width and of height
                require(chunk.size >= 10 && u8(3) == 0x9d && u8(4) == 0x01 && u8(5) == 0x2a) { "A broken WebP picture" }
                Triple((u8(6) or (u8(7) shl 8)) and 0x3fff, (u8(8) or (u8(9) shl 8)) and 0x3fff, false)
            }
            else -> throw IllegalArgumentException("Not a WebP picture (${chunk.name.trim()})")
        }
    }

    private fun zip(entries: Map<String, ByteArray>): ByteArray = ByteArrayOutputStream().also { out ->
        ZipOutputStream(out).use { zip ->
            for ((name, bytes) in entries) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(bytes)
                zip.closeEntry()
            }
        }
    }.toByteArray()

    private fun unzip(bytes: ByteArray): Map<String, ByteArray> {
        val entries = LinkedHashMap<String, ByteArray>()
        ZipInputStream(ByteArrayInputStream(bytes)).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                entries[entry.name] = zip.readBytes()
            }
        }
        return entries
    }

    /** Fills [bytes]; false if the stream ends first */
    private fun InputStream.readFully(bytes: ByteArray): Boolean {
        var read = 0
        while (read < bytes.size) {
            val got = read(bytes, read, bytes.size - read)
            if (got < 0) return false
            read += got
        }
        return true
    }

    /** Skips [n] bytes; false if the stream ends first */
    private fun InputStream.skipFully(n: Long): Boolean {
        var left = n
        while (left > 0) {
            val skipped = skip(left)
            if (skipped > 0) left -= skipped else if (read() < 0) return false else left--
        }
        return true
    }

    private fun ByteArrayOutputStream.chunk(name: String, bytes: ByteArray) {
        write(name.toByteArray(Charsets.US_ASCII))
        write(int32(bytes.size))
        write(bytes)
        if (bytes.size % 2 == 1) write(0)
    }

    private fun int32(value: Int) = byteArrayOf(value.toByte(), (value shr 8).toByte(), (value shr 16).toByte(), (value shr 24).toByte())

    private fun int32(bytes: ByteArray, at: Int) =
        (bytes[at].toInt() and 0xff) or ((bytes[at + 1].toInt() and 0xff) shl 8) or ((bytes[at + 2].toInt() and 0xff) shl 16) or ((bytes[at + 3].toInt() and 0xff) shl 24)

    private fun int24(bytes: ByteArray, at: Int, value: Int) {
        bytes[at] = value.toByte()
        bytes[at + 1] = (value shr 8).toByte()
        bytes[at + 2] = (value shr 16).toByte()
    }
}
