package io.github.kvth.hiroi

import io.github.kvth.hiroi.SentenceParsing.Terminator
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

class SentenceParsingTest {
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
