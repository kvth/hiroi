package io.github.kvth.hiroi.japanese

import org.junit.Test
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull

class WrittenKanjiTest {
    @Test
    fun keepsKanjiAndRadicals() {
        assertEquals("漢", WrittenKanji.of("漢"))
        assertEquals("々", WrittenKanji.of("々"))
        assertEquals("⺅", WrittenKanji.of("⺅"))
        assertEquals("𠮟", WrittenKanji.of("𠮟"))
        assertEquals("㇒", WrittenKanji.of("㇒"))
    }

    @Test
    fun kangxiRadicalsBecomeTheirKanji() {
        assertEquals("口", WrittenKanji.of("⼝"))
        assertEquals("人", WrittenKanji.of("⼈"))
    }

    @Test
    fun kanaThatLookLikeAPartBecomeIt() {
        assertEquals("口", WrittenKanji.of("ロ"))
        assertEquals("八", WrittenKanji.of("ハ"))
        assertEquals("丿", WrittenKanji.of("ノ"))
    }

    @Test
    fun dropsEverythingElse() {
        assertNull(WrittenKanji.of("あ"))
        assertNull(WrittenKanji.of("ア"))
        assertNull(WrittenKanji.of("A"))
        assertNull(WrittenKanji.of("1"))
        assertNull(WrittenKanji.of("。"))
        assertNull(WrittenKanji.of("日月"))
        assertNull(WrittenKanji.of(""))
    }

    @Test
    fun listKeepsOrderWithoutRepeats() {
        assertEquals(listOf("口", "日", "目"), WrittenKanji.of(listOf("口", "ロ", "日", "a", "目", "日本")))
    }
}
