package io.github.kvth.hiroi.stats

import java.io.File
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.util.concurrent.CopyOnWriteArrayList

/**
 * A word of the [LookupHistory]: how often it was looked up, when first and last, and how many
 * cards were added for it. A word cards were added for but that was never looked up has the
 * time of its first card as [first] and [last].
 */
data class WordStats(val word: String, val reading: String, val lookups: Int, val first: Long, val last: Long, val cards: Int)

/** Lookups, the different words looked up and the cards added in a period */
data class PeriodStats(val lookups: Int, val words: Int, val cards: Int)

/**
 * The words looked up and the cards added, in a file of one line per event, so recording one
 * only appends a line: its time, L (looked up) or C (card added), the word in its dictionary
 * form and its reading, separated by tabs. Unreadable lines are skipped. Read the first time
 * it's asked; safe to use from any thread.
 */
class LookupHistory(private val file: File) {

    private class Event(val time: Long, val card: Boolean, val word: String)

    /** A line of the file */
    private class Line(val time: Long, val card: Boolean, val word: String, val reading: String) {
        val key get() = "$time\t$card\t$word"

        override fun toString() = "$time\t${if (card) 'C' else 'L'}\t$word\t$reading"
    }

    private var loaded = false
    private val events = ArrayList<Event>()
    private val words = LinkedHashMap<String, WordStats>()

    /** Called after each lookup or card recorded, on the thread that recorded it */
    val listeners = CopyOnWriteArrayList<() -> Unit>()

    fun lookedUp(word: String, reading: String, time: Long = System.currentTimeMillis()) = record(word, reading, card = false, time)

    fun cardAdded(word: String, reading: String, time: Long = System.currentTimeMillis()) = record(word, reading, card = true, time)

    private fun record(word: String, reading: String, card: Boolean, time: Long) {
        val w = clean(word)
        if (w.isEmpty()) return
        val r = clean(reading)
        synchronized(this) {
            load()
            add(Event(time, card, w), r)
            runCatching {
                file.parentFile?.mkdirs()
                file.appendText("$time\t${if (card) 'C' else 'L'}\t$w\t$r\n")
            }
        }
        listeners.forEach { it() }
    }

    /** [word]'s stats, null if it was never looked up or added */
    @Synchronized
    fun stats(word: String): WordStats? {
        load()
        return words[word]
    }

    /** Every word, most looked up first, then the one looked up last */
    @Synchronized
    fun words(): List<WordStats> {
        load()
        return words.values.sortedWith(compareByDescending<WordStats> { it.lookups }.thenByDescending { it.last })
    }

    /** The words looked up at least [min] times that no card was added for */
    @Synchronized
    fun lookedUpAtLeast(min: Int): Map<String, WordStats> {
        load()
        return words.filterValues { it.lookups >= min && it.cards == 0 }
    }

    /** Lookups, words and cards on the [days] days up to [today] (today itself included); all of them for null */
    @Synchronized
    fun period(days: Int?, today: LocalDate = LocalDate.now(), zone: ZoneId = ZoneId.systemDefault()): PeriodStats {
        load()
        val from = days?.let { today.minusDays(it - 1L).atStartOfDay(zone).toInstant().toEpochMilli() } ?: Long.MIN_VALUE
        var lookups = 0
        var cards = 0
        val looked = HashSet<String>()
        for (event in events) {
            if (event.time < from) continue
            if (event.card) {
                cards++
            } else {
                lookups++
                looked += event.word
            }
        }
        return PeriodStats(lookups, looked.size, cards)
    }

    /** Forgets every lookup and card */
    @Synchronized
    fun clear() {
        events.clear()
        words.clear()
        loaded = true
        file.delete()
        listeners.forEach { it() }
    }

    /** The file's text: every lookup and card */
    @Synchronized
    fun text(): String = if (file.exists()) file.readText() else ""

    /**
     * The lookups and cards of [text] (as [text] gives them) added to these, those already here
     * (the same time, kind and word) once; how many were new.
     */
    fun merge(text: String): Int {
        val added = synchronized(this) {
            load()
            val lines = LinkedHashMap<String, Line>()
            if (file.exists()) file.forEachLine { line -> parse(line)?.let { lines.putIfAbsent(it.key, it) } }
            val before = lines.size
            text.lineSequence().forEach { line -> parse(line)?.let { lines.putIfAbsent(it.key, it) } }
            val added = lines.size - before
            if (added > 0) {
                val sorted = lines.values.sortedBy { it.time }
                file.parentFile?.mkdirs()
                val temp = File(file.path + ".new")
                temp.bufferedWriter().use { out -> sorted.forEach { out.write(it.toString()); out.write("\n") } }
                if (!temp.renameTo(file)) {
                    file.delete()
                    temp.renameTo(file)
                }
                events.clear()
                words.clear()
                sorted.forEach { add(Event(it.time, it.card, it.word), it.reading) }
            }
            added
        }
        if (added > 0) listeners.forEach { it() }
        return added
    }

    private fun add(event: Event, reading: String) {
        events += event
        val old = words[event.word]
        words[event.word] = when {
            old == null -> WordStats(event.word, reading, if (event.card) 0 else 1, event.time, event.time, if (event.card) 1 else 0)
            event.card -> old.copy(reading = reading.ifEmpty { old.reading }, cards = old.cards + 1)
            // The first lookup of a word only carded so far
            old.lookups == 0 -> old.copy(reading = reading.ifEmpty { old.reading }, lookups = 1, first = event.time, last = event.time)
            else -> old.copy(
                reading = reading.ifEmpty { old.reading },
                lookups = old.lookups + 1,
                first = minOf(old.first, event.time),
                last = maxOf(old.last, event.time),
            )
        }
    }

    private fun load() {
        if (loaded) return
        loaded = true
        if (!file.exists()) return
        runCatching {
            file.forEachLine { text -> parse(text)?.let { add(Event(it.time, it.card, it.word), it.reading) } }
        }
    }

    private fun clean(text: String) = text.replace(Regex("[\t\r\n]"), " ").trim()

    companion object {
        /** A line of the file; null if it can't be read */
        private fun parse(line: String): Line? {
            val parts = line.split('\t')
            val time = parts.getOrNull(0)?.toLongOrNull() ?: return null
            val card = when (parts.getOrNull(1)) {
                "L" -> false
                "C" -> true
                else -> return null
            }
            val word = parts.getOrNull(2)?.takeIf { it.isNotEmpty() } ?: return null
            return Line(time, card, word, parts.getOrNull(3).orEmpty())
        }

        /** The lookups, different words looked up and cards in [text], as [LookupHistory.text] gives it */
        fun summary(text: String): PeriodStats {
            val lines = text.lineSequence().mapNotNull(::parse).toList()
            return PeriodStats(lines.count { !it.card }, lines.filter { !it.card }.map { it.word }.toSet().size, lines.count { it.card })
        }

        /** [time] as a local date */
        fun date(time: Long, zone: ZoneId = ZoneId.systemDefault()): LocalDate = Instant.ofEpochMilli(time).atZone(zone).toLocalDate()
    }
}
