package io.github.kvth.hiroi.anki

import java.io.BufferedInputStream
import java.io.IOException
import java.io.InputStream

/**
 * Reads a bzip2 file ([input]), as `bzcat` does, for Tatoeba's exports (its furigana and the
 * list of its recordings come as .tsv.bz2), which Java can't read by itself. Streams written one
 * after the other are read as one. Each block's checksum is checked, so a broken download
 * throws rather than reading wrong.
 *
 * The format is Julian Seward's: each block of up to 900 kB was run-length encoded, sorted
 * (Burrows–Wheeler), move-to-front coded and Huffman coded, which this undoes in reverse.
 */
class Bzip2InputStream(input: InputStream) : InputStream() {
    private val input = if (input is BufferedInputStream) input else BufferedInputStream(input, 1 shl 16)

    private var bits = 0L
    private var bitCount = 0

    /** The block being read out, after the Burrows–Wheeler transform: each entry's next index above its byte */
    private var tt = IntArray(0)
    private var blockLength = 0
    private var produced = 0
    private var position = 0

    /** The run-length decoding of the block's output: the last byte, how often it came in a row, and repeats still to give */
    private var last = -1
    private var runLength = 0
    private var repeats = 0

    private var blockCrc = 0
    private var crc = -1
    private var blockSize = 0
    private var done = false

    init {
        readStreamHeader(first = true)
    }

    override fun read(): Int {
        while (true) {
            if (repeats > 0) {
                repeats--
                return emit(last)
            }
            if (done) return -1
            if (produced == blockLength) {
                if (blockLength > 0) finishBlock()
                if (!nextBlock()) return -1
                continue
            }
            position = tt[position]
            val b = position and 0xff
            position = position ushr 8
            produced++
            if (runLength == 4) {
                // After four of the same byte comes how many more there are
                repeats = b
                runLength = 0
                continue
            }
            if (b == last) runLength++ else {
                last = b
                runLength = 1
            }
            return emit(b)
        }
    }

    override fun read(b: ByteArray, off: Int, len: Int): Int {
        if (len == 0) return 0
        var n = 0
        while (n < len) {
            val c = read()
            if (c < 0) return if (n == 0) -1 else n
            b[off + n++] = c.toByte()
        }
        return n
    }

    override fun close() = input.close()

    private fun emit(b: Int): Int {
        crc = (crc shl 8) xor CRC_TABLE[((crc ushr 24) xor b) and 0xff]
        return b
    }

    private fun finishBlock() {
        if (crc.inv() != blockCrc) throw IOException("bzip2: a block's checksum doesn't match (broken file)")
    }

    /** "BZh" and the block size; false at the end of the input (only allowed after a first stream) */
    private fun readStreamHeader(first: Boolean): Boolean {
        val b = input.read()
        if (b < 0 && !first) return false
        if (b != 'B'.code || input.read() != 'Z'.code || input.read() != 'h'.code) throw IOException("not a bzip2 file")
        val level = input.read() - '0'.code
        if (level !in 1..9) throw IOException("bzip2: bad block size")
        blockSize = level * 100_000
        if (tt.size < blockSize) tt = IntArray(blockSize)
        bits = 0
        bitCount = 0
        return true
    }

    /** Reads the next block into [tt]; false at the end */
    private fun nextBlock(): Boolean {
        while (true) {
            val magic = bits(48)
            if (magic == END_MAGIC) {
                bits(32) // the stream's checksum, which the blocks' already cover
                if (!readStreamHeader(first = false)) {
                    done = true
                    return false
                }
                continue
            }
            if (magic != BLOCK_MAGIC) throw IOException("bzip2: bad block")
            readBlock()
            return true
        }
    }

    private fun readBlock() {
        blockCrc = bits(32).toInt()
        if (bit() == 1) throw IOException("bzip2: randomised blocks aren't supported")
        val origin = bits(24).toInt()

        // The bytes the block uses
        val used = IntArray(256)
        var nUsed = 0
        val ranges = bits(16).toInt()
        for (i in 0 until 16) if (ranges and (0x8000 ushr i) != 0) {
            val set = bits(16).toInt()
            for (j in 0 until 16) if (set and (0x8000 ushr j) != 0) used[nUsed++] = i * 16 + j
        }
        if (nUsed == 0) throw IOException("bzip2: empty symbol map")
        val alphabet = nUsed + 2

        // The Huffman tables and which one each run of 50 symbols uses
        val groups = bits(3).toInt()
        if (groups !in 2..6) throw IOException("bzip2: bad number of tables")
        val selectorCount = bits(15).toInt()
        if (selectorCount < 1) throw IOException("bzip2: no selectors")
        val order = IntArray(groups) { it }
        val selectors = ByteArray(selectorCount)
        for (i in 0 until selectorCount) {
            var j = 0
            while (bit() == 1) if (++j >= groups) throw IOException("bzip2: bad selector")
            val v = order[j]
            System.arraycopy(order, 0, order, 1, j)
            order[0] = v
            selectors[i] = v.toByte()
        }
        val tables = Array(groups) {
            val lengths = IntArray(alphabet)
            var length = bits(5).toInt()
            for (s in 0 until alphabet) {
                while (true) {
                    if (length !in 1..20) throw IOException("bzip2: bad code length")
                    if (bit() == 0) break
                    if (bit() == 0) length++ else length--
                }
                lengths[s] = length
            }
            Huffman(lengths)
        }

        // The symbols: runs of the front byte (RUNA, RUNB as a number in base 2), move-to-front indices, the end
        val end = nUsed + 1
        val mtf = IntArray(256) { it }
        val counts = IntArray(256)
        var n = 0
        var group = -1
        var left = 0
        var table = tables[0]
        fun symbol(): Int {
            if (left == 0) {
                if (++group >= selectorCount) throw IOException("bzip2: ran out of selectors")
                table = tables[selectors[group].toInt()]
                left = 50
            }
            left--
            return table.decode()
        }
        var sym = symbol()
        while (sym != end) {
            if (sym <= 1) {
                var run = 0
                var weight = 1
                while (sym <= 1) {
                    run += (sym + 1) * weight
                    weight = weight shl 1
                    if (weight > blockSize * 2) throw IOException("bzip2: run too long")
                    sym = symbol()
                }
                val b = used[mtf[0]]
                if (n + run > blockSize) throw IOException("bzip2: block too long")
                counts[b] += run
                repeat(run) { tt[n++] = b }
            } else {
                if (n >= blockSize) throw IOException("bzip2: block too long")
                val index = sym - 1
                val v = mtf[index]
                System.arraycopy(mtf, 0, mtf, 1, index)
                mtf[0] = v
                val b = used[v]
                counts[b]++
                tt[n++] = b
                sym = symbol()
            }
        }
        if (origin >= n) throw IOException("bzip2: bad origin")

        // Undoes the sort: each byte's entry gets the index of the one that follows it
        var sum = 0
        val start = IntArray(256)
        for (b in 0 until 256) {
            start[b] = sum
            sum += counts[b]
        }
        for (i in 0 until n) {
            val b = tt[i] and 0xff
            tt[start[b]] = tt[start[b]] or (i shl 8)
            start[b]++
        }
        position = tt[origin] ushr 8
        blockLength = n
        produced = 0
        last = -1
        runLength = 0
        crc = -1
    }

    private fun bit(): Int = bits(1).toInt()

    private fun bits(n: Int): Long {
        while (bitCount < n) {
            val b = input.read()
            if (b < 0) throw IOException("bzip2: file ends too soon")
            bits = (bits shl 8) or b.toLong()
            bitCount += 8
        }
        bitCount -= n
        return (bits ushr bitCount) and ((1L shl n) - 1)
    }

    /** A Huffman table as bzip2 makes its decoding tables (hbCreateDecodeTables) */
    private inner class Huffman(lengths: IntArray) {
        private val minLength = lengths.min()
        private val maxLength = lengths.max()
        private val limit = IntArray(MAX_CODE_LENGTH + 2)
        private val base = IntArray(MAX_CODE_LENGTH + 2)
        private val perm = IntArray(lengths.size)

        init {
            var p = 0
            for (length in minLength..maxLength) for (s in lengths.indices) if (lengths[s] == length) perm[p++] = s
            for (length in lengths) base[length + 1]++
            for (i in 1 until base.size) base[i] += base[i - 1]
            var code = 0
            for (length in minLength..maxLength) {
                code += base[length + 1] - base[length]
                limit[length] = code - 1
                code = code shl 1
            }
            for (length in minLength + 1..maxLength) base[length] = ((limit[length - 1] + 1) shl 1) - base[length]
        }

        fun decode(): Int {
            var length = minLength
            var code = bits(length).toInt()
            while (code > limit[length]) {
                if (++length > maxLength) throw IOException("bzip2: bad code")
                code = (code shl 1) or bit()
            }
            val index = code - base[length]
            if (index !in perm.indices) throw IOException("bzip2: bad code")
            return perm[index]
        }
    }

    private companion object {
        const val BLOCK_MAGIC = 0x314159265359L
        const val END_MAGIC = 0x177245385090L
        const val MAX_CODE_LENGTH = 20

        /** bzip2's CRC-32: the usual polynomial, but most significant bit first */
        val CRC_TABLE = IntArray(256) { i ->
            var c = i shl 24
            repeat(8) { c = if (c and (1 shl 31) != 0) (c shl 1) xor 0x04c11db7 else c shl 1 }
            c
        }
    }
}
