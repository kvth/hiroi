package io.github.kvth.hiroi.saved

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import javax.imageio.ImageIO

class HiroiWebpTest {
    private val entries = mapOf("capture.json" to """{"format":1}""".toByteArray(), "tree.json" to "{}".toByteArray())

    private fun written(image: ByteArray, entries: Map<String, ByteArray> = this.entries): ByteArray =
        ByteArrayOutputStream().also { HiroiWebp.write(image, entries, it) }.toByteArray()

    private fun file(bytes: ByteArray): File = File.createTempFile("hiroi", ".webp").apply {
        deleteOnExit()
        writeBytes(bytes)
    }

    /** The VP8X chunk's flags and the canvas size it says */
    private fun header(webp: ByteArray): Triple<Int, Int, Int> {
        assertEquals("VP8X", String(webp, 12, 4))
        fun u24(at: Int) = (webp[at].toInt() and 0xff) or ((webp[at + 1].toInt() and 0xff) shl 8) or ((webp[at + 2].toInt() and 0xff) shl 16)
        return Triple(webp[20].toInt() and 0xff, u24(24) + 1, u24(27) + 1)
    }

    @Test
    fun aLosslessPictureGetsTheExtendedHeaderAndTheData() {
        val webp = written(LOSSLESS)
        assertEquals(Triple(0, 3, 2), header(webp))
        // The RIFF size is the rest of the file
        assertEquals(webp.size - 8, (webp[4].toInt() and 0xff) or ((webp[5].toInt() and 0xff) shl 8) or ((webp[6].toInt() and 0xff) shl 16))
        val file = file(webp)
        val read = HiroiWebp.entries(file)!!
        assertEquals(entries.keys, read.keys)
        for ((name, bytes) in entries) assertArrayEquals(bytes, read[name])
        assertTrue(HiroiWebp.hasData(ByteArrayInputStream(webp)))
        // Still a picture other readers read
        val image = ImageIO.read(file)
        assertEquals(3, image.width)
        assertEquals(2, image.height)
        assertEquals(0x0a141e, image.getRGB(0, 0) and 0xffffff)
    }

    @Test
    fun alphaAndLossyPicturesAreSaidSo() {
        assertEquals(Triple(0x10, 3, 2), header(written(LOSSLESS_ALPHA)))
        val lossy = written(LOSSY)
        assertEquals(Triple(0, 3, 2), header(lossy))
        assertEquals(3 to 2, HiroiWebp.size(lossy))
        assertEquals(3, ImageIO.read(file(lossy)).width)
    }

    @Test
    fun writingAgainReplacesTheData() {
        val again = written(written(LOSSLESS), mapOf("capture.json" to "{}".toByteArray()))
        assertEquals(setOf("capture.json"), HiroiWebp.entries(file(again))!!.keys)
        assertEquals(1, String(again, Charsets.ISO_8859_1).windowed(4).count { it == "VP8X" })
    }

    @Test
    fun aPictureWithoutDataOrNoPictureHasNone() {
        assertNull(HiroiWebp.entries(file(LOSSLESS)))
        assertFalse(HiroiWebp.hasData(ByteArrayInputStream(LOSSLESS)))
        assertNull(HiroiWebp.entries(file("PK\u0003\u0004 not a picture".toByteArray())))
        assertFalse(HiroiWebp.hasData(ByteArrayInputStream(ByteArray(4))))
        // Cut off in the middle of the picture
        assertFalse(HiroiWebp.hasData(ByteArrayInputStream(written(LOSSLESS).copyOf(30))))
    }

    @Test
    fun theSavedScreensInTheTestsAreSuch() {
        val captures = File(javaClass.getResource("/captures")?.toURI() ?: return).listFiles { file -> file.name.endsWith(".hiroi.webp") }.orEmpty()
        assertTrue(captures.isNotEmpty())
        for (file in captures) {
            val entries = HiroiWebp.entries(file) ?: throw AssertionError("${file.name} has no data")
            assertTrue(file.name, entries.keys.containsAll(listOf("capture.json", "blocks.json", "source.json")))
            assertTrue(file.name, file.inputStream().buffered().use(HiroiWebp::hasData))
        }
    }

    companion object {
        /** 3 × 2 pixels of #0a141e, as libwebp writes them: lossless, lossless with alpha, lossy */
        val LOSSLESS = hex("524946461e000000574542505650384c110000002f0240000007508a2ad4a3ff8188e87f0000")
        val LOSSLESS_ALPHA = hex("524946461e000000574542505650384c110000002f0240001007508a2ad4a3808188e87f0000")
        val LOSSY = hex("524946462e0000005745425056503820220000007001009d012a030002000140262594027401400000fefc378157f7d4e83e2be00000")

        private fun hex(text: String) = ByteArray(text.length / 2) { text.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
    }
}
