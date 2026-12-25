package io.github.kvth.hiroi.anki

import android.graphics.Bitmap
import java.io.ByteArrayOutputStream

// Making cards on the phone (the Rust core makes them): screenshots are Bitmaps, encoded when a card asks.

/** This picture as a card stores it: [format] (jpeg, webp, webp-lossless, else png), lossy ones of [quality] */
fun Bitmap.encode(format: String, quality: Int): ByteArray {
    val (compressFormat, level) = when (format) {
        "jpeg" -> Bitmap.CompressFormat.JPEG to quality
        "webp" -> Bitmap.CompressFormat.WEBP_LOSSY to quality
        "webp-lossless" -> Bitmap.CompressFormat.WEBP_LOSSLESS to LOSSLESS_EFFORT
        else -> Bitmap.CompressFormat.PNG to 100
    }
    return ByteArrayOutputStream().also { compress(compressFormat, level, it) }.toByteArray()
}

/** Lossless WebP's effort, as for saved screens: lower is faster and a bit bigger */
private const val LOSSLESS_EFFORT = 30
