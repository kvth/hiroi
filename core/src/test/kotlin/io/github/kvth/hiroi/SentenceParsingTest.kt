package io.github.kvth.hiroi

import io.github.kvth.hiroi.SentenceParsing.Terminator
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

class SentenceParsingTest {
    private fun SentenceParsing.of(text: String, word: String): String {
        val start = text.indexOf(word)
        val (s, e) = sentence(text, start, start + word.length)
        return text.substring(s, e)
    }

    @Test
    fun linesOnlyOrNothing() {
        val text = "昨日は晴れ。今日は雨だ。\n明日は？"
        assertEquals("昨日は晴れ。今日は雨だ。", SentenceParsing(mode = "newlines").of(text, "今日"))
        assertEquals(text, SentenceParsing(mode = "none").of(text, "今日"))
        // Line breaks don't end it
        assertEquals("今日は\n明日は？", SentenceParsing(mode = "custom-no-newlines").of("今日は\n明日は？いや", "明日"))
    }

    @Test
    fun charactersOfOnesOwn() {
        // 、 ends a sentence too; ？ is turned off
        val parsing = SentenceParsing(characters = SentenceParsing.DEFAULT_CHARACTERS.map { if (it.character1 == '？') it.copy(enabled = false) else it } + Terminator('、'))
        assertEquals("昨日は？今日は、", parsing.of("昨日は？今日は、雨だ。", "今日"))
        assertEquals("雨だ。", parsing.of("昨日は？今日は、雨だ。", "雨"))
        // A quote that's part of the sentence
        val quotes = SentenceParsing(characters = listOf(Terminator('「', '」', includeAtStart = true, includeAtEnd = true), Terminator('。')))
        assertEquals("「行くぞ！」", quotes.of("彼は「行くぞ！」と叫んだ。", "行く"))
        // An ending character the sentence after it starts with, as Spanish ¿
        val spanish = SentenceParsing(characters = listOf(Terminator('¿', includeAtStart = true, includeAtEnd = false), Terminator('?')))
        assertEquals("¿Qué?", spanish.of("Hola. ¿Qué?", "Qué"))
    }

    @Test
    fun scansAsFarAsTheExtent() {
        // As Yomitan, [extent] before the word and twice that less what was before it after the word
        assertEquals("い猫は", SentenceParsing(scanExtent = 1).of("黒い猫はいる。", "猫"))
        assertEquals("黒い猫はい", SentenceParsing(scanExtent = 2).of("黒い猫はいる。", "猫"))
        assertEquals("猫", SentenceParsing(scanExtent = 0).of("黒い猫はいる。", "猫"))
    }

    @Test
    fun readsYomitansSettings() {
        val yomitan = JSONObject(
            """{"scanExtent": 50, "terminationCharacterMode": "custom-no-newlines", "terminationCharacters": [
                {"enabled": true, "character1": "「", "character2": "」", "includeCharacterAtStart": false, "includeCharacterAtEnd": false},
                {"enabled": false, "character1": "。", "character2": null, "includeCharacterAtStart": false, "includeCharacterAtEnd": true}]}""",
        )
        val parsing = SentenceParsing.fromJson(yomitan)
        assertEquals(SentenceParsing(50, "custom-no-newlines", listOf(Terminator('「', '」'), Terminator('。', enabled = false))), parsing)
        assertEquals(parsing, SentenceParsing.fromJson(parsing.toJson().toString()))
        assertEquals(SentenceParsing(), SentenceParsing.fromJson("not json"))
        assertEquals(SentenceParsing(), SentenceParsing.fromJson(SentenceParsing().toJson()))
    }
}
