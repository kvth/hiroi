package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.audio.HttpAnswer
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
        // in bold as it's inflected
        val noAudio = ExampleSentences.tatoebaExample(tatoeba(tatoebaSentence(1, "何食べてるの？", "[何|なに][食|た]べてるの？", null)), "食べる")!!
        assertEquals("何食べてるの？", noAudio.sentence)
        assertNull(noAudio.audio)
        assertEquals("食べてる", noAudio.sentence.substring(noAudio.word!!))
        assertNull(ExampleSentences.tatoebaExample(tatoeba(), "食べる"))
    }

    @Test
    fun turnsTatoebasFuriganaIntoAnkis() {
        assertEquals("日本[にほん]に 行[い]く", ExampleSentences.ankiFurigana("[日本|に|ほん]に[行|い]く"))
    }

    @Test
    fun asksTatoebaForShortSentencesWithTranslations() {
        val url = ExampleSentences.tatoebaUrl("食べる", withAudio = true)
        // "食べ", the part its forms share
        assertTrue(url, url.startsWith("https://api.tatoeba.org/v1/sentences?lang=jpn&q=%22%E9%A3%9F%E3%81%B9%22&has_audio=yes&trans:lang=eng"))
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
    fun saysWhyAnExampleSourceFailed() {
        val asked = mutableListOf<String>()
        val data = CardData(term, "", 0, 0, examples = examples(tatoeba(), null, asked))
        val (filled, error) = hiroiMarkers(mapOf("A" to "[{tatoeba-sentence}]", "B" to "[{tatoeba-sentence-translation}]", "C" to "[{immersion-kit-sentence}]"), data)
        assertEquals(mapOf("A" to "[]", "B" to "[]", "C" to "[]"), filled)
        // Once for each source; Tatoeba asked for a sentence with a recording, then one with a recording but no translation, then one without
        // None found is no error (no warning after adding the card); a source that didn't answer is
        assertEquals("immersion-kit-sentence: Immersion Kit didn't answer", error)
        assertEquals(4, asked.size)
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

    @Test
    fun listsEachSourcesExamplesTheBestFirst() {
        // Those with a reusable recording first, and of each, those with the word as it's written
        val json = tatoeba(
            tatoebaSentence(1, "食べる？", "", audioLicense = null),
            tatoebaSentence(2, "何食べてるの？", "", audioLicense = "CC BY 2.0 FR"),
            tatoebaSentence(3, "アイス食べる？", "", audioLicense = "CC BY 2.0 FR"),
        )
        assertEquals(listOf("hiroi_tatoeba_3", "hiroi_tatoeba_2", "hiroi_tatoeba_1"), ExampleSentences.tatoebaExamples(json, "食べる").map { it.media })
        assertEquals(1, ExampleSentences.immersionKitExamples(immersionKit, "食べる").size)
        // Sentences without a recording are only asked for if there are fewer with one than wanted
        val recorded = tatoeba(tatoebaSentence(3, "アイス食べる？", "", "CC BY 2.0 FR"))
        val unrecorded = tatoeba(tatoebaSentence(1, "食べる？", "", null), tatoebaSentence(3, "アイス食べる？", "", null))
        val asked = mutableListOf<String>()
        val sources = ExampleSentences { url -> asked += url; (if ("has_audio" in url) recorded else unrecorded).toByteArray() }
        assertEquals(listOf("hiroi_tatoeba_3"), sources.findAll(ExampleSentences.TATOEBA, "食べる", 1).map { it.media })
        assertEquals(1, asked.size)
        // The same sentence once; the first search's answer kept
        assertEquals(listOf("hiroi_tatoeba_3", "hiroi_tatoeba_1"), sources.findAll(ExampleSentences.TATOEBA, "食べる", 2).map { it.media })
        assertEquals(3, asked.size)
    }

    @Test
    fun asksTatoebaForTheWordsCharactersTogether() {
        // Its search finds each character anywhere (ずに: 静かに): a phrase, the part a word's forms share
        assertEquals("\"ずに\"", ExampleSentences.tatoebaQuery("ずに"))
        assertEquals("\"日本語\"", ExampleSentences.tatoebaQuery("日本語"))
        assertEquals("\"食べ\"", ExampleSentences.tatoebaQuery("食べる"))
        assertEquals("\"高\"", ExampleSentences.tatoebaQuery("高い"))
        assertEquals("\"勉強\"", ExampleSentences.tatoebaQuery("勉強する"))
        // A kana word that inflects shares too little with its forms (あった): its characters, as before
        assertEquals("ある", ExampleSentences.tatoebaQuery("ある"))
        assertEquals("\"1\\/2\"", ExampleSentences.tatoebaQuery("1/2"))
    }

    @Test
    fun leavesOutSentencesWithoutTheWord() {
        // Tatoeba's search found ず and に apart, or in the reading (静[しず]かに); only one has ずに
        val json = tatoeba(
            tatoebaSentence(1, "静かに！", "", "CC BY 2.0 FR"),
            tatoebaSentence(2, "技術はすごいのに見せ方がまずい。", "", "CC BY 2.0 FR"),
            tatoebaSentence(3, "結果を期待せずに待ってた。", "", "CC BY 2.0 FR"),
        )
        val found = ExampleSentences.tatoebaExamples(json, "ずに")
        assertEquals(listOf("hiroi_tatoeba_3"), found.map { it.media })
        assertEquals("ずに", found.single().sentence.substring(found.single().word!!))
        // Immersion Kit's finds ず (as ぬ, so ません's ん too) and に, each anywhere, and in a word of its own (あず|にゃん)
        fun kit(id: Int, sentence: String, words: String, matches: String) = """{"id":"anime_a_$id","sentence":"$sentence",
            "word_list":[${words.split(' ').joinToString(",") { "\"$it\"" }}],"matched_indexes":[$matches],
            "sound":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/A/media/$id.mp3","title":"a"}"""
        val kitJson = """{"examples":[
            ${kit(1, "あ　遅くにすみません", "あ 　 遅く に すみ ませ ん", """{"index":3,"length":1},{"index":6,"length":1}""")},
            ${kit(2, "CADも持たずに", "CAD も 持た ず に", """{"index":3,"length":1},{"index":4,"length":1}""")},
            ${kit(3, "お役に立てずすみません", "お 役 に 立て ず すみ ませ ん", """{"index":4,"length":1},{"index":2,"length":1}""")},
            ${kit(4, "あずにゃん", "あず にゃん", """{"index":0,"length":2}""")}]}"""
        val kitFound = ExampleSentences.immersionKitExamples(kitJson, "ずに")
        assertEquals(listOf("CADも持たずに"), kitFound.map { it.sentence })
        assertEquals("ずに", kitFound.single().sentence.substring(kitFound.single().word!!))
    }

    @Test
    fun findsTheWordInflectedInTheOtherKanaOrAsItsReading() {
        assertEquals("食べちゃった", "えっ…食べちゃったの？".substring(ExampleSentences.wordIn("えっ…食べちゃったの？", "食べる")!!))
        assertEquals("ゴミ", "ゴミを出す".substring(ExampleSentences.wordIn("ゴミを出す", "ごみ")!!))
        assertEquals("あった", "昔あった話".substring(ExampleSentences.wordIn("昔あった話", "有る", "ある")!!))
        assertNull(ExampleSentences.wordIn("昔あった話", "有る"))
        // A single kana is a word too, but not as a reading (木: き in きれい)
        assertEquals(1..1, ExampleSentences.wordIn("猫は好き", "は"))
        assertNull(ExampleSentences.wordIn("きれい", "木", "き"))
    }

    @Test
    fun turnsAnkisFuriganaIntoRubyAsAnkiDoes() {
        assertEquals("アイス<ruby><rb>食</rb><rt>た</rt></ruby>べる？", ExampleSentences.rubyHtml("アイス 食[た]べる？"))
        assertEquals("<ruby><rb>日本</rb><rt>にほん</rt></ruby>", ExampleSentences.rubyHtml("日本[にほん]"))
    }

    @Test
    fun putsSeveralExamplesOfEachSourceInOneField() {
        val tatoebaAnswer = tatoeba(
            tatoebaSentence(3, "アイス食べる？", "アイス[食|た]べる？", "CC BY 2.0 FR"),
            tatoebaSentence(4, "もう食べた？", "", "CC BY 2.0 FR"),
            tatoebaSentence(5, "食べよう。", "", "CC BY 2.0 FR"),
        )
        val data = CardData(term, "", 0, 0, examples = examples(tatoebaAnswer, immersionKit))
        val (filled, error) = hiroiMarkers(mapOf("T" to "{tatoeba-sentences}", "All" to "{example-sentences}"), data)
        assertNull(error)
        // Two of Tatoeba's, as the settings say by default, each in its box
        val tatoebaBoxes = filled["T"]!!
        assertEquals(2, Regex("<div class=\"hiroi-example\" data-source=\"tatoeba\">").findAll(tatoebaBoxes).count())
        assertTrue(tatoebaBoxes, tatoebaBoxes.startsWith(
            "<div class=\"hiroi-example\" data-source=\"tatoeba\"><div class=\"hiroi-example-sentence\" lang=\"ja\">" +
                "アイス<ruby><rb>食</rb><rt>た</rt></ruby>べる？<template class=\"hiroi-example-plain\">アイス<b>食べる</b>？</template></div>" +
                "<div class=\"hiroi-example-translation\">Do you want some ice cream?</div><div class=\"hiroi-example-source\"><a href=\"https://tatoeba.org/sentences/show/3\">",
        ))
        // Without furigana, the sentence as it is, the word in bold as it's inflected
        assertTrue(tatoebaBoxes, "<div class=\"hiroi-example-sentence\" lang=\"ja\">もう<b>食べた</b>？<template" in tatoebaBoxes)
        assertTrue("hiroi_tatoeba_5" !in tatoebaBoxes)
        // Each source's, in their order
        val all = filled["All"]!!
        assertEquals(listOf("tatoeba", "tatoeba", "immersion-kit"), Regex("data-source=\"([a-z-]+)\"").findAll(all).map { it.groupValues[1] }.toList())
        // One of each, if the settings say so
        val one = CardData(term, "", 0, 0, examples = examples(tatoebaAnswer, immersionKit), examplesPerSource = 1)
        assertEquals(1, Regex("hiroi-example\" ").findAll(hiroiMarkers(mapOf("T" to "{tatoeba-sentences}"), one).first["T"]!!).count())
        // None: empty, and no error
        val none = hiroiMarkers(mapOf("T" to "{tatoeba-sentences}"), CardData(term, "", 0, 0, examples = examples(tatoeba(), null)))
        assertEquals("", none.first["T"])
        assertEquals(null, none.second)
    }

    @Test
    fun storesEachListedExamplesAudioOnce() {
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
            fields = linkedMapOf("Word" to "{expression}", "Audio" to "{tatoeba-sentence-audio}", "Examples" to "{example-sentences}"),
        )
        val tatoebaAnswer = tatoeba(tatoebaSentence(3, "アイス食べる？", "", "CC BY 2.0 FR"), tatoebaSentence(4, "もう食べた？", "", "CC BY 2.0 FR"))
        val data = CardData(term, "", 0, 0, examples = examples(tatoebaAnswer, immersionKit))
        var fields: Map<String, String> = emptyMap()
        val renderer = NoteRenderer { d, _, _ -> RenderedNote(hiroiMarkers(format.fields, d).first, emptyList(), org.json.JSONArray()).also { fields = it.fields } }
        CardCreator(format, anki, renderer).add(data, null)
        // The first Tatoeba recording once, though two fields have it; then the second one's, Immersion Kit's recording and screenshot
        assertEquals(
            listOf("hiroi_tatoeba_3.mp3", "hiroi_tatoeba_4.mp3", "hiroi_immersionkit_anime_my_neighbor_totoro_000000172.mp3", "hiroi_immersionkit_anime_my_neighbor_totoro_000000172.jpg"),
            stored.map { it.substringBefore('?') },
        )
        assertEquals("[sound:hiroi_tatoeba_3.mp3]", fields["Audio"])
        val examples = fields["Examples"]!!
        assertTrue(examples, "[sound:hiroi_tatoeba_3.mp3]</div>" in examples && "[sound:hiroi_tatoeba_4.mp3]</div>" in examples)
        assertTrue(examples, "<div class=\"hiroi-example-image image tappable\"><img src=\"hiroi_immersionkit_anime_my_neighbor_totoro_000000172.jpg\"></div>" in examples)
    }

    @Test
    fun prefersTatoebasSentencesWithARecordingThatMayBeUsed() {
        // The search with a translation has only a recording that may not be used (Tatoeba won't
        // send it); one without a translation has one that may: that first, then one without audio
        val translated = tatoeba(tatoebaSentence(1, "健康を損なう。", "", audioLicense = null))
        val untranslated = tatoeba(tatoebaSentence(2, "体を損なう。", "", audioLicense = "CC BY 2.0 FR"))
        val unrecorded = tatoeba(tatoebaSentence(3, "夜更かしは健康を損なう。", "", audioLicense = null))
        val asked = mutableListOf<String>()
        val sources = ExampleSentences { url ->
            asked += url
            when {
                "has_audio" in url && "&trans:lang" in url -> translated
                "has_audio" in url -> untranslated
                else -> unrecorded
            }.toByteArray()
        }
        val found = sources.findAll(ExampleSentences.TATOEBA, "損なう", 2)
        assertEquals(listOf("hiroi_tatoeba_2", "hiroi_tatoeba_1"), found.map { it.media })
        assertEquals("https://api.tatoeba.org/v1/audios/222120/file", found.first().audio)
        // The second search asked for recorded sentences without asking for a translation, but shows it where there is one
        assertTrue(asked[1], "has_audio=yes" in asked[1] && "&trans:lang" !in asked[1] && "showtrans:lang=eng" in asked[1])
        // Two sentences already: none without a recording asked for
        assertEquals(2, asked.size)
    }

    @Test
    fun leavesBracketsAndPunctuationOutOfImmersionKitsWordInBold() {
        // Immersion Kit's match takes in the closing bracket after the word
        val json = """{"examples":[{"id":"anime_hunter_x_hunter_000012345","sentence":"《２匹　仕留め損なった》",
            "sentence_with_furigana":"《２ 匹[ひき]　 仕留[しと]め 損[そこ]なった》","translation":"I missed two.",
            "word_list":["《","２","匹","　","仕留め","損なった","》"],"matched_indexes":[{"index":5,"length":2}],
            "sound":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/Hunter%20x%20Hunter/media/a.mp3","title":"hunter_x_hunter"}]}"""
        val example = ExampleSentences.immersionKitExample(json, "損なう")!!
        assertEquals("損なった", example.sentence.substring(example.word!!))
        val sokonau = TermGroup("損なう", "そこなう", "損なう", emptyList(), emptyList(), emptyList())
        val data = CardData(sokonau, "", 0, 0, examples = examples(tatoeba(), json))
        assertEquals("《２匹　仕留め<b>損なった</b>》", hiroiMarkers(mapOf("F" to "{immersion-kit-sentence}"), data).first["F"])
    }

    @Test
    fun asksImmersionKitForItsMediaAsAddresses() {
        // It ignores showUrlInMedia, as the parameter was called, and sends only the files' names
        val url = ExampleSentences.immersionKitUrl("魔法")
        assertTrue(url, "show_url_in_media=true" in url && "showUrlInMedia" !in url)
    }

    @Test
    fun leavesOutImmersionKitsMediaThatIsntAnAddress() {
        // As it answers without show_url_in_media: only the files' names
        val json = """{"examples":[{"id":"anime_little_witch_academia_000001234","sentence":"魔法が使えない",
            "word_list":["魔法","が","使え","ない"],"translation":"I can't use magic",
            "image":"A-LittleWitchAcademia12_1_0.07.50.135.jpg","sound":"A-LittleWitchAcademia12_1_0.07.48.250-0.07.52.020.mp3",
            "title":"little_witch_academia"}]}"""
        val example = ExampleSentences.immersionKitExample(json, "魔法")!!
        assertNull(example.audio)
        assertNull(example.image)
        // The show from its title and the category from its id, not the file's name
        assertEquals("Immersion Kit · Little Witch Academia (anime)", example.credit)
    }

    @Test
    fun asksAgainWhenTheServerIsBusy() {
        val waits = mutableListOf<Long>()
        fun answers(vararg list: HttpAnswer): (String) -> HttpAnswer { val left = ArrayDeque(list.toList()); return { left.removeFirst() } }
        val ok = HttpAnswer(200, "found".toByteArray(), null)
        // Too many searches in a row (Immersion Kit's 429 asks to wait 10 seconds), then found
        val found = ExampleSentences.retrying("u", answers(HttpAnswer(429, null, 10), ok)) { waits += it }
        assertEquals("found", found?.let { String(it) })
        assertEquals(listOf(10_000L), waits)
        // No answer, a server's problem, and no answer again: given up after two waits
        waits.clear()
        assertNull(ExampleSentences.retrying("u", answers(HttpAnswer(0, null, null), HttpAnswer(503, null, null), HttpAnswer(0, null, null), ok)) { waits += it })
        assertEquals(listOf(1000L, 3000L), waits)
        // No such file: not asked again
        waits.clear()
        assertNull(ExampleSentences.retrying("u", answers(HttpAnswer(404, null, null), ok)) { waits += it })
        assertEquals(emptyList<Long>(), waits)
    }

    @Test
    fun keepsTheLastAnswersSoACardNeedntAskAgain() {
        val asked = mutableListOf<String>()
        val sources = examples(tatoeba(), immersionKit, asked)
        // The panel's examples, then the card's
        sources.findAll(ExampleSentences.IMMERSION_KIT, "食べる", 10)
        CardData(term, "", 0, 0, examples = sources).example(ExampleSentences.IMMERSION_KIT)
        assertEquals(1, asked.count { "immersionkit" in it })
    }

    /** An Immersion Kit answer with an example of 食べる for each of [ids], their files at …/{id}.mp3 and .jpg */
    private fun kitExamples(vararg ids: Int) = """{"examples":[${ids.joinToString(",") { id ->
        """{"id":"anime_a_$id","sentence":"食べて$id","word_list":["食べ","て","$id"],"title":"a",
            "sound":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/A/media/$id.mp3",
            "image":"https://immersionkit.s3.bhs.io.cloud.ovh.net/media/anime/A/media/$id.jpg"}"""
    }}]}"""

    /** Adds a card with [fields] made from [data]: the files stored in Anki and the fields */
    private fun addCard(fields: Map<String, String>, data: CardData): Pair<List<String>, Map<String, String>> {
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
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = LinkedHashMap(fields))
        var filled: Map<String, String> = emptyMap()
        CardCreator(format, anki, NoteRenderer { d, _, _ -> RenderedNote(hiroiMarkers(format.fields, d).first.also { filled = it }, emptyList(), org.json.JSONArray()) }).add(data, null)
        return stored to filled
    }

    /** Answers as [examples] does, but not with the files whose names end in one of [missing] */
    private fun examplesWithout(immersionKitAnswer: String, vararg missing: String) = ExampleSentences { url ->
        when {
            url.startsWith("https://api.tatoeba.org/v1/sentences") -> tatoeba().toByteArray()
            url.startsWith("https://apiv2.immersionkit.com/search") -> immersionKitAnswer.toByteArray()
            missing.any { url.endsWith(it) } -> null
            else -> "file at $url".toByteArray()
        }
    }

    @Test
    fun takesTheNextExampleWhenOnesFilesCantBeDownloaded() {
        val fields = mapOf("Sentence" to "{example-sentence}", "Audio" to "{example-sentence-audio}", "Image" to "{example-sentence-image}")
        // The first's recording and the second's picture are gone: the third, with both
        val data = CardData(term, "", 0, 0, examples = examplesWithout(kitExamples(1, 2, 3), "/1.mp3", "/2.jpg"))
        val (stored, filled) = addCard(fields, data)
        assertEquals("<b>食べて</b>3", filled["Sentence"])
        assertEquals("[sound:hiroi_immersionkit_anime_a_3.mp3]", filled["Audio"])
        assertEquals("<img src=\"hiroi_immersionkit_anime_a_3.jpg\">", filled["Image"])
        assertTrue(stored.toString(), "hiroi_immersionkit_anime_a_3.mp3" in stored && "hiroi_immersionkit_anime_a_3.jpg" in stored)
        assertNull(hiroiMarkers(fields, data).second)
        // In a list, the next takes the place of one whose file is gone
        val list = CardData(term, "", 0, 0, examples = examplesWithout(kitExamples(1, 2, 3), "/1.mp3"))
        val (_, listed) = addCard(mapOf("Examples" to "{immersion-kit-sentences}"), list)
        assertTrue(listed["Examples"]!!, "食べて</b>2" in listed["Examples"]!! && "食べて</b>3" in listed["Examples"]!! && "食べて</b>1" !in listed["Examples"]!!)
        // None's can be had: the first, saying why it has no recording
        val none = CardData(term, "", 0, 0, examples = examplesWithout(kitExamples(1, 2), ".mp3"))
        val (_, without) = addCard(mapOf("Sentence" to "{example-sentence}", "Audio" to "{example-sentence-audio}"), none)
        assertEquals("<b>食べて</b>1", without["Sentence"])
        assertEquals("", without["Audio"])
        assertTrue(hiroiMarkers(mapOf("Audio" to "{example-sentence-audio}"), none).second!!.contains("couldn't download"))
    }
}
