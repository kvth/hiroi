package io.github.kvth.hiroi.audio

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.security.MessageDigest

class WordAudioTest {
    @Test
    fun asksJapanesePod101AsYomitanDoes() {
        assertEquals(
            "https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?kanji=%E9%A3%9F%E3%81%B9%E3%82%8B&kana=%E3%81%9F%E3%81%B9%E3%82%8B",
            WordAudio.jpod101Url("食べる", "たべる"),
        )
        // A word in kana alone goes by its reading only
        assertEquals("https://assets.languagepod101.com/dictionary/japanese/audiomp3.php?kana=%E3%81%BE%E3%81%BE", WordAudio.jpod101Url("まま", "まま"))
    }

    @Test
    fun fillsCustomUrls() {
        assertEquals("http://localhost:5050/?term=猫&reading=ねこ&lang=ja&x={x}", WordAudio.customUrl("http://localhost:5050/?term={term}&reading={reading}&lang={language}&x={x}", "猫", "ねこ"))
    }

    @Test
    fun readsCustomJsonLists() {
        val source = AudioSource("custom-json", "http://localhost/{term}")
        val infos = WordAudio.customJson(source, """{"type":"audioSourceList","audioSources":[{"url":"http://a/1.mp3","name":"NHK"},{"url":"http://a/2.ogg"}]}""")
        assertEquals(listOf("http://a/1.mp3" to "NHK", "http://a/2.ogg" to null), infos.map { it.url to it.name })
    }

    @Test
    fun findsJishosRecording() {
        val html = """<div><audio id="audio_食べる:たべる"><source src="//d1vjc5dkcd3yh2.cloudfront.net/audio/abc.mp3" type="audio/mpeg"></audio></div>"""
        assertEquals("https://d1vjc5dkcd3yh2.cloudfront.net/audio/abc.mp3", WordAudio.jishoAudio(html, "食べる", "たべる", "https://jisho.org/search/%E9%A3%9F%E3%81%B9%E3%82%8B"))
        assertNull(WordAudio.jishoAudio(html, "食べる", "くう", "https://jisho.org/search/x"))
    }

    /** Two rows of JapanesePod101's dictionary answer, as it sends them */
    private fun dictionaryRow(audio: String, word: String, kana: String) = """
        <div class="dc-box--white dc-result-row">
            <div class='dc-result-row__player-field'>
                <div class="di-player"><audio preload="none" controls><source src="$audio" type="audio/mp3"></audio></div>
                <div class="di-player play05"><audio preload="none" controls data-speed="0.5"><source src="$audio" type="audio/mp3"></audio></div>
            </div>
            <div class="dc-result-row__vocab-field" lang=ja>
                <span class="dc-vocab-wrap"><span  class='dc-vocab'>$word</span></span>
                <span class='dc-vocab_kana'>$kana</span><span class='dc-vocab_romanization'>x</span>
            </div>
        </div>"""

    @Test
    fun findsLanguagePod101sRecordingsAsYomitan() {
        val html = """<div class="dc-box--f4f5f8 dc-result-header"></div>""" +
            dictionaryRow("https://d1pra95f92lrn3.cloudfront.net/audio/626.mp3", "食べる", "たべる") +
            dictionaryRow("/audio/700.mp3", "食べる", "くう")
        val page = WordAudio.LANGUAGEPOD101_DICTIONARY
        // The rows with the word's reading, each recording once
        assertEquals(listOf("https://d1pra95f92lrn3.cloudfront.net/audio/626.mp3"), WordAudio.languagePod101Audio(html, "食べる", "たべる", page))
        // A word in kana alone takes every row
        assertEquals(
            listOf("https://d1pra95f92lrn3.cloudfront.net/audio/626.mp3", "https://www.japanesepod101.com/audio/700.mp3"),
            WordAudio.languagePod101Audio(html, "たべる", "たべる", page),
        )
        assertEquals(emptyList<String>(), WordAudio.languagePod101Audio(html, "食べる", "のむ", page))

        // Asked with the form Yomitan posts
        var posted: Pair<String, String>? = null
        val audio = WordAudio({ null }, post = { url, form -> posted = url to form; html.toByteArray() })
        val infos = audio.infos(AudioSource("language-pod-101"), "食べる", "たべる")
        assertEquals(listOf("https://d1pra95f92lrn3.cloudfront.net/audio/626.mp3"), infos.map { it.url })
        assertEquals(page to "post=dictionary_reference&match_type=exact&search_query=%E9%A3%9F%E3%81%B9%E3%82%8B&vulgar=true", posted)
    }

    @Test
    fun findsLinguaLibreAndWiktionaryRecordingsOnCommons() {
        val search = """{"query":{"search":[{"title":"File:LL-Q5287 (jpn)-葵心-猫.wav"},{"title":"File:LL-Q5287 (jpn)-葵心-猫又.wav"}]}}"""
        val files = """{"query":{"pages":{
            "1":{"title":"File:LL-Q5287 (jpn)-葵心-猫.wav","imageinfo":[{"user":"葵心","url":"https://upload.wikimedia.org/a/LL-Q5287_(jpn)-葵心-猫.wav"}]},
            "2":{"title":"File:LL-Q5287 (jpn)-葵心-猫又.wav","imageinfo":[{"user":"葵心","url":"https://upload.wikimedia.org/a/LL-Q5287_(jpn)-葵心-猫又.wav"}]}}}}"""
        val asked = mutableListOf<String>()
        val audio = WordAudio({ url -> asked += url; (if ("list=search" in url) search else files).toByteArray() })
        // Only the word's own file, named by who recorded it
        val infos = audio.infos(AudioSource("lingua-libre"), "猫", "ねこ")
        assertEquals(listOf("https://upload.wikimedia.org/a/LL-Q5287_(jpn)-葵心-猫.wav" to "葵心"), infos.map { it.url to it.name })
        // A search, then one request for all the files it found
        assertEquals(2, asked.size)
        assertTrue(asked[0], "srsearch=intitle%3A%2F-%E7%8C%AB.wav%2Fi+incategory%3A%22Lingua_Libre_pronunciation-jpn%22" in asked[0])
        assertTrue(asked[1], "titles=File%3ALL-Q5287+%28jpn%29-%E8%91%B5%E5%BF%83-%E7%8C%AB.wav%7CFile%3A" in asked[1])

        // Wiktionary's names: ja-{word}.ogg, a number after it, or a region before it
        assertEquals("Someone", WordAudio.wiktionaryName("File:Ja-猫.ogg", "Someone", "猫"))
        assertEquals("Someone", WordAudio.wiktionaryName("File:ja-猫2.ogg", "Someone", "猫"))
        assertEquals("(Japan) Someone", WordAudio.wiktionaryName("File:ja-jp-猫.ogg", "Someone", "猫"))
        assertNull(WordAudio.wiktionaryName("File:ja-猫又.ogg", "Someone", "猫"))
        assertNull(WordAudio.linguaLibreName("File:LL-Q5287 (jpn)-Other-猫.wav", "葵心", "猫"))
    }

    @Test
    fun skipsJapanesePod101sNoAudioClipAndTriesTheNextSource() {
        val noAudio = "the clip saying there's no audio".toByteArray()
        val real = byteArrayOf(1, 2, 3)
        val hash = MessageDigest.getInstance("SHA-256").digest(noAudio).joinToString("") { "%02x".format(it) }
        val audio = WordAudio({ url -> if ("languagepod101" in url) noAudio else real }, noAudio = hash)
        val sources = listOf(AudioSource("jpod101"), AudioSource("custom", "http://custom/{term}"))
        val found = audio.first(sources, "猫", "ねこ")!!
        assertEquals("custom", found.info.source.type)
        assertArrayEquals(real, found.bytes)
        // A real JapanesePod101 recording plays
        assertEquals("jpod101", WordAudio({ real }, noAudio = hash).first(sources, "猫", "ねこ")!!.info.source.type)
        // None anywhere
        assertNull(WordAudio({ null }).first(sources, "猫", "ねこ"))
    }

    @Test
    fun speaksOnlyWhenAllowed() {
        val sources = listOf(AudioSource("text-to-speech-reading"), AudioSource("custom", "http://x/{term}"))
        val audio = WordAudio({ byteArrayOf(9) })
        assertEquals("ねこ", audio.first(sources, "猫", "ねこ")!!.info.speak)
        // For a card: text-to-speech can't be stored, so the next source
        assertEquals("custom", audio.first(sources, "猫", "ねこ", speech = false)!!.info.source.type)
    }
}
