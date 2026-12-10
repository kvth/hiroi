package io.github.kvth.hiroi.translation

import io.github.kvth.hiroi.settings.MemoryStore
import org.junit.Assert.assertEquals
import org.junit.Test

class TranslatePageTest {
    @Test
    fun theLanguageTypedSaysWhichWay() {
        assertEquals("ja", TranslateDirection.sourceOf("明日は雨", "en"))
        assertEquals("ja", TranslateDirection.sourceOf("I said すごい", "en"))
        assertEquals("en", TranslateDirection.sourceOf("It will rain tomorrow.", "en"))
        assertEquals("de", TranslateDirection.sourceOf("Morgen regnet es.", "de"))
        assertEquals("ru", TranslateDirection.sourceOf("Завтра дождь", "ru"))
        assertEquals("ko", TranslateDirection.sourceOf("내일 비가 와요", "ko"))
        // Kanji alone are Japanese, unless the other language is Chinese; with kana, Japanese anyway
        assertEquals("ja", TranslateDirection.sourceOf("東京", "en"))
        assertEquals("zh", TranslateDirection.sourceOf("我喜欢猫", "zh"))
        assertEquals("ja", TranslateDirection.sourceOf("猫が好き", "zh"))
        // Nothing to tell by: Japanese
        assertEquals("ja", TranslateDirection.sourceOf("", "en"))
        assertEquals("ja", TranslateDirection.sourceOf("123 ・", "en"))
    }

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
