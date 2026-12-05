package io.github.kvth.hiroi.anki

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.IOException

class Bzip2InputStreamTest {
    private fun fixture() = javaClass.getResourceAsStream("/bzip2/two-streams.bz2")!!.readBytes()

    /**
     * What two-streams.bz2 holds, as bzip2 wrote it: 6,000 lines in 100 kB blocks (bzip2 -1;
     * runs of x up to 299 long, Japanese text), then a second stream (bzip2 -9) with a line of
     * 500 あ, the two files one after the other as `cat` puts them together.
     */
    private fun expected(): String = buildString {
        for (i in 0 until 6000) append(i).append("\t日本語の文").append(i % 97).append("です。\t").append("x".repeat(i % 300)).append('\n')
        append("tail\t").append("あ".repeat(500)).append('\n')
    }

    @Test
    fun readsWhatBzip2WroteInSeveralBlocksAndStreams() {
        val text = Bzip2InputStream(ByteArrayInputStream(fixture())).use { String(it.readBytes(), Charsets.UTF_8) }
        assertEquals(expected(), text)
    }

    @Test
    fun readsLineByLine() {
        val lines = Bzip2InputStream(ByteArrayInputStream(fixture())).bufferedReader().readLines()
        assertEquals(6001, lines.size)
        assertEquals("5999\t日本語の文82です。\t" + "x".repeat(299), lines[5999])
    }

    @Test
    fun aBrokenFileThrows() {
        val bytes = fixture()
        bytes[bytes.size / 3] = (bytes[bytes.size / 3].toInt() xor 0x10).toByte()
        assertThrows(IOException::class.java) { Bzip2InputStream(ByteArrayInputStream(bytes)).use { it.readBytes() } }
    }

    @Test
    fun aFileThatEndsTooSoonThrows() {
        val bytes = fixture().copyOf(5000)
        assertThrows(IOException::class.java) { Bzip2InputStream(ByteArrayInputStream(bytes)).use { it.readBytes() } }
    }

    @Test
    fun anotherFileIsNoBzip2() {
        assertThrows(IOException::class.java) { Bzip2InputStream(ByteArrayInputStream("hello".toByteArray())) }
    }
}
