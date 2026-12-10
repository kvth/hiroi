package io.github.kvth.hiroi.dictionary

import io.github.kvth.hiroi.anki.StructuredHtml
import io.github.kvth.hiroi.settings.MemoryStore
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

class HeadwordMarkTest {
    /** [glossary] filled, as the results show it */
    private fun HeadwordMark.html(glossary: String, word: String, inflects: Boolean = false): String {
        val items = JSONArray(fill(glossary, word, inflects))
        return (0 until items.length()).joinToString(" | ") { StructuredHtml.item(items.get(it)) }
    }

    /** A glossary of one structured-content item with [text] in a span, as 大辞泉's examples */
    private fun example(text: String) = JSONArray().put(
        JSONObject().put("type", "structured-content").put("content", JSONArray().put("語釈。").put(JSONObject().put("tag", "span").put("content", text))),
    ).toString()

    private fun bold(word: String) = "<span style=\"font-weight:bold\">$word</span>"

    @Test
    fun wadokusTildeIsTheWordAndItsTextBecomesStructuredContent() {
        val glossary = JSONArray().put("ki·chō 記帳 n. die Eintragung.\n△ ～係 ~gakari der Buchhalter\n～義務 ~gimu die Buchführungspflicht\n▽ 複式～ fukushiki~ der Doppeleintrag.").toString()
        assertEquals(
            "ki·chō 記帳 n. die Eintragung.<br>△ ${bold("記帳")}係 ~gakari der Buchhalter<br>${bold("記帳")}義務 ~gimu die Buchführungspflicht<br>▽ 複式${bold("記帳")} fukushiki~ der Doppeleintrag.",
            HeadwordMark.WORD.html(glossary, "記帳"),
        )
        // The whole word, even where kana follow, as it doesn't write them: 温かい ～もの
        assertEquals("${bold("温かい")}もの etw. Warmes", HeadwordMark.WORD.html(JSONArray().put("～もの etw. Warmes").toString(), "温かい", inflects = true))
        // Written escaped in the dictionary's JSON
        assertEquals("${bold("記帳")}義務", HeadwordMark.WORD.html("[\"\\uFF5E義務\"]", "記帳"))
        // 新和英's 〜
        assertEquals("${bold("静か")}な quiet", HeadwordMark.WORD.html(JSONArray().put("〜な quiet").toString(), "静か"))
    }

    @Test
    fun rangesDashesAndOtherDictionariesStayAsTheyAre() {
        val glossary = JSONArray().put("高さ二～三メートル。～～").toString()
        assertSame(glossary, HeadwordMark.WORD.fill(glossary, "葦"))
        val none = JSONArray().put("「～する義務がある」").toString()
        assertSame(none, HeadwordMark.NONE.fill(none, "ought to"))
        // 新和英's English word in a note
        val english = JSONArray().put("a cyst 《pl. 〜s, -mata》").toString()
        assertSame(english, HeadwordMark.WORD.fill(english, "嚢腫"))
        // ― outside 「」 is a dash (a title in 大辞泉), and in 〔〕 part of a reading
        val dashes = example("白さと想像力―アメリカ文学の黒人像〔しづ―〕")
        assertSame(dashes, HeadwordMark.STEM.fill(dashes, "静か"))
        // ―― is a dash in an example too
        val doubled = example("「机に――ガラス板の下」")
        assertSame(doubled, HeadwordMark.STEM.fill(doubled, "机"))
    }

    @Test
    fun daijisensDashIsTheWordInItsExamples() {
        assertEquals("語釈。<span>「${bold("孤立")}無援」</span>", HeadwordMark.STEM.html(example("「―無援」"), "孤立"))
        assertEquals("語釈。<span>「${bold("静か")}な宿」</span>", HeadwordMark.STEM.html(example("「―な宿」"), "静か"))
        // The ・ says where the kana start; those after it are written
        assertEquals("語釈。<span>「ひと口${bold("食")}べてみる」</span>", HeadwordMark.STEM.html(example("「ひと口―・べてみる」"), "食べる"))
        assertEquals("語釈。<span>「${bold("高")}い鼻」</span>", HeadwordMark.STEM.html(example("「―・い鼻」"), "高い"))
        assertEquals("語釈。<span>「琴の音が${bold("美し")}く響く」</span>", HeadwordMark.STEM.html(example("「琴の音が―・く響く」"), "美しい"))
        assertEquals("語釈。<span>「野山を${bold("歩")}く」 「${bold("歩")}いて帰る」</span>", HeadwordMark.STEM.html(example("「野山を―・く」 「―・いて帰る」"), "歩く"))
        assertEquals("語釈。<span>「殿ばら${bold("けがら")}ひ給へり」</span>", HeadwordMark.STEM.html(example("「殿ばら―・ひ給へり」"), "けがらふ"))
        // Older Japanese in katakana
        assertEquals("語釈。<span>「${bold("美")}シウ果テタ」</span>", HeadwordMark.STEM.html(example("「―・シウ果テタ」"), "美しい"))
    }

    @Test
    fun kankensDashIsThePartBeforeTheKanaWrittenAfterIt() {
        fun kanken(text: String) = JSONArray().put(
            JSONObject().put("type", "structured-content").put("content", JSONArray().put("［高い］").put(JSONObject().put("tag", "div").put("content", text))),
        ).toString()
        assertEquals("［高い］<div>①上にある。「地位が${bold("高")}い」</div>", HeadwordMark.STEM.html(kanken("①上にある。「地位が―い」"), "高い"))
        assertEquals("［高い］<div>「東京に${bold("亜")}ぐ大都会」</div>", HeadwordMark.STEM.html(kanken("「東京に―ぐ大都会」"), "亜ぐ"))
        assertEquals("［高い］<div>「${bold("鄙")}びた温泉」</div>", HeadwordMark.STEM.html(kanken("「―びた温泉」"), "鄙びる"))
        assertEquals("［高い］<div>「${bold("懐かし")}い人」</div>", HeadwordMark.STEM.html(kanken("「―い人」"), "懐かしい"))
        // Only its word class tells that 歩く's く changed
        assertEquals("［高い］<div>「道を${bold("歩")}いてきた」</div>", HeadwordMark.STEM.html(kanken("「道を―いてきた」"), "歩く", inflects = true))
        assertEquals("［高い］<div>「この仕事で${bold("食べ")}ていく」</div>", HeadwordMark.STEM.html(kanken("「この仕事で―ていく」"), "食べる", inflects = true))
        // A noun's particle isn't its kana
        assertEquals("［高い］<div>「${bold("違い")}がある」</div>", HeadwordMark.STEM.html(kanken("「―がある」"), "違い"))
        assertEquals("［高い］<div>「${bold("かに")}に挟まれる」</div>", HeadwordMark.STEM.html(kanken("「―に挟まれる」"), "かに"))
        // An example's 「 opened in a node before
        val split = JSONArray().put(
            JSONObject().put("type", "structured-content").put("content", JSONArray().put("「").put(JSONObject().put("tag", "span").put("content", "川辺")).put("を―く」")),
        ).toString()
        assertEquals("「<span>川辺</span>を${bold("歩")}く」", HeadwordMark.STEM.html(split, "歩く"))
    }

    @Test
    fun wordsWithAnEntryOfTheirOwnAreLinks() {
        val entries = setOf("記帳", "記帳義務", "複式記帳", "義務", "複式", "歩く", "気", "気が付く", "お気に入り", "入り")
        val existing = { forms: Collection<String> -> forms.filterTo(HashSet()) { it in entries } }
        fun link(query: String, html: String) = "<span class=\"link\" data-query=\"$query\">$html</span>"
        fun html(mark: HeadwordMark, glossary: String, word: String) =
            JSONArray(mark.fill(glossary, word, existing = existing)).let { items -> (0 until items.length()).joinToString(" | ") { StructuredHtml.item(items.get(it)) } }
        val wadoku = JSONArray().put("△ ～係 ~gakari der Buchhalter\n～義務 ~gimu die Buchführungspflicht\n▽ 複式～ fukushiki~").toString()
        assertEquals(
            "△ ${bold("記帳")}係 ~gakari der Buchhalter<br>${link("記帳義務", "${bold("記帳")}義務")} ~gimu die Buchführungspflicht<br>▽ ${link("複式記帳", "複式${bold("記帳")}")} fukushiki~",
            html(HeadwordMark.WORD, wadoku, "記帳"),
        )
        // The word itself conjugated isn't another word
        assertEquals("語釈。<span>「${bold("歩")}いて帰る」</span>", html(HeadwordMark.STEM, example("「―・いて帰る」"), "歩く"))
        // A word conjugated, a prefix in kana, and not kana before it otherwise
        assertEquals("${link("気が付いた", "${bold("気")}が付いた")} | ${link("お気に入り", "お${bold("気")}に入り")} | すぐ${bold("気")}", html(HeadwordMark.WORD, JSONArray().put("～が付いた").put("お～に入り").put("すぐ～").toString(), "気"))
        // Cards don't look
        assertEquals("${bold("記帳")}義務", HeadwordMark.WORD.html(JSONArray().put("～義務").toString(), "記帳"))
    }

    @Test
    fun wordClassesSayWhetherAWordConjugates() {
        assertEquals(true, HeadwordMark.inflects(listOf("v5k")))
        assertEquals(true, HeadwordMark.inflects(listOf("v1", "vt")))
        assertEquals(true, HeadwordMark.inflects(listOf("adj-i")))
        // A noun that takes する doesn't change its own last kana (お願い)
        assertEquals(false, HeadwordMark.inflects(listOf("vs", "n")))
    }

    @Test
    fun detectedByTitleAndSetByHand() {
        assertEquals(HeadwordMark.WORD, HeadwordMark.detect("和独大辞典"))
        assertEquals(HeadwordMark.WORD, HeadwordMark.detect("新和英"))
        assertEquals(HeadwordMark.STEM, HeadwordMark.detect("大辞泉 第二版"))
        assertEquals(HeadwordMark.STEM, HeadwordMark.detect("漢検漢字辞典　第二版"))
        assertEquals(HeadwordMark.NONE, HeadwordMark.detect("実用日本語表現辞典"))
        assertEquals(HeadwordMark.NONE, HeadwordMark.detect("和独辞典"))
        val settings = DictionarySettings(MemoryStore())
        val titles = listOf("和独大辞典", "JMdict", "大辞泉 第二版")
        assertEquals(mapOf("和独大辞典" to HeadwordMark.WORD, "大辞泉 第二版" to HeadwordMark.STEM), settings.headwordMarks(titles))
        settings.setHeadwordMark("和独大辞典", HeadwordMark.NONE)
        settings.setHeadwordMark("JMdict", HeadwordMark.WORD)
        assertEquals(mapOf("JMdict" to HeadwordMark.WORD, "大辞泉 第二版" to HeadwordMark.STEM), settings.headwordMarks(titles))
        // Choosing the detected one goes back to detecting it; an update that changes the title keeps it
        settings.setHeadwordMark("和独大辞典", HeadwordMark.WORD)
        settings.rename("JMdict", "JMdict [2026-12-01]")
        assertEquals(mapOf("JMdict [2026-12-01]" to "word"), settings.headwordMarkOverrides)
    }
}
