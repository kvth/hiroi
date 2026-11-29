package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.settings.MemoryStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FoundUpdatesTest {
    private val jitendex = DictionaryInfo(1, "Jitendex.org [2026-10-03]", "2026.10.03.0", terms = 1, meta = 0, kanji = 0)
    private val jmdict = DictionaryInfo(2, "JMdict", "JMdict.2026-11-15", terms = 1, meta = 0, kanji = 0)
    private val jitendexUpdate = DictionaryUpdates.Update("2026.11.05.0", "https://example.com/jitendex.zip")
    private val jmdictUpdate = DictionaryUpdates.Update("JMdict.2026-11-22", "https://example.com/jmdict.zip")

    @Test
    fun keepsUpdatesUntilTheyreInstalled() {
        val store = MemoryStore()
        FoundUpdates(store).record(listOf(jitendex, jmdict), mapOf(jitendex to jitendexUpdate, jmdict to jmdictUpdate), all = true, now = 1000)
        // Read again, as after a restart
        val found = FoundUpdates(store)
        assertEquals(mapOf(1L to jitendexUpdate, 2L to jmdictUpdate), found.pending(listOf(jitendex, jmdict)))
        found.remove(1)
        assertEquals(mapOf(2L to jmdictUpdate), found.pending(listOf(jitendex, jmdict)))
        assertEquals(1000L, found.checked)
    }

    @Test
    fun dropsUpdatesOfDictionariesThatChangedOrAreGone() {
        val found = FoundUpdates(MemoryStore())
        found.record(listOf(jitendex, jmdict), mapOf(jitendex to jitendexUpdate, jmdict to jmdictUpdate), all = true, now = 1000)
        // Jitendex imported again in its new version, JMdict deleted
        assertEquals(emptyMap<Long, DictionaryUpdates.Update>(), found.pending(listOf(jitendex.copy(revision = "2026.11.05.0"))))
    }

    @Test
    fun aCheckOfOneDictionaryReplacesOnlyItsUpdate() {
        val found = FoundUpdates(MemoryStore())
        found.record(listOf(jitendex, jmdict), mapOf(jitendex to jitendexUpdate, jmdict to jmdictUpdate), all = true, now = 1000)
        found.record(listOf(jmdict), emptyMap(), all = false, now = 5000)
        assertEquals(mapOf(1L to jitendexUpdate), found.pending(listOf(jitendex, jmdict)))
        // Not a check of all of them, so not the weekly one
        assertEquals(1000L, found.checked)
    }

    @Test
    fun theWeeklyCheckIsDueAWeekAfterTheLast() {
        val found = FoundUpdates(MemoryStore())
        assertTrue(found.due(0))
        val now = 1_800_000_000_000L
        found.record(listOf(jitendex), emptyMap(), all = true, now = now)
        assertFalse(found.due(now + FoundUpdates.WEEK - 1))
        assertTrue(found.due(now + FoundUpdates.WEEK))
        // The clock set back before the last check
        assertTrue(found.due(now - 1))
    }
}
