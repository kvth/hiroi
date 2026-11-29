package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.dictionary.TermGroup
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ExampleSentencesTest {
    /** Tatoeba's answer, as it sends it: sentences with their recordings, English translations and furigana */
    private fun tatoeba(vararg sentences: String) = """{"data":[${sentences.joinToString(",")}],"paging":{"total":${sentences.size}}}"""

    private fun tatoebaSentence(id: Int, text: String, furigana: String, audioLicense: String?) = """{
        "id":$id,"text":"$text","lang":"jpn","license":"CC BY 2.0 FR","owner":"tommy_san",
        "audios":[{"id":222120,"author":"yomi","license":${audioLicense?.let { "\"$it\"" } ?: "null"},"download_url":"https://api.tatoeba.org/v1/audio/222120/file"}],
        "translations":[
            {"id":1,"text":"Do you want ice cream? (indirectly)","lang":"eng","is_direct":false},
            {"id":2,"text":"Do you want some ice cream?","lang":"eng","is_direct":true}],
        "transcriptions":[{"script":"Hrkt","text":"$furigana","type":"altscript"}]}"""

    @Test
    fun takesTatoebasShortestSentenceWithTheWordAndAReusableRecording() {
        val json = tatoeba(
            tatoebaSentence(1, "何食べてるの？", "[何|なに][食|た]べてるの？", audioLicense = null),
            tatoebaSentence(3699447, "アイス食べる？", "アイス[食|た]べる？", audioLicense = "CC BY-NC 4.0"),
        )
        // The first one's recording may not be used outside Tatoeba
        val example = ExampleSentences.tatoebaExample(json, "食べる")!!
        assertEquals("アイス食べる？", example.sentence)
        assertEquals("食べる", example.sentence.substring(example.word!!))
        assertEquals("アイス 食[た]べる？", example.furigana)
        assertEquals("Do you want some ice cream?", example.translation)
        assertEquals("https://api.tatoeba.org/v1/audios/222120/file", example.audio)
        assertNull(example.image)
        assertEquals(
            "<a href=\"https://tatoeba.org/sentences/show/3699447\">Tatoeba #3699447</a> (tommy_san, CC BY 2.0 FR) · audio: yomi, CC BY-NC 4.0",
            example.credit,
        )
        assertEquals("hiroi_tatoeba_3699447", example.media)

        // Without a reusable recording anywhere: the shortest sentence, without audio; the word
        // isn't bolded where it's inflected
        val noAudio = ExampleSentences.tatoebaExample(tatoeba(tatoebaSentence(1, "何食べてるの？", "[何|なに][食|た]べてるの？", null)), "食べる")!!
        assertEquals("何食べてるの？", noAudio.sentence)
        assertNull(noAudio.audio)
        assertNull(noAudio.word)
        assertNull(ExampleSentences.tatoebaExample(tatoeba(), "食べる"))
    }

    @Test
    fun turnsTatoebasFuriganaIntoAnkis() {
        assertEquals("日本[にほん]に 行[い]く", ExampleSentences.ankiFurigana("[日本|に|ほん]に[行|い]く"))
    }

    @Test
    fun asksTatoebaForShortSentencesWithTranslations() {
        val url = ExampleSentences.tatoebaUrl("食べる", withAudio = true)
        assertTrue(url, url.startsWith("https://api.tatoeba.org/v1/sentences?lang=jpn&q=%E9%A3%9F%E3%81%B9%E3%82%8B&has_audio=yes&trans:lang=eng"))
        assertTrue(url, "sort=words" in url && "include=audios%2Ctranscriptions" in url)
        assertTrue("has_audio" !in ExampleSentences.tatoebaUrl("食べる", withAudio = false))
    }

    /** Immersion Kit's answer, as it sends it (its media as addresses) */
    private val immersionKit = """{"category_count":{},"examples":[
        {"id":"anime_my_neighbor_totoro_000000172","sentence":"メイ　座って食べなさい。",
         "sentence_with_furigana":"メイ　 座[すわ]って 食[た]べなさい。",
         "word_list":["メイ","　","座っ","て","食べ","なさい","。"],
         "translation":"Mei, sit down and eat!",
         "image":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/My%20Neighbor%20Totoro/media/A-TonariNoTotoro_1_0.25.43.330.jpg",
         "sound":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/My%20Neighbor%20Totoro/media/A-TonariNoTotoro_1_0.25.41.390-0.25.45.270.mp3",
         "matched_indexes":[{"index":4,"length":2}],"title":"my_neighbor_totoro"}]}"""

    @Test
    fun takesImmersionKitsShortestExample() {
        val example = ExampleSentences.immersionKitExample(immersionKit, "食べる")!!
        // The word as Immersion Kit found it, inflected
        assertEquals("食べなさい", example.sentence.substring(example.word!!))
        assertEquals("メイ　 座[すわ]って 食[た]べなさい。", example.furigana)
        assertEquals("Mei, sit down and eat!", example.translation)
        assertTrue(example.audio!!.endsWith("0.25.41.390-0.25.45.270.mp3"))
        assertTrue(example.image!!.endsWith("0.25.43.330.jpg"))
        assertEquals("Immersion Kit · My Neighbor Totoro (anime)", example.credit)
        assertEquals("hiroi_immersionkit_anime_my_neighbor_totoro_000000172", example.media)
        assertNull(ExampleSentences.immersionKitExample("""{"examples":[]}""", "食べる"))
        // A match that takes in the space after the word: the word alone in bold
        val spaced = immersionKit.replace("\"matched_indexes\":[{\"index\":4,\"length\":2}]", "\"matched_indexes\":[{\"index\":0,\"length\":2}]")
        val withSpace = ExampleSentences.immersionKitExample(spaced, "メイ")!!
        assertEquals("メイ", withSpace.sentence.substring(withSpace.word!!))
    }

    private val term = TermGroup("食べる", "たべる", "食べる", emptyList(), emptyList(), emptyList())

    /** Answers Tatoeba's and Immersion Kit's searches, and their files, as they would */
    private fun examples(tatoebaAnswer: String?, immersionKitAnswer: String?, asked: MutableList<String> = mutableListOf()) = ExampleSentences { url ->
        asked += url
        when {
            url.startsWith("https://api.tatoeba.org/v1/sentences") -> tatoebaAnswer?.toByteArray()
            url.startsWith("https://apiv2.immersionkit.com/search") -> immersionKitAnswer?.toByteArray()
            else -> "file at $url".toByteArray()
        }
    }

    @Test
    fun fillsTheExampleFields() {
        val tatoebaAnswer = tatoeba(tatoebaSentence(3699447, "アイス食べる？", "アイス[食|た]べる？", "CC BY-NC 4.0"))
        val data = CardData(term, "", 0, 0, examples = examples(tatoebaAnswer, immersionKit))
        val fields = mapOf(
            "Tatoeba" to "{tatoeba-sentence}|{tatoeba-sentence-translation}",
            "Kit" to "{immersion-kit-sentence}|{immersion-kit-sentence-furigana}|{immersion-kit-sentence-source}",
        )
        val (filled, error) = hiroiMarkers(fields, data)
        assertEquals("アイス<b>食べる</b>？|Do you want some ice cream?", filled["Tatoeba"])
        assertEquals("メイ　座って<b>食べなさい</b>。|メイ　 座[すわ]って 食[た]べなさい。|Immersion Kit · My Neighbor Totoro (anime)", filled["Kit"])
        assertNull(error)
    }

    @Test
    fun takesTheFirstExampleTheSourcesHave() {
        // Tatoeba has none, so Immersion Kit's
        val empty = tatoeba()
        val data = CardData(term, "", 0, 0, examples = examples(empty, immersionKit))
        assertEquals("Mei, sit down and eat!", hiroiMarkers(mapOf("F" to "{example-sentence-translation}"), data).first["F"])
        // In the order of the settings
        val tatoebaFirst = CardData(term, "", 0, 0, examples = examples(tatoeba(tatoebaSentence(1, "アイス食べる？", "", "CC BY-NC 4.0")), immersionKit))
        assertEquals("アイス<b>食べる</b>？", hiroiMarkers(mapOf("F" to "{example-sentence}"), tatoebaFirst).first["F"])
        val kitFirst = CardData(
            term, "", 0, 0, examples = examples(tatoeba(tatoebaSentence(1, "アイス食べる？", "", "CC BY-NC 4.0")), immersionKit),
            exampleSources = listOf(ExampleSentences.IMMERSION_KIT, ExampleSentences.TATOEBA),
        )
        assertEquals("Mei, sit down and eat!", hiroiMarkers(mapOf("F" to "{example-sentence-translation}"), kitFirst).first["F"])
    }

    @Test
    fun saysWhyThereIsNoExample() {
        val asked = mutableListOf<String>()
        val data = CardData(term, "", 0, 0, examples = examples(tatoeba(), null, asked))
        val (filled, error) = hiroiMarkers(mapOf("A" to "[{tatoeba-sentence}]", "B" to "[{tatoeba-sentence-translation}]", "C" to "[{immersion-kit-sentence}]"), data)
        assertEquals(mapOf("A" to "[]", "B" to "[]", "C" to "[]"), filled)
        // Once for each source; Tatoeba asked for a sentence with a recording, then for one without
        assertEquals("tatoeba-sentence: no example of 食べる in Tatoeba\nimmersion-kit-sentence: Immersion Kit didn't answer", error)
        assertEquals(3, asked.size)
    }

    @Test
    fun storesTheExamplesAudioAndImageInAnki() {
        val stored = mutableListOf<String>()
        val anki = AnkiConnect(null) { body ->
            val request = org.json.JSONObject(body)
            val result: Any = when (request.getString("action")) {
                "storeMediaFile" -> request.getJSONObject("params").getString("filename").also { stored += it }
                "canAddNotes" -> org.json.JSONArray().put(true)
                "addNote" -> 42
                else -> error("unexpected ${request.getString("action")}")
            }
            org.json.JSONObject().put("result", result).put("error", org.json.JSONObject.NULL).toString()
        }
        val format = CardFormat(
            deck = "Mining", model = "Vocab",
            fields = linkedMapOf("Word" to "{expression}", "Audio" to "{example-sentence-audio}", "Image" to "{immersion-kit-sentence-image}"),
        )
        val renderer = NoteRenderer { data, _, _ -> RenderedNote(hiroiMarkers(format.fields, data).first, emptyList(), org.json.JSONArray()) }
        val data = CardData(term, "", 0, 0, examples = examples(tatoeba(tatoebaSentence(3699447, "アイス食べる？", "", "CC BY-NC 4.0")), immersionKit))
        var fields: Map<String, String> = emptyMap()
        CardCreator(format, anki, NoteRenderer { d, r, m -> renderer.render(d, r, m).also { fields = it.fields } }).add(data, null)
        // Tatoeba's recording (the first example's), Immersion Kit's screenshot
        assertEquals(listOf("hiroi_tatoeba_3699447.mp3", "hiroi_immersionkit_anime_my_neighbor_totoro_000000172.jpg"), stored)
        assertEquals("[sound:hiroi_tatoeba_3699447.mp3]", fields["Audio"])
        assertEquals("<img src=\"hiroi_immersionkit_anime_my_neighbor_totoro_000000172.jpg\">", fields["Image"])
    }
}
