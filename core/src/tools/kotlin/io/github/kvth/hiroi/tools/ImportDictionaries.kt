package io.github.kvth.hiroi.tools

import io.github.kvth.hiroi.dictionary.DictionaryDb
import java.io.File
import kotlin.system.exitProcess

/**
 * Imports Yomitan dictionaries on the computer, as the app would: into `<out>/dictionaries` and
 * `<out>/dictionaries.json`, the files the app keeps in its files folder (DictionaryDbAndroid).
 * scripts/emulator.sh copies them onto the emulator, where importing big dictionaries takes
 * many minutes. The dictionaries are listed in the order given.
 *
 * Usage: ImportDictionaries <out> <dictionary.zip>...
 */
fun main(args: Array<String>) {
    if (args.size < 2) {
        System.err.println("usage: ImportDictionaries <out> <dictionary.zip>...")
        exitProcess(2)
    }
    val out = File(args[0])
    require(!out.exists() || out.listFiles().isNullOrEmpty()) { "$out isn't empty" }
    val folder = File(out, "dictionaries").apply { mkdirs() }
    val db = DictionaryDb(folder, File(out, "dictionaries.json"), rasterSize = ::rasterSize)
    val started = System.nanoTime()
    for (path in args.drop(1)) {
        val zip = File(path)
        val start = System.nanoTime()
        val info = db.import(zip) {}
        println("    ${info.title}: ${info.terms} terms, ${info.meta} meta, ${info.kanji} kanji in ${(System.nanoTime() - start) / 1_000_000} ms")
    }
    println("    ${args.size - 1} dictionaries in ${(System.nanoTime() - started) / 1_000_000_000} s")
}

/**
 * A PNG's, JPEG's, GIF's, WebP's, BMP's or AVIF's width and height, from its header, as Android's
 * BitmapFactory tells them in the app (null for what it can't decode, such as SVG).
 */
fun rasterSize(b: ByteArray): Pair<Int, Int>? {
    fun u8(i: Int) = b[i].toInt() and 0xff
    fun be16(i: Int) = (u8(i) shl 8) or u8(i + 1)
    fun le16(i: Int) = u8(i) or (u8(i + 1) shl 8)
    fun be32(i: Int) = (be16(i) shl 16) or be16(i + 2)
    fun le32(i: Int) = le16(i) or (le16(i + 2) shl 16)
    fun ascii(i: Int, s: String) = i + s.length <= b.size && s.indices.all { b[i + it] == s[it].code.toByte() }
    return try {
        when {
            ascii(1, "PNG") && ascii(12, "IHDR") -> be32(16) to be32(20)
            ascii(0, "GIF8") -> le16(6) to le16(8)
            ascii(0, "BM") -> le32(18) to Math.abs(le32(22))
            ascii(0, "RIFF") && ascii(8, "WEBP") -> when {
                ascii(12, "VP8 ") -> (le16(26) and 0x3fff) to (le16(28) and 0x3fff)
                ascii(12, "VP8L") -> {
                    val bits = le32(21)
                    ((bits and 0x3fff) + 1) to (((bits shr 14) and 0x3fff) + 1)
                }
                ascii(12, "VP8X") -> (1 + u8(24) + (u8(25) shl 8) + (u8(26) shl 16)) to (1 + u8(27) + (u8(28) shl 8) + (u8(29) shl 16))
                else -> null
            }
            u8(0) == 0xff && u8(1) == 0xd8 -> jpegSize(b)
            ascii(4, "ftyp") -> ispeSize(b)
            else -> null
        }
    } catch (_: IndexOutOfBoundsException) {
        null
    }
}

/** A JPEG's size, from its first start-of-frame marker */
private fun jpegSize(b: ByteArray): Pair<Int, Int>? {
    fun u8(i: Int) = b[i].toInt() and 0xff
    fun be16(i: Int) = (u8(i) shl 8) or u8(i + 1)
    var i = 2
    while (i + 9 < b.size) {
        if (u8(i) != 0xff) return null
        val marker = u8(i + 1)
        if (marker == 0xff) { i++; continue }
        // SOF0–SOF15, but not DHT (C4), JPG (C8) and DAC (CC)
        if (marker in 0xc0..0xcf && marker != 0xc4 && marker != 0xc8 && marker != 0xcc) return be16(i + 7) to be16(i + 5)
        i += 2 + be16(i + 2)
    }
    return null
}

/**
 * An AVIF's (or HEIF's) size: its primary image's "ispe" property, turned when an "irot" says
 * so. AVIFs from dictionaries have one image, so the first "ispe" is the one.
 */
private fun ispeSize(b: ByteArray): Pair<Int, Int>? {
    fun u8(i: Int) = b[i].toInt() and 0xff
    fun be32(i: Int) = (u8(i) shl 24) or (u8(i + 1) shl 16) or (u8(i + 2) shl 8) or u8(i + 3)
    fun find(s: String): Int {
        val bytes = s.toByteArray()
        outer@ for (i in 0..b.size - bytes.size) {
            for (j in bytes.indices) if (b[i + j] != bytes[j]) continue@outer
            return i
        }
        return -1
    }
    val ispe = find("ispe").takeIf { it >= 4 } ?: return null
    // After the type: version and flags (4 bytes), width, height
    val (w, h) = be32(ispe + 8) to be32(ispe + 12)
    val irot = find("irot")
    return if (irot >= 4 && (u8(irot + 4) and 1) == 1) h to w else w to h
}
