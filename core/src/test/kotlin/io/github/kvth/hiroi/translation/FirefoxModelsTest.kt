package io.github.kvth.hiroi.translation

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FirefoxModelsTest {
    private val desktop = "env.appinfo.OS != 'Android' || env.channel != 'release'"
    private val android = "env.appinfo.OS == 'Android' "
    private val nightly = "env.channel == 'default' || env.channel == 'nightly'"

    /** A model's records as Remote Settings lists them: each file of [types], for [from] → [to] */
    private fun records(from: String, to: String, version: String, filter: String, types: List<String> = listOf("model", "lex", "vocab"), size: Long = 100) =
        types.map { type ->
            JSONObject()
                .put("fromLang", from).put("toLang", to).put("version", version).put("fileType", type)
                .put("name", "$type.$from$to.$version").put("filter_expression", filter)
                .put("attachment", JSONObject().put("size", size).put("hash", "$type-hash").put("location", "main-workspace/translations-models/$from$to$version$type.bin"))
        }

    private fun answer(vararg models: List<JSONObject>) = JSONObject().put("data", JSONArray(models.flatMap { it })).toString()

    @Test
    fun desktopFirefoxsNewestModelForEachPair() {
        val models = FirefoxModels.models(
            answer(
                // Japanese → English: the desktop model, bigger and better than Android's newer one
                records("ja", "en", "2.0", desktop, size = 600),
                records("ja", "en", "2.1", android, size = 400),
                records("ja", "en", "2.0a1", nightly),
                // English → Japanese: two vocabularies, and the newest for all is newer than desktop's
                records("en", "ja", "2.1", desktop, listOf("model", "lex", "srcvocab", "trgvocab")),
                records("en", "ja", "2.3", "", listOf("model", "lex", "srcvocab", "trgvocab")),
                // English → German: 2.10 is newer than 2.9; 2.11 has no shortlist
                records("en", "de", "2.9", ""),
                records("en", "de", "2.10", ""),
                records("en", "de", "2.11", "", listOf("model", "vocab")),
                // Nightly only
                records("en", "xx", "1.0a1", nightly),
            ),
        )
        assertEquals(setOf("ja" to "en", "en" to "ja", "en" to "de"), models.keys)
        val japanese = models.getValue("ja" to "en")
        assertEquals("2.0", japanese.version)
        assertEquals(1800, japanese.size)
        assertEquals("https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/jaen2.0model.bin", japanese.file("model")!!.url)
        assertEquals("model-hash", japanese.file("model")!!.sha256)
        assertNull(japanese.file("srcvocab"))
        assertEquals("2.3", models.getValue("en" to "ja").version)
        assertEquals("trgvocab.enja.2.3", models.getValue("en" to "ja").file("trgvocab")!!.name)
        assertEquals("2.10", models.getValue("en" to "de").version)
    }

    @Test
    fun whatDesktopFirefoxTakes() {
        assertTrue(FirefoxModels.forDesktop(""))
        assertTrue(FirefoxModels.forDesktop(desktop))
        assertFalse(FirefoxModels.forDesktop(android))
        assertFalse(FirefoxModels.forDesktop(nightly))
        assertFalse(FirefoxModels.forDesktop("env.channel == 'default' || env.channel == 'nightly' || env.channel == 'beta'"))
    }

    @Test
    fun mlKitSetUpBeforeIsFirefoxNow() {
        val services = JSONArray("""[{"type":"deepl","url":"","key":"k:fx"},{"type":"mlkit","url":"","key":""}]""")
        assertEquals(listOf("deepl", "firefox"), List(services.length()) { TranslationService.fromJson(services.getJSONObject(it)).type })
    }

    @Test
    fun otherLanguagesGoThroughEnglish() {
        assertEquals(listOf("ja" to "en"), FirefoxModels.pairs("ja", "en"))
        assertEquals(listOf("en" to "ja"), FirefoxModels.pairs("en", "ja"))
        assertEquals(listOf("ja" to "en", "en" to "de"), FirefoxModels.pairs("ja", "de"))
        // The Translate page, into Japanese
        assertEquals(listOf("fr" to "en", "en" to "ja"), FirefoxModels.pairs("fr", "ja"))
        // Hiroi's Chinese is simplified Chinese, Firefox's zh-Hans
        assertEquals(listOf("ja" to "en", "en" to "zh-Hans"), FirefoxModels.pairs("ja", "zh"))
    }
}
