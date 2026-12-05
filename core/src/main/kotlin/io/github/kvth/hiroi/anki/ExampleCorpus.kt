package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.japanese.Japanese
import java.io.BufferedReader
import java.io.ByteArrayOutputStream
import java.io.Closeable
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.channels.FileChannel
import java.util.zip.Deflater
import java.util.zip.Inflater

/**
 * Tatoeba's Japanese sentences with an English translation, on the phone: the Tanaka Corpus as
 * the EDRDG keeps it up to date from Tatoeba (examples.utf, about 148,000 pairs), with Tatoeba's
 * furigana and its recordings that may be used outside Tatoeba. Each pair's index line names the
 * dictionary words in the sentence (with their reading where it's needed, the form they have
 * there, and whether the example was checked), which this finds them by: [groups] and [page] for
 * the results, [best] for a card.
 *
 * A file of its own ([build]): the sentences in deflated blocks of [BLOCK] each, and a sorted
 * table of keys, each with its postings: a word as it's written (with its reading, if the index
 * line gives one), and a reading the sentence writes in kana. A posting says which sentence and
 * which of its words it is, the particle right after the word and right before it ([PARTICLES]),
 * whether the example was checked or has a recording, and how long the sentence is, so a word's
 * examples are counted, grouped and sorted without reading a sentence.
 */
class ExampleCorpus private constructor(private val file: File) : Closeable {
    private val raf = RandomAccessFile(file, "r")
    private val buffer: ByteBuffer = raf.channel.map(FileChannel.MapMode.READ_ONLY, 0, raf.length())

    /** How many sentences there are */
    val sentences: Int
    private val blockCount: Int
    private val keyCount: Int
    private val blocksAt: Int
    private val keysAt: Int
    private val keyBytesAt: Int
    private val postingsAt: Int
    private val dataAt: Int

    init {
        try {
            val b = buffer.duplicate()
            if (b.int != MAGIC || b.int != VERSION) throw IOException("${file.name} isn't an example sentence file of this version")
            sentences = b.int
            blockCount = b.int
            keyCount = b.int
            val keyBytes = b.int
            val postings = b.int
            blocksAt = b.position()
            keysAt = blocksAt + 8 * (blockCount + 1)
            keyBytesAt = keysAt + 12 * keyCount
            postingsAt = keyBytesAt + keyBytes
            dataAt = postingsAt + 8 * postings
        } catch (e: Exception) {
            raf.close()
            throw e
        }
    }

    override fun close() = raf.close()

    /** A group of a word's examples: those with [particle] right after the word, or before it (none: the others) */
    data class Group(val particle: String?, val count: Int)

    /**
     * [word]'s examples (read [reading], if given) in groups by the particle right after it (or
     * right [before] it, as Akebi groups them: 十分 after は, を, が), the biggest first and the
     * others ([Group.particle] null) last; empty if there are none.
     */
    fun groups(word: String, reading: String?, before: Boolean = false): List<Group> {
        val postings = postings(word, reading)
        val counts = IntArray(PARTICLES.size + 1)
        for (p in postings) counts[group(p, before)]++
        return counts.indices.filter { counts[it] > 0 }
            .sortedWith(compareBy<Int> { it == 0 }.thenByDescending { counts[it] })
            .map { Group(PARTICLES.getOrNull(it - 1), counts[it]) }
    }

    /** How many examples [word] has */
    fun count(word: String, reading: String?): Int = postings(word, reading).size

    /**
     * [count] of [word]'s examples with [particle] right after the word (or [before] it; null:
     * none of them), from the [from]th; checked examples first, then the shortest.
     */
    fun page(word: String, reading: String?, particle: String?, from: Int, count: Int, before: Boolean = false): List<Example> {
        val code = if (particle == null) 0 else PARTICLES.indexOf(particle) + 1
        if (code < 0) return emptyList()
        return sorted(postings(word, reading).filter { group(it, before) == code }).drop(from).take(count).map(::example)
    }

    /**
     * [word]'s best [count] examples for a card: those with a recording first, then the checked
     * ones, the shortest first.
     */
    fun best(word: String, reading: String?, count: Int): List<Example> =
        postings(word, reading).sortedWith(compareByDescending<Long> { it and AUDIO != 0L }.thenBy { it and CHECKED == 0L }.thenBy { it and 0xff })
            .take(count).map(::example)

    private fun sorted(postings: List<Long>) = postings.sortedWith(compareBy<Long> { it and CHECKED == 0L }.thenBy { it and 0xff }.thenBy(::sentence))

    /**
     * [word]'s postings: as it's written, with [reading] or without one (any reading if
     * [reading] isn't given); and for a word in kana, where a sentence writes a word read so in
     * kana (した for 為る, こと for 事). Each word of a sentence once.
     */
    private fun postings(word: String, reading: String?): List<Long> {
        if (word.isEmpty()) return emptyList()
        val out = LinkedHashMap<Long, Long>()
        fun add(keys: Iterable<Int>) {
            for (k in keys) {
                val (start, n) = postingRange(k)
                for (i in 0 until n) {
                    val p = buffer.getLong(postingsAt + 8 * (start + i))
                    out.putIfAbsent((p ushr 16) and 0xffffffffL, p)
                }
            }
        }
        val written = "W$word\t"
        if (reading.isNullOrEmpty()) add(keysStartingWith(written)) else {
            add(keysStartingWith(written + Japanese.toHiragana(reading)).filter { keyLength(it) == utf8Length(written + Japanese.toHiragana(reading)) })
            add(keysStartingWith(written).filter { keyLength(it) == utf8Length(written) })
        }
        if (Japanese.isKanaOnly(word)) {
            val key = "R" + Japanese.toHiragana(word)
            add(keysStartingWith(key).filter { keyLength(it) == utf8Length(key) })
        }
        return out.values.toList()
    }

    private fun utf8Length(s: String) = s.toByteArray(Charsets.UTF_8).size

    private fun keyLength(k: Int): Int {
        val end = if (k + 1 < keyCount) buffer.getInt(keysAt + 12 * (k + 1)) else postingsAt - keyBytesAt
        return end - buffer.getInt(keysAt + 12 * k)
    }

    private fun postingRange(k: Int): Pair<Int, Int> = buffer.getInt(keysAt + 12 * k + 4) to buffer.getInt(keysAt + 12 * k + 8)

    /** The keys starting with [prefix] */
    private fun keysStartingWith(prefix: String): IntRange {
        val p = prefix.toByteArray(Charsets.UTF_8)
        var lo = 0
        var hi = keyCount
        while (lo < hi) {
            val mid = (lo + hi) ushr 1
            if (compareKey(mid, p, prefixOnly = false) < 0) lo = mid + 1 else hi = mid
        }
        var end = lo
        while (end < keyCount && compareKey(end, p, prefixOnly = true) == 0) end++
        return lo until end
    }

    /** Key [k] compared with [bytes]; [prefixOnly]: 0 if it starts with them */
    private fun compareKey(k: Int, bytes: ByteArray, prefixOnly: Boolean): Int {
        val at = keyBytesAt + buffer.getInt(keysAt + 12 * k)
        val length = keyLength(k)
        for (i in 0 until minOf(length, bytes.size)) {
            val d = (buffer.get(at + i).toInt() and 0xff) - (bytes[i].toInt() and 0xff)
            if (d != 0) return d
        }
        return if (prefixOnly && length >= bytes.size) 0 else length - bytes.size
    }

    private class Record(
        val jpn: Int,
        val eng: Int,
        val text: String,
        val translation: String,
        val furigana: String,
        val audio: Int,
        val audioAuthor: String,
        val audioLicense: String,
        val starts: IntArray,
        val lengths: IntArray,
    )

    /** The last blocks read, by number */
    private val blocks = object : LinkedHashMap<Int, Array<Record>>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Int, Array<Record>>) = size > CACHED_BLOCKS
    }

    private fun record(sentence: Int): Record {
        val block = sentence / BLOCK
        val records = synchronized(blocks) { blocks[block] } ?: readBlock(block).also { synchronized(blocks) { blocks[block] = it } }
        return records[sentence % BLOCK]
    }

    private fun readBlock(block: Int): Array<Record> {
        val start = buffer.getLong(blocksAt + 8 * block).toInt()
        val end = buffer.getLong(blocksAt + 8 * (block + 1)).toInt()
        val compressed = ByteArray(end - start)
        buffer.duplicate().apply { position(dataAt + start) }.get(compressed)
        val inflater = Inflater(true)
        val out = ByteArrayOutputStream(compressed.size * 4)
        try {
            inflater.setInput(compressed)
            val chunk = ByteArray(16 * 1024)
            while (!inflater.finished()) {
                val n = inflater.inflate(chunk)
                if (n == 0 && (inflater.needsInput() || inflater.needsDictionary())) break
                out.write(chunk, 0, n)
            }
        } finally {
            inflater.end()
        }
        val r = Reader(out.toByteArray())
        val count = minOf(BLOCK, sentences - block * BLOCK)
        return Array(count) {
            val jpn = r.varint()
            val eng = r.varint()
            val text = r.string()
            val translation = r.string()
            val furigana = r.string()
            val audio = r.varint()
            val author = if (audio > 0) r.string() else ""
            val license = if (audio > 0) r.string() else ""
            val tokens = r.varint()
            val starts = IntArray(tokens)
            val lengths = IntArray(tokens)
            for (t in 0 until tokens) {
                starts[t] = r.varint() - 1
                lengths[t] = r.varint()
            }
            Record(jpn, eng, text, translation, furigana, audio, author, license, starts, lengths)
        }
    }

    private fun example(posting: Long): Example {
        val record = record(sentence(posting))
        val token = ((posting ushr 16) and 0xff).toInt()
        val start = record.starts.getOrElse(token) { -1 }
        val word = if (start < 0) null else start until start + record.lengths[token]
        val credit = buildString {
            append("<a href=\"https://tatoeba.org/sentences/show/").append(record.jpn).append("\">Tatoeba #").append(record.jpn).append("</a> (")
                .append(SENTENCE_LICENSE).append(")")
            if (record.audio > 0) append(" · audio: ").append(Html.escape(listOf(record.audioAuthor, record.audioLicense).filter { it.isNotEmpty() }.joinToString(", ")))
        }
        return Example(
            ExampleSentences.TATOEBA, record.text, word,
            record.furigana.takeIf { it.isNotEmpty() }?.let(ExampleSentences::ankiFurigana).orEmpty(),
            record.translation,
            if (record.audio > 0) "https://api.tatoeba.org/v1/audios/${record.audio}/file" else null,
            null, credit, "hiroi_tatoeba_${record.jpn}",
        )
    }

    private class Reader(private val bytes: ByteArray) {
        var at = 0
        fun varint(): Int {
            var v = 0
            var shift = 0
            while (true) {
                val b = bytes[at++].toInt() and 0xff
                v = v or ((b and 0x7f) shl shift)
                if (b < 0x80) return v
                shift += 7
            }
        }

        fun string(): String {
            val n = varint()
            return String(bytes, at, n, Charsets.UTF_8).also { at += n }
        }
    }

    /** One of examples.utf's index line's words: the word as written, its reading if given, the form the sentence has, whether checked */
    internal data class Token(val headword: String, val reading: String?, val surface: String, val checked: Boolean) {
        /**
         * The particle the index line puts in the word's form ({十分に}, {生の}), which is the
         * particle after it; null if there's none. The word without it is the rest of the form.
         */
        val particle: String? by lazy {
            val stems = listOfNotNull(headword, reading, reading?.let(Japanese::toKatakana)).filter { it.isNotEmpty() && it.length < surface.length }
            stems.firstNotNullOfOrNull { stem -> surface.takeIf { it.startsWith(stem) }?.substring(stem.length)?.takeIf { it in PARTICLES } }
        }

        /** How long the word itself is in the sentence: its form without [particle] */
        val wordLength: Int get() = surface.length - (particle?.length ?: 0)
    }

    companion object {
        private const val MAGIC = 0x48584331 // HXC1
        private const val VERSION = 1

        /** Sentences per deflated block */
        const val BLOCK = 64
        private const val CACHED_BLOCKS = 64

        private const val CHECKED = 1L shl 14
        private const val AUDIO = 1L shl 15

        /** The license of Tatoeba's sentences unless one says otherwise, as the Tanaka Corpus's are */
        const val SENTENCE_LICENSE = "CC BY 2.0 FR"

        /**
         * What a word's examples are grouped by, when it comes right after the word: the
         * particles, and the copula, as examples.utf's index lines write them. Their order is
         * part of the file format ([VERSION]).
         */
        val PARTICLES = listOf(
            "は", "が", "を", "に", "で", "と", "の", "も", "へ", "や", "か", "から", "まで", "より", "など", "って",
            "だけ", "しか", "ばかり", "ね", "よ", "な", "だ", "です",
        )

        /** Where to get the files [build] reads */
        const val EXAMPLES_URL = "https://www.edrdg.org/pub/Nihongo/examples.utf.gz"
        const val FURIGANA_URL = "https://downloads.tatoeba.org/exports/per_language/jpn/jpn_transcriptions.tsv.bz2"
        const val AUDIO_URL = "https://downloads.tatoeba.org/exports/per_language/jpn/jpn_sentences_with_audio.tsv.bz2"

        fun open(file: File): ExampleCorpus = ExampleCorpus(file)

        /** The sentences the phone has, which Tatoeba's examples come from instead of its website; null if it hasn't any. Set by the app. */
        @Volatile
        var installed: ExampleCorpus? = null

        /** A posting's group: the index of [PARTICLES] (plus one) right after its word, or [before] it; 0 for none */
        private fun group(posting: Long, before: Boolean): Int = ((posting ushr (if (before) 48 else 8)) and 0x3f).toInt()

        private fun sentence(posting: Long): Int = ((posting ushr 24) and 0xffffff).toInt()

        private val TOKEN = Regex("""^([^(\[{~]+)(?:\(([^)]*)\))?(?:\[(\d+)\])?(?:\{([^}]*)\})?(~)?$""")

        /** examples.utf's index line (without "B: ") as its words */
        internal fun tokens(line: String): List<Token> = line.split(' ').filter { it.isNotEmpty() }.mapNotNull { t ->
            val m = TOKEN.matchEntire(t) ?: return@mapNotNull null
            val headword = m.groupValues[1]
            // (#1234567) tells JMdict entries apart; it's no reading
            val reading = m.groupValues[2].takeIf { it.isNotEmpty() && !it.startsWith("#") }
            Token(headword, reading, m.groupValues[4].ifEmpty { headword }, m.groupValues[5].isNotEmpty())
        }

        /** Where each of [tokens] is in [text], in order: its start, -1 if it isn't found near where the one before ends */
        internal fun positions(text: String, tokens: List<Token>): IntArray {
            var cursor = 0
            return IntArray(tokens.size) { i ->
                val at = text.indexOf(tokens[i].surface, cursor)
                if (at < 0 || at - cursor > NEAR) -1 else at.also { cursor = at + tokens[i].surface.length }
            }
        }

        /** How far after the word before a word may start: words the index line leaves out are between */
        private const val NEAR = 12

        /** Tatoeba's furigana ([食|た]べる) as text, which is the sentence if they're its furigana */
        internal fun plainFurigana(furigana: String) = Regex("""\[([^|\]]+)(\|[^\]]*)]""").replace(furigana) { it.groupValues[1] }

        /**
         * Builds the file at [out] from examples.utf ([examples] opens it, uncompressed: it's read
         * twice), Tatoeba's furigana ([furigana], its jpn_transcriptions.tsv) and its list of
         * recordings ([audio], jpn_sentences_with_audio.tsv), both optional; [progress] gets the
         * share done (0–1) now and then. Returns how many sentences it has.
         */
        fun build(examples: () -> InputStream, furigana: InputStream?, audio: InputStream?, out: File, progress: (Float) -> Unit = {}): Int {
            // The sentences' Tatoeba numbers, to keep only their furigana
            val ids = HashMap<Int, Int>()
            pairs(examples) { jpn, _, _, _, _ -> ids.putIfAbsent(jpn, ids.size) }
            progress(0.1f)

            // Recordings that may be used outside Tatoeba (with a license): their number, who made them, the license
            class Recording(val id: Int, val author: String, val license: String)
            val recordings = HashMap<Int, Recording>()
            audio?.bufferedReader()?.useLines { lines ->
                for (line in lines) {
                    val c = line.split('\t')
                    val jpn = c.getOrNull(0)?.toIntOrNull() ?: continue
                    val license = c.getOrNull(3)?.takeIf { it.isNotEmpty() && it != "\\N" } ?: continue
                    val id = c.getOrNull(1)?.toIntOrNull() ?: continue
                    if (jpn in ids && jpn !in recordings) recordings[jpn] = Recording(id, c.getOrNull(2).orEmpty().takeIf { it != "\\N" }.orEmpty(), license)
                }
            }

            // Furigana, kept as UTF-8 in one array: each sentence's start and end in it
            val rubyBytes = ByteArrayOutputStream()
            val rubyAt = IntArray(ids.size) { -1 }
            val rubyEnd = IntArray(ids.size)
            furigana?.bufferedReader()?.useLines { lines ->
                for (line in lines) {
                    val c = line.split('\t')
                    if (c.size < 5 || c[2] != "Hrkt") continue
                    val index = c[0].toIntOrNull()?.let { ids[it] } ?: continue
                    val bytes = c[4].toByteArray(Charsets.UTF_8)
                    rubyAt[index] = rubyBytes.size()
                    rubyBytes.write(bytes)
                    rubyEnd[index] = rubyBytes.size()
                }
            }
            val ruby = rubyBytes.toByteArray()
            progress(0.4f)

            // The sentences, in blocks, and each key's postings
            val postings = HashMap<String, LongList>()
            val data = File(out.path + ".data")
            val blockOffsets = ArrayList<Long>().apply { add(0L) }
            var count = 0
            DataOutputStream(data.outputStream().buffered()).use { dataOut ->
                val block = ByteArrayOutputStream()
                val deflater = Deflater(9, true)
                fun flush() {
                    if (block.size() == 0) return
                    deflater.reset()
                    deflater.setInput(block.toByteArray())
                    deflater.finish()
                    val chunk = ByteArray(64 * 1024)
                    var written = 0L
                    while (!deflater.finished()) {
                        val n = deflater.deflate(chunk)
                        dataOut.write(chunk, 0, n)
                        written += n
                    }
                    blockOffsets += blockOffsets.last() + written
                    block.reset()
                }
                val total = ids.size.coerceAtLeast(1)
                try {
                    pairs(examples) { jpn, eng, text, translation, index ->
                        if (count >= MAX_SENTENCES) return@pairs
                        val tokens = tokens(index).take(MAX_TOKENS)
                        val starts = positions(text, tokens)
                        val furiganaText = ids[jpn]?.let { i -> if (rubyAt[i] < 0) null else String(ruby, rubyAt[i], rubyEnd[i] - rubyAt[i], Charsets.UTF_8) }
                            ?.takeIf { plainFurigana(it) == text }.orEmpty()
                        val recording = recordings[jpn]
                        block.varint(jpn).varint(eng).string(text).string(translation).string(furiganaText).varint(recording?.id ?: 0)
                        if (recording != null) block.string(recording.author).string(recording.license)
                        block.varint(tokens.size)
                        for (t in tokens.indices) block.varint(starts[t] + 1).varint(tokens[t].wordLength)

                        for ((t, token) in tokens.withIndex()) {
                            val after = particleAfter(tokens, starts, t)
                            val before = particleBefore(tokens, starts, t)
                            val posting = (before.toLong() shl 48) or (count.toLong() shl 24) or (t.toLong() shl 16) or
                                (if (recording != null) AUDIO else 0L) or (if (token.checked) CHECKED else 0L) or
                                (after.toLong() shl 8) or text.length.coerceAtMost(255).toLong()
                            val reading = token.reading?.let(Japanese::toHiragana)
                            postings.getOrPut("W" + token.headword + "\t" + reading.orEmpty(), ::LongList).add(posting)
                            // Read so, written in kana: found by the reading too (した for 為る)
                            val kanaReading = reading ?: token.headword.takeIf(Japanese::isKanaOnly)?.let(Japanese::toHiragana)
                            if (kanaReading != null && Japanese.isKanaOnly(token.surface)) postings.getOrPut("R$kanaReading", ::LongList).add(posting)
                        }
                        count++
                        if (count % BLOCK == 0) flush()
                        if (count % 5000 == 0) progress(0.4f + 0.5f * count / total)
                    }
                    flush()
                } finally {
                    deflater.end()
                }
            }

            // The file: header, block offsets, keys (sorted as bytes), their names, postings, then the blocks
            val keys = postings.keys.map { it.toByteArray(Charsets.UTF_8) }.sortedWith { a, b -> compareBytes(a, b) }
            val keyBytes = keys.sumOf { it.size }
            val postingCount = postings.values.sumOf { it.size }
            val writing = File(out.path + ".writing")
            try {
                DataOutputStream(writing.outputStream().buffered(1 shl 16)).use { o ->
                    o.writeInt(MAGIC)
                    o.writeInt(VERSION)
                    o.writeInt(count)
                    o.writeInt(blockOffsets.size - 1)
                    o.writeInt(keys.size)
                    o.writeInt(keyBytes)
                    o.writeInt(postingCount)
                    for (offset in blockOffsets) o.writeLong(offset)
                    var keyAt = 0
                    var postingAt = 0
                    for (key in keys) {
                        val list = postings.getValue(String(key, Charsets.UTF_8))
                        o.writeInt(keyAt)
                        o.writeInt(postingAt)
                        o.writeInt(list.size)
                        keyAt += key.size
                        postingAt += list.size
                    }
                    for (key in keys) o.write(key)
                    for (key in keys) postings.getValue(String(key, Charsets.UTF_8)).forEach(o::writeLong)
                    data.inputStream().use { it.copyTo(o) }
                }
                if (out.exists() && !out.delete() || !writing.renameTo(out)) throw IOException("Couldn't move ${out.name} into place")
            } finally {
                data.delete()
                writing.delete()
            }
            progress(1f)
            return count
        }

        /** The index of [PARTICLES] (plus one) of the particle right after word [t] of [tokens], in its form or the next word; 0 if there's none */
        private fun particleAfter(tokens: List<Token>, starts: IntArray, t: Int): Int {
            tokens[t].particle?.let { return PARTICLES.indexOf(it) + 1 }
            if (starts[t] < 0 || t + 1 >= tokens.size) return 0
            if (starts[t + 1] != starts[t] + tokens[t].surface.length) return 0
            return PARTICLES.indexOf(tokens[t + 1].surface) + 1
        }

        /** The index of [PARTICLES] (plus one) of the particle right before word [t] of [tokens]: the word before, or the end of its form; 0 if there's none */
        private fun particleBefore(tokens: List<Token>, starts: IntArray, t: Int): Int {
            if (starts[t] < 0 || t == 0 || starts[t - 1] < 0) return 0
            val previous = tokens[t - 1]
            if (starts[t - 1] + previous.surface.length != starts[t]) return 0
            return PARTICLES.indexOf(previous.particle ?: previous.surface) + 1
        }

        /** Each sentence pair of examples.utf: its Tatoeba numbers (Japanese, English), the sentence, its translation and its index line */
        private fun pairs(examples: () -> InputStream, each: (jpn: Int, eng: Int, text: String, translation: String, index: String) -> Unit) {
            examples().use { input ->
                val reader = BufferedReader(input.reader(Charsets.UTF_8), 1 shl 16)
                var a: String? = null
                while (true) {
                    val line = reader.readLine() ?: break
                    when {
                        line.startsWith("A: ") -> a = line.substring(3)
                        line.startsWith("B: ") && a != null -> {
                            val pair = a
                            a = null
                            val tab = pair.indexOf('\t')
                            val id = pair.lastIndexOf("#ID=")
                            if (tab < 0 || id < tab) continue
                            val (eng, jpn) = pair.substring(id + 4).split('_').map { it.toIntOrNull() ?: -1 }.let { (it.getOrNull(0) ?: -1) to (it.getOrNull(1) ?: -1) }
                            if (jpn < 0) continue
                            each(jpn, eng, pair.substring(0, tab), pair.substring(tab + 1, id), line.substring(3))
                        }
                    }
                }
            }
        }

        private const val MAX_TOKENS = 255

        /** Sentences a file can have: their number has 24 bits of a posting */
        private const val MAX_SENTENCES = 1 shl 24

        private fun compareBytes(a: ByteArray, b: ByteArray): Int {
            for (i in 0 until minOf(a.size, b.size)) {
                val d = (a[i].toInt() and 0xff) - (b[i].toInt() and 0xff)
                if (d != 0) return d
            }
            return a.size - b.size
        }

        private fun ByteArrayOutputStream.varint(value: Int): ByteArrayOutputStream {
            var v = value
            while (v >= 0x80) {
                write((v and 0x7f) or 0x80)
                v = v ushr 7
            }
            write(v)
            return this
        }

        private fun ByteArrayOutputStream.string(s: String): ByteArrayOutputStream {
            val bytes = s.toByteArray(Charsets.UTF_8)
            varint(bytes.size)
            write(bytes)
            return this
        }
    }

    /** A growable list of longs */
    private class LongList {
        private var items = LongArray(4)
        var size = 0
            private set

        fun add(v: Long) {
            if (size == items.size) items = items.copyOf(size * 2)
            items[size++] = v
        }

        fun forEach(action: (Long) -> Unit) {
            for (i in 0 until size) action(items[i])
        }
    }
}
