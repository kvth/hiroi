package io.github.kvth.hiroi.ocr

import android.graphics.Rect
import android.graphics.RectF
import io.github.kvth.hiroi.BoxF
import io.github.kvth.hiroi.HiroiNative
import io.github.kvth.hiroi.TextBlock
import io.github.kvth.hiroi.TextLook

/**
 * PaddleOCR's models run by Hiroi's Rust core (core's PaddleOcr, rust/crates/hiroi-android, on ONNX
 * Runtime, or on tract in a build with -Phiroi.ocr=tract): each line read a [TextBlock] (OCR's,
 * with a box per character and how its text looks, [TextLook]). [detector] and [recognizer]
 * are det.onnx's and rec.onnx's bytes, [characters] characters.txt's text. Thread-safe: reads at
 * the same time each run on threads of their own (ONNX Runtime runs each model on up to 4 threads;
 * tract reads lines in parallel, up to 4 at once).
 */
class RustOcr(detector: ByteArray, recognizer: ByteArray, characters: String) {
    private val handle = HiroiNative.ocrLoad(detector, recognizer, characters)

    /**
     * Gets the detector ready for pictures [width] by [height] (its plan for that size, which
     * takes a moment the first time), so the first one read doesn't wait for it. Blocks.
     */
    fun warmUp(width: Int, height: Int) = HiroiNative.ocrWarmUp(handle, width, height)

    /** What [strokes] (each one's x, y, x, y…) written by hand in a box [width] × [height] may be, as one character: the likeliest first */
    fun readCharacter(strokes: List<FloatArray>, width: Float, height: Float): List<String> {
        val points = FloatArray(strokes.sumOf { it.size })
        var i = 0
        for (stroke in strokes) {
            stroke.copyInto(points, i)
            i += stroke.size
        }
        val counts = IntArray(strokes.size) { strokes[it].size / 2 }
        return HiroiNative.ocrReadCharacter(handle, points, counts, width, height).split('\n').filter { it.isNotEmpty() }
    }

    /** The lines in [pixels] (ARGB, [width] × [height]); [onFound], where they are, as soon as they're found */
    fun read(pixels: IntArray, width: Int, height: Int, onFound: (List<Rect>) -> Unit = {}): List<TextBlock> {
        val found = HiroiNative.OcrFound { boxes -> onFound(List(boxes.size / 4) { Rect(boxes[4 * it], boxes[4 * it + 1], boxes[4 * it + 2], boxes[4 * it + 3]) }) }
        return decode(HiroiNative.ocrRead(handle, pixels, width, height, found))
    }

    /**
     * The lines in [area] of the picture ([pixels], [width] × [height]), read from it alone, where
     * they are with the picture drawn [scale] times as big at [dx], [dy]
     */
    fun readArea(pixels: IntArray, width: Int, height: Int, area: Rect, scale: Float = 1f, dx: Float = 0f, dy: Float = 0f): List<TextBlock> =
        decode(HiroiNative.ocrReadArea(handle, pixels, width, height, area.left, area.top, area.right, area.bottom, scale, dx, dy))

    companion object {
        /** The layout of what the Rust gives (hiroi-android's ocr::encode), which it says first */
        private const val FORMAT = 1

        /**
         * The lines the Rust encoded (hiroi-android's ocr::encode): an int[] (floats as their bits)
         * and the texts and alternatives in one String, apart by \u0000
         */
        internal fun decode(encoded: Array<Any>): List<TextBlock> {
            val ints = encoded[0] as IntArray
            val strings = (encoded[1] as String).split('\u0000')
            var i = 0
            var s = 0
            fun int() = ints[i++]
            fun float() = Float.fromBits(ints[i++])
            fun string() = strings[s++]
            fun box() = if (int() == 0) null else BoxF(float(), float(), float(), float())
            fun rect() = box()?.let { RectF(it.left, it.top, it.right, it.bottom) }
            check(int() == FORMAT) { "libhiroi_android.so isn't this build's" }
            return List(int()) {
                val bounds = Rect(int(), int(), int(), int())
                int() // vertical
                float() // confidence
                val text = string()
                val characters = List(int()) { rect() }
                val look = if (int() == 0) null else {
                    val ink = int()
                    val background = int()
                    val stroke = float()
                    val outline = if (int() != 0) int() else int().let { null }
                    val outlineWidth = float()
                    val angle = float()
                    val shadow = if (int() != 0) int() else int().let { null }
                    val glyphs = List(int()) { box() }
                    val counts = List(int()) { int() }
                    val alternatives = counts.map { n -> List(n) { string() } }
                    TextLook(ink, background, glyphs, stroke, outline, outlineWidth, angle, shadow, alternatives)
                }
                TextBlock(text, bounds, characters, ocr = true, look = look)
            }
        }
    }
}
