package io.github.kvth.hiroi.audio

import org.junit.Assert.assertEquals
import org.junit.Test

class SpeechPartsTest {
    @Test
    fun aShortTextIsOnePart() {
        assertEquals(listOf("猫がいる。犬もいる。"), SpeechParts.of("猫がいる。犬もいる。", 10))
    }

    @Test
    fun aLongerOneIsCutAfterItsSentences() {
        assertEquals(listOf("猫がいる。", "犬もいる。", "鳥"), SpeechParts.of("猫がいる。犬もいる。鳥", 5))
        assertEquals(listOf("猫\n", "犬がいる"), SpeechParts.of("猫\n犬がいる", 4))
    }

    @Test
    fun aSentenceTooLongIsCutAnywhereButInsideACharacter() {
        assertEquals(listOf("あいう", "えお"), SpeechParts.of("あいうえお", 3))
        assertEquals(listOf("あい", "𠮟る"), SpeechParts.of("あい𠮟る", 3))
    }
}
