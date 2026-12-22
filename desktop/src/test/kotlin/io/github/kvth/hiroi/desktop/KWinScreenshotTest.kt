package io.github.kvth.hiroi.desktop

import org.junit.Assert.assertEquals
import org.junit.Test
import java.nio.ByteBuffer

class KWinScreenshotTest {
    /** Two pixels, red and blue, in a row padded to 12 bytes, as QImage lays them out */
    private fun row(vararg pixels: ByteArray) = ByteBuffer.wrap(pixels.reduce { a, b -> a + b } + ByteArray(4))

    @Test
    fun argb32IsReadInTheMachinesOrder() {
        // Format_ARGB32 on a little-endian machine: B G R A
        val image = KWinScreenshot.image(row(byteArrayOf(0, 0, 0xff.toByte(), 0xff.toByte()), byteArrayOf(0xff.toByte(), 0, 0, 0xff.toByte())), 2, 1, 12, 5)
        assertEquals(0xff0000, image.getRGB(0, 0) and 0xffffff)
        assertEquals(0x0000ff, image.getRGB(1, 0) and 0xffffff)
    }

    @Test
    fun rgba8888IsReadByteByByte() {
        val image = KWinScreenshot.image(row(byteArrayOf(0xff.toByte(), 0, 0, 0xff.toByte()), byteArrayOf(0, 0, 0xff.toByte(), 0xff.toByte())), 2, 1, 12, 17)
        assertEquals(0xff0000, image.getRGB(0, 0) and 0xffffff)
        assertEquals(0x0000ff, image.getRGB(1, 0) and 0xffffff)
    }
}
