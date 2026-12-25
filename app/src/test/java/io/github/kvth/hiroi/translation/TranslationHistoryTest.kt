package io.github.kvth.hiroi.translation

import io.github.kvth.hiroi.settings.MemoryStore
import org.junit.Assert.assertEquals
import org.junit.Test

class TranslationHistoryTest {

    @Test
    fun historyNewestFirstEachTextOnce() {
        val history = TranslationHistory(MemoryStore())
        history.add(TranslationHistory.Entry("猫", "cat", "ja", "en"))
        history.add(TranslationHistory.Entry("犬", "dog", "ja", "en"))
        history.add(TranslationHistory.Entry("猫", "Cat", "ja", "en"))
        assertEquals(listOf("猫" to "Cat", "犬" to "dog"), history.entries().map { it.text to it.translation })
        // Typed on from 犬: the longer text takes its place
        history.add(TranslationHistory.Entry("犬が好き", "I like dogs", "ja", "en"), replacing = "犬")
        assertEquals(listOf("犬が好き", "猫"), history.entries().map { it.text })
        history.remove("猫")
        assertEquals(listOf("犬が好き"), history.entries().map { it.text })
        repeat(TranslationHistory.MAX + 5) { history.add(TranslationHistory.Entry("$it", "$it", "ja", "en")) }
        assertEquals(TranslationHistory.MAX, history.entries().size)
        history.clear()
        assertEquals(emptyList<TranslationHistory.Entry>(), history.entries())
    }
}
