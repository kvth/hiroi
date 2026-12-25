package io.github.kvth.hiroi.dictionary

import org.junit.Assert.assertEquals
import org.junit.Test

class DictionaryKindTest {
    private fun detect(title: String, description: String = "", nameShare: Double = 0.0) = DictionaryKind.detect(title, description, nameShare)

    @Test
    fun titlesTellTheKind() {
        assertEquals(DictionaryKind.NAMES, detect("JMnedict [2026-08-10]"))
        assertEquals(DictionaryKind.ENCYCLOPEDIA, detect("JA Wikipedia [2022-12-01] (v1.6.1)"))
        assertEquals(DictionaryKind.ENCYCLOPEDIA, detect("Pixiv Light [2026-09-11]"))
        assertEquals(DictionaryKind.GRAMMAR, detect("Bunpro Dictionary"))
        assertEquals(DictionaryKind.GRAMMAR, detect("日本語文法辞典(全集)"))
        assertEquals(DictionaryKind.GRAMMAR, detect("どんなときどう使う 日本語表現文型辞典"))
        assertEquals(DictionaryKind.WORDS, detect("Jitendex.org [2026-08-11]", "Jitendex is updated with new content at least once a month."))
        assertEquals(DictionaryKind.WORDS, detect("大辞泉 第二版"))
    }

    @Test
    fun descriptionsAndNameTagsTellTheRest() {
        assertEquals(DictionaryKind.GRAMMAR, detect("毎日のんびり日本語教師", "日本語の文法を解説しています"))
        assertEquals(DictionaryKind.NAMES, detect("Hiragana list", nameShare = 0.9))
        assertEquals(DictionaryKind.WORDS, detect("JMdict", nameShare = 0.01))
        // The title goes first: an encyclopedia whose description mentions grammar stays one
        assertEquals(DictionaryKind.ENCYCLOPEDIA, detect("JA Wikipedia", "abstracts, also of grammar articles"))
    }

    @Test
    fun idsReadBack() {
        for (kind in DictionaryKind.entries) assertEquals(kind, DictionaryKind.of(kind.id))
        assertEquals(null, DictionaryKind.of("other"))
    }
}
