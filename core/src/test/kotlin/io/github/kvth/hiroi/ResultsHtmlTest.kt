package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.Example
import io.github.kvth.hiroi.anki.ExampleCorpus
import io.github.kvth.hiroi.anki.Pronunciations
import io.github.kvth.hiroi.dictionary.DictionarySummary
import io.github.kvth.hiroi.dictionary.Headword
import io.github.kvth.hiroi.dictionary.HeadwordMark
import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.LookupResult
import io.github.kvth.hiroi.dictionary.ResultSection
import io.github.kvth.hiroi.dictionary.TagInfo
import io.github.kvth.hiroi.dictionary.TermEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.TermMeta
import io.github.kvth.hiroi.dictionary.WordsWith
import io.github.kvth.hiroi.japanese.KanjiLevels
import io.github.kvth.hiroi.japanese.KanjiParts
import io.github.kvth.hiroi.japanese.KanjiStrokes
import io.github.kvth.hiroi.marks.NoteMemory
import io.github.kvth.hiroi.stats.LookupHistory
import io.github.kvth.hiroi.stats.WordStats
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ResultsHtmlTest {
    private val term = TermGroup(
        expression = "届く", reading = "とどく", source = "届かなかった", inflections = listOf("negative", "-た"),
        entries = listOf(
            TermEntry("届く", "とどく", "★", "v5", 0, """[{"type":"structured-content","content":{"tag":"span","data":{"class":"tag"},"content":"5-dan"}}]""", 0, "", "Jitendex", 1),
            TermEntry("届く", "とどく", "", "v5", 0, """["to reach", "to arrive"]""", 0, "", "JMdict <b>", 2),
        ),
        meta = listOf(TermMeta("届く", "freq", "[2412]", "JPDB", 3), TermMeta("届く", "pitch", """[{"reading":"とどく","pitches":[{"position":2}]}]""", "NHK", 4)),
    )
    private val html = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
        LookupResult(0, 6, listOf(term), emptyList()),
        AnkiStatus(mapOf("届く" to listOf(42L))),
        styles = mapOf("Jitendex" to "span[data-sc-class=\"tag\"] { color: red; }"),
        cards = true,
    )

    @Test
    fun showsTheWordLikeYomitan() {
        assertTrue(html, "<span class=\"headword\" lang=\"ja\"><span class=\"word\"><ruby>届<rt>とど</rt></ruby>く</span></span>" in html)
        assertTrue(html, ">negative</span> « <span" in html) // the inflections, each tappable (explainsTheInflectionsOnATap)
        assertTrue(html, "<span class=\"tag anki\" id=\"anki0\"><span class=\"label\">✓ in Anki</span></span>" in html)
        assertTrue(html, "<span class=\"tag frequency\" data-details=\"JPDB\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">JPDB</span><span class=\"value\">2412</span></span>" in html)
        assertTrue(html, "class=\"tag pitch\" data-details=\"NHK\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">NHK</span>" in html)
        // With what's marked of its definitions (MARKS)
        // A tap adds it unless it's blocked (already in Anki, or added); a long press still opens its dialog then
        assertTrue(html, "onclick=\"if (!this.classList.contains('blocked')) hiroi({type: 'addCard', index: 0, marks: marks(0)})\"" in html)
        assertTrue(html, "function contextsTag(i, label, details) {" in html && ".tag.contexts .label" in html)
        assertTrue(html, "function setCard(i, label, enabled, kind) { var b = document.getElementById('card' + i); if (b) { cardLook(b, label, kind); blockCard(b, !enabled); } }" in html)
        // Its icon, ＋ and Anki's card, saying what it does
        assertTrue(html, "aria-label=\"＋ Anki\" title=\"＋ Anki\"" in html && "<path d=\"M19 1.8v6.4M15.8 5h6.4\"" in html)
        // An existing note can be opened: Anki's card, long-pressed the card dialog
        assertTrue(html, "<button class=\"card icon open\" id=\"open0\" aria-label=\"Open in Anki\" title=\"Open in Anki\" onclick=\"hiroi({type: 'openNote', index: 0})\" data-index=\"0\"><svg" in html)
        assertTrue(html, "closest('.card[data-index]')" in html)
    }

    @Test
    fun theAnkiTagSaysWhichMarkRuleTheWordsNoteMatches() {
        fun page(rule: WordRule?, anki: AnkiStatus? = AnkiStatus.ASKING) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), wordRule = { if (it == "届く") rule else null })
            .document(LookupResult(0, 6, listOf(term), emptyList()), anki, emptyMap(), cards = false)
        // In its colour, without waiting for Anki, and without the Anki check set up
        val mature = page(WordRule("Mature", 0xFF28C85A.toInt(), "prop:ivl>=21"))
        assertTrue(mature, "<span class=\"tag anki rule\" id=\"anki0\" data-details=\"In Anki, marked Mature: prop:ivl&gt;=21\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\" style=\"background: #28C85A\">✓ Mature</span></span>" in mature)
        assertFalse(mature, "id=\"anki0\" class" in mature || "not-anki asking\" id=\"anki0\"" in mature)
        assertTrue("without Anki", "✓ Mature" in page(WordRule("Mature", 0xFF28C85A.toInt(), "prop:ivl>=21"), anki = null))
        // Anki's answer leaves it as it is
        assertTrue(mature, "if (t && !t.classList.contains('rule')) { t.className = 'tag anki';" in mature)
        // A note in the other kana, a rule for the whole base filter, a long name cut short, dark text on a light colour
        val other = page(WordRule("Words I nearly know", 0xFFFFE066.toInt(), "", note = "トドク"))
        assertTrue(other, "data-details=\"In Anki, marked Words I nearly know\nThe note is トドク, in the other kana\"" in other)
        assertTrue(other, "<span class=\"label\" style=\"background: #FFE066; color: #000\">✓ Words I nea…</span>" in other)
        // No rule: the Anki tag as it was
        assertTrue("<span class=\"tag not-anki asking\" id=\"anki0\">" in page(null))
        // Only another spelling of a note's word (the field script's forms): plainer, whose note it is, its level
        val form = page(WordRule("Learning", 0xFFFFA600.toInt(), "-is:new", memory = NoteMemory(1), formOf = "屆く"))
        assertTrue(
            form,
            "<span class=\"tag anki-form\" id=\"anki0\" data-details=\"In Anki as 屆く, marked Learning: -is:new\n届く is one of its other spellings\nFSRS stability 1–3 weeks (level 2 of 6)\" " +
                "role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\"><span class=\"dot\" aria-hidden=\"true\" style=\"color: #FFA600\">●</span> Learning · <span lang=\"ja\">屆く</span>" +
                "<span class=\"level\" role=\"img\" aria-label=\"level 2 of 6\">●●○○○○</span></span></span>" in form,
        )
        assertFalse(form, "✓ Learning" in form)
        // Anki saying the word has a note of its own (added since the sync) makes it "✓ in Anki"
        assertTrue(form, "['data-details', 'role', 'tabindex', 'onclick'].forEach(function (a) { t.removeAttribute(a); });" in form)
    }

    @Test
    fun theAnkiTagShowsHowWellTheWordIsKnown() {
        fun page(memory: NoteMemory?) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), wordRule = { if (it == "届く") WordRule("Mature", 0xFF28C85A.toInt(), "prop:ivl>=21", memory = memory) else null })
            .document(LookupResult(0, 6, listOf(term), emptyList()), AnkiStatus.ASKING, emptyMap(), cards = false)
        // Level 4 of 6 as dots, and due
        val due = page(NoteMemory(3, due = true, recallLow = true, hard = true))
        assertTrue(due, "✓ Mature<span class=\"level\" role=\"img\" aria-label=\"level 4 of 6\">●●●●○○</span> · due</span></span>" in due)
        assertTrue(
            due,
            "data-details=\"In Anki, marked Mature: prop:ivl&gt;=21\nFSRS stability 2–6 months (level 4 of 6)\n" +
                "Due · recall now below 85% · hard for you (difficulty above 70%)\"" in due,
        )
        // Without FSRS, by interval; nothing known (or not shown), the tag as it was
        assertEquals(
            "Interval a year or more (level 6 of 6)\nIn learning steps",
            NoteMemory(5, byInterval = true, learning = true).details(),
        )
        assertEquals("FSRS stability under a week (level 1 of 6)\nRecall now below 70%", NoteMemory(0, recallLow = true, recallVeryLow = true).details())
        assertTrue(page(null), "✓ Mature</span></span>" in page(null))
    }

    @Test
    fun aWordsSpellingsAreOneResultToChooseFrom() {
        fun entry(expression: String, tags: String) = TermEntry(expression, "いつ", tags, "", 0, "[\"when\"]", 300, "", "Jitendex", 1)
        val word = TermGroup("いつ", "いつ", "いつ", emptyList(), listOf(entry("いつ", "★")), emptyList())
        val spelling = TermGroup("何時", "いつ", "いつ", emptyList(), listOf(entry("何時", "rare")), emptyList(), spellingOf = Headword("いつ", "いつ"))
        val other = TermGroup("五", "いつ", "いつ", emptyList(), listOf(entry("五", "")), emptyList())
        val html = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 2, listOf(word, spelling, other), emptyList()), null, emptyMap(), cards = true,
        )
        // Both results are on the page, 何時's hidden until it's chosen; each has its own card button
        assertTrue(html, "<div class=\"entry\" data-spellings=\"0\" data-index=\"0\">" in html)
        assertTrue(html, "<div class=\"entry unchosen\" data-spellings=\"0\" data-index=\"1\">" in html)
        assertTrue(html, "<span class=\"spelling chosen\" role=\"radio\" aria-checked=\"true\" tabindex=\"0\" lang=\"ja\" data-spellings=\"0\" data-index=\"0\" onclick=\"spell(this)\">いつ</span>" in html)
        assertTrue(html, "data-index=\"1\" onclick=\"spell(this)\">何時</span>" in html)
        assertTrue(html, "hiroi({type: 'addCard', index: 1, marks: marks(1)})" in html)
        // 五 is another word: no choices
        assertTrue(html, "<div class=\"entry\"><div class=\"header\">" in html)
        assertEquals(2, Regex("class=\"spellings\"").findAll(html).count())
    }

    @Test
    fun aWarningByTheCardButtonSaysAnotherFormOfTheWordIsInAnki() {
        fun entry(expression: String) = TermEntry(expression, "いつ", "", "", 0, "[\"when\"]", 300, "", "Jitendex", 1)
        val word = TermGroup("いつ", "いつ", "いつ", emptyList(), listOf(entry("いつ")), emptyList())
        val spelling = TermGroup("何時", "いつ", "いつ", emptyList(), listOf(entry("何時")), emptyList(), spellingOf = Headword("いつ", "いつ"))
        val other = TermGroup("五", "いつ", "いつ", emptyList(), listOf(entry("五")), emptyList())
        val result = LookupResult(0, 2, listOf(word, spelling, other), emptyList())
        fun page(anki: AnkiStatus?, rule: String? = null, cards: Boolean = true) =
            ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), wordRule = { if (it == rule) WordRule("Mature", 0xFF28C85A.toInt(), "") else null })
                .document(result, anki, emptyMap(), cards = cards)
        // 何時 has a note: いつ's ⚠ shows before its card button and says so when tapped; 何時's waits, hidden, for いつ's note
        val html = page(AnkiStatus(mapOf("何時" to listOf(7L))))
        assertTrue(html, "<span class=\"other-form\" id=\"forms0\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" data-details=\"Already in Anki as another form: 何時\">⚠\uFE0E</span><button class=\"card icon\" id=\"card0\"" in html)
        assertTrue(html, "id=\"forms1\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>" in html)
        // 五 is another word
        assertFalse(html, "id=\"forms2\"" in html)
        assertTrue(html, "function otherForms(i, details) {" in html)
        // Tapped, it says so without folding the result, as the header's buttons don't
        assertTrue(html, "t.closest('button:not(.fold), .kanji-link, .other-form')" in html)
        // From the last sync too, without waiting for Anki
        assertTrue("data-details=\"Already in Anki as another form: いつ\">" in page(AnkiStatus.ASKING, rule = "いつ"))
        // Without card buttons, none
        assertFalse("other-form\"" in page(AnkiStatus(mapOf("何時" to listOf(7L))), cards = false))
        // いつ in Anki itself: no ⚠, its tag says so; nor once a card adds it (inAnki())
        val both = page(AnkiStatus(mapOf("何時" to listOf(7L), "いつ" to listOf(8L))))
        assertTrue(both, "id=\"forms0\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>" in both)
        assertTrue(both, "id=\"forms1\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>" in both)
        assertTrue(both, "var w = document.getElementById('forms' + i); if (w) w.hidden = true;" in both)
        assertTrue("id=\"forms0\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>" in page(AnkiStatus(mapOf("何時" to listOf(7L))), rule = "いつ"))
        // 何時 only a form of a note's word isn't in Anki itself, and neither is いつ: the ⚠ is left to Anki's answer
        val form = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), wordRule = { WordRule("Mature", 0xFF28C85A.toInt(), "", formOf = "五") })
            .document(result, AnkiStatus.ASKING, emptyMap(), cards = true)
        assertTrue(form, "id=\"forms0\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>" in form)
        assertTrue(form, "id=\"forms1\" role=\"button\" tabindex=\"0\" aria-label=\"Another form is in Anki\" onclick=\"showTag(this)\" hidden>" in form)
        // A result's other headwords (related terms grouped) are its other forms too
        val merged = TermGroup("いつ", "いつ", "いつ", emptyList(), listOf(entry("いつ"), entry("何時")), emptyList(), headwords = listOf(Headword("いつ", "いつ"), Headword("何時", "いつ")))
        assertEquals(listOf("何時"), LookupResult(0, 2, listOf(merged), emptyList()).otherForms(0))
        assertEquals(listOf("何時"), result.otherForms(0))
        assertEquals(listOf("いつ"), result.otherForms(1))
        assertEquals(emptyList<String>(), result.otherForms(2))
    }

    @Test
    fun aWordsSpellingsAsTilesEachOpenTheirOwnResultWithTheChoices() {
        // Butterfisch by meaning: 真魚鰹, then 鯧 and マナガツオ of the same entry, as tiles
        fun entry(expression: String) = TermEntry(expression, "まながつお", "", "", 0, "[\"Butterfisch\"]", 36193, "", "Wadoku", 1)
        val word = TermGroup("真魚鰹", "まながつお", "Butterfisch", emptyList(), listOf(entry("真魚鰹")), emptyList())
        val spellings = listOf("鯧", "マナガツオ").map { TermGroup(it, "まながつお", "Butterfisch", emptyList(), listOf(entry(it)), emptyList(), spellingOf = Headword("真魚鰹", "まながつお")) }
        val html = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 11, listOf(word) + spellings, emptyList(), listOf(ResultSection(0, "Meaning"))), null, emptyMap(), cards = false,
        )
        // Each tile has its result, shown when it's tapped: none hidden as a spelling to choose
        for (i in 0..2) assertTrue(html, "onclick=\"openTile($i)\"" in html)
        assertEquals(html, 3, Regex("<div class=\"tile-full\"><div class=\"entry\"><div class=\"spellings\"").findAll(html).count())
        assertFalse(html, "unchosen\"" in html)
        // Each with the spellings to choose from, its own chosen; another opens its tile
        val tile = html.substring(html.indexOf("id=\"tile1\""), html.indexOf("id=\"tile2\""))
        assertTrue(tile, "<span class=\"spelling\" role=\"radio\" aria-checked=\"false\" tabindex=\"0\" lang=\"ja\" data-spellings=\"0\" data-index=\"0\" onclick=\"spellTile(this)\">真魚鰹</span>" in tile)
        assertTrue(tile, "<span class=\"spelling chosen\" role=\"radio\" aria-checked=\"true\" tabindex=\"0\" lang=\"ja\" data-spellings=\"0\" data-index=\"1\" onclick=\"spellTile(this)\">鯧</span>" in tile)
        assertTrue(tile, "data-index=\"2\" onclick=\"spellTile(this)\">マナガツオ</span>" in tile)
        assertTrue(html, "function spellTile(c)" in html)
    }

    @Test
    fun saysHowOftenAWordWasLookedUpFromTheSecondTime() {
        fun page(lookups: Int) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false,
            lookups = { word -> WordStats(word, "とどく", lookups, 0, 0, 0).takeIf { word == "届く" } },
        )
        assertFalse("not on the first lookup", "tag lookups" in page(1))
        val html = page(3)
        val date = LookupHistory.date(0)
        assertTrue(html, "<span class=\"tag lookups\" data-details=\"Looked up 3 times, the first on $date\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">3×</span></span>" in html)
    }

    @Test
    fun showsAWordsCommentUnderItsHeaderWithAButtonToWriteOne() {
        fun page(comments: ((String, String) -> String?)?) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false, comments = comments,
        )
        assertFalse("no comments, no button", "comment" in page(null).substringAfter("<body>"))
        val none = page { _, _ -> null }
        assertTrue(none, "<button class=\"comment-edit\" aria-label=\"Comment\" onclick=\"hiroi({type: 'comment', index: 0})\">✎</button>" in none)
        assertTrue(none, "<div class=\"comment\" id=\"comment0\" role=\"button\" onclick=\"hiroi({type: 'comment', index: 0})\" hidden></div>" in none)
        val html = page { word, reading -> "<b>mine</b>\n2nd line".takeIf { word == "届く" && reading == "とどく" } }
        assertTrue(html, "<div class=\"comment\" id=\"comment0\" role=\"button\" onclick=\"hiroi({type: 'comment', index: 0})\">&lt;b&gt;mine&lt;/b&gt;\n2nd line</div>" in html)
        // Under the tags, before the definitions
        assertTrue(html, html.indexOf("<div class=\"tags\">").let { it < 0 || it < html.indexOf("id=\"comment0\"") } && html.indexOf("id=\"comment0\"") < html.indexOf("<ol class=\"definitions\""))
    }

    @Test
    fun showsPitchAccentsInTheFormsChosen() {
        // A line per dictionary under the tags, by default the reading with its line and the position
        assertTrue(html, "<li class=\"pronunciation-group\"><span class=\"tag pitch\" data-details=\"NHK\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">NHK</span></span><ul class=\"pronunciation-list\">" in html)
        assertTrue(html, "<span class=\"pronunciation-text\">" in html)
        assertTrue(html, "<span class=\"pronunciation-downstep-notation-number\">2</span>" in html)
        // (The header's Anki buttons are icons of their own)
        assertFalse(html, "<svg" in html.substringAfter("pronunciation-group-list\"").substringBefore("<ol class=\"definitions\""))
        assertTrue(html, html.indexOf("<div class=\"tags\">") < html.indexOf("pronunciation-group-list\"") && html.indexOf("pronunciation-group-list\"") < html.indexOf("<ol class=\"definitions\""))
        fun page(display: Pronunciations.PitchForms) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false, pitchAccents = display)
        val graph = page(Pronunciations.PitchForms(text = false, position = false, graph = true))
        assertTrue(graph, "<svg" in graph.substringAfter("pronunciation-group-list\"").substringBefore("<ol class=\"definitions\""))
        assertFalse(graph, "<span class=\"pronunciation-text\">" in graph)
        assertFalse("all three off: none", "pronunciation-group\"" in page(Pronunciations.PitchForms(text = false, position = false, graph = false)))
    }

    @Test
    fun showsTheIpaLikeYomitan() {
        val ipa = TermMeta("届く", "ipa", """[{"reading":"とどく","transcriptions":[{"ipa":"[to̞do̞kɯ̟]","tags":["東京"]}]}]""", "Wiktionary IPA", 5)
        fun page(forms: Pronunciations.PitchForms) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 6, listOf(term.copy(meta = term.meta + ipa)), emptyList()), null, emptyMap(), cards = false, pitchAccents = forms)
        val shown = page(Pronunciations.PitchForms())
        assertTrue(shown, "<li class=\"pronunciation-group\"><span class=\"tag pitch\" data-details=\"Wiktionary IPA\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">Wiktionary IPA</span></span>" in shown)
        assertTrue(shown, "<li class=\"pronunciation\" data-pronunciation-type=\"phonetic-transcription\"><span class=\"tag label\" data-category=\"default\" data-details=\"東京\" " +
            "role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">東京</span></span>" +
            "<span class=\"pronunciation-text-container\">[to̞do̞kɯ̟]</span></li>" in shown)
        assertTrue("after the pitch accents' dictionary", shown.indexOf(">NHK<") < shown.indexOf(">Wiktionary IPA<"))
        // The pitch accent options are only for pitch accents
        val noPitch = page(Pronunciations.PitchForms(text = false, position = false, graph = false))
        assertTrue(noPitch, "[to̞do̞kɯ̟]" in noPitch)
        assertFalse(noPitch, ">NHK<" in noPitch)
    }

    @Test
    fun namesDictionariesByTheNamesTheyWereGiven() {
        val named = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), aliases = { mapOf("JMdict <b>" to "JMdict", "JPDB" to "Frequency") })
            .document(LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false)
        // Tapped, its tag still says its title, as in Yomitan
        assertTrue(named, "<span class=\"tag dictionary\" title=\"JMdict &lt;b&gt;\" data-details=\"JMdict &lt;b&gt;\" role=\"button\" tabindex=\"0\" " +
            "onclick=\"showTag(this)\"><span class=\"label\">JMdict</span></span>" in named)
        assertTrue(named, "<span class=\"label\">Frequency</span><span class=\"value\">2412</span>" in named)
        // Its styles still go by its title
        assertTrue(named, "data-dictionary=\"JMdict &lt;b&gt;\"" in named)
    }

    @Test
    fun showsTheWordWhereADictionaryWritesAMarkForIt() {
        val wadoku = TermGroup(
            "記帳", "きちょう", "記帳", emptyList(),
            listOf(TermEntry("記帳", "きちょう", "", "n.", 0, """["ki·chō 記帳 n. die Eintragung.\n～義務 ~gimu die Buchführungspflicht"]""", 4367, "", "和独大辞典")),
            emptyList(),
        )
        fun page(marks: Map<String, HeadwordMark>) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), headwordMarks = { marks })
            .document(LookupResult(0, 2, listOf(wadoku), emptyList()), null, emptyMap(), cards = false)
        val filled = page(mapOf("和独大辞典" to HeadwordMark.WORD))
        assertTrue(filled, "die Eintragung.<br><span style=\"font-weight:bold\">記帳</span>義務 ~gimu" in filled)
        val left = page(emptyMap())
        assertTrue(left, "die Eintragung.<br>～義務 ~gimu" in left)
    }

    @Test
    fun keepsTheButtonsTogetherBesideOrUnderTheWord() {
        // In a narrow panel the buttons wrap under the word as one group, rather than squeezing it into a column
        val actions = html.substringAfter("<div class=\"actions\">").substringBefore("</div>")
        assertTrue(actions, "id=\"open0\"" in actions && "id=\"card0\"" in actions)
        assertFalse(html, "<div class=\"actions\">" in html.substringBefore("<span class=\"headword\""))
    }

    @Test
    fun aResultFoldsToItsHeader() {
        // A ▾ last among the buttons, and a tap on the header (FOLDING) does the same
        val actions = html.substringAfter("<div class=\"actions\">").substringBefore("</div>")
        assertTrue(actions, actions.endsWith("</svg></button><button class=\"fold\" aria-label=\"Entry\" aria-expanded=\"true\"></button>"))
        assertTrue(html, "function toggleFold(entry)" in html && ".entry.folded > :not(.header):not(.spellings) { display: none; }" in html)
        // A kanji of the text too
        val kanji = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 1, emptyList(), listOf(KanjiEntry("届", "カイ", "とど.く", "", listOf("deliver"), "KANJIDIC"))), null, emptyMap(), cards = false)
        assertTrue(kanji, "<div class=\"header\"><span class=\"character\" lang=\"ja\">届</span><button class=\"fold\"" in kanji)
    }

    @Test
    fun headsTheSectionsOfASearch() {
        val result = LookupResult(0, 5, listOf(term, term), emptyList(), listOf(ResultSection(0, "Japanese: ほうせ"), ResultSection(1, "Meaning")))
        val sectioned = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(result, null, emptyMap(), cards = false)
        val japanese = sectioned.indexOf("<div class=\"section\">Japanese: ほうせ</div>")
        val meaning = sectioned.indexOf("<div class=\"section\">Meaning</div>")
        val entries = Regex("<div class=\"entry\">").findAll(sectioned).map { it.range.first }.toList()
        assertTrue(sectioned, japanese in 0 until entries[0] && meaning in entries[0] until entries[1])
        // As tiles: the word, its reading and first glosses, common (JPDB 2412); the whole result inside, shown once tapped
        assertTrue(sectioned, "<div class=\"tile common\" id=\"tile0\"><div class=\"tile-head\" onclick=\"openTile(0)\">" in sectioned)
        assertTrue(sectioned, "<div class=\"tile-reading\" lang=\"ja\">とどく</div><div class=\"tile-word\" lang=\"ja\">届く</div>" in sectioned)
        assertTrue(sectioned, "<div class=\"tile-gloss\">5-dan; to reach</div></div><div class=\"tile-full\"><div class=\"entry\">" in sectioned)
        assertFalse("a lookup without sections isn't in tiles", "class=\"tile" in html)
    }

    @Test
    fun completionsAreTilesAboveTheResults() {
        // The result first in the terms, the completion after it, shown first as a tile
        val completion = term.copy(expression = "届け物", reading = "とどけもの")
        val result = LookupResult(0, 2, listOf(term, completion), emptyList(), listOf(ResultSection(1, "Starting with 届", count = 1), ResultSection(0, "", count = 1, tiles = false)))
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(result, null, emptyMap(), cards = false)
        val heading = page.indexOf("<div class=\"section\">Starting with 届</div><div class=\"tiles\"><div class=\"tile common\" id=\"tile1\">")
        val tileWord = page.indexOf("<div class=\"tile-word\" lang=\"ja\">届け物</div>")
        val entries = Regex("<div class=\"entry\">").findAll(page).map { it.range.first }.toList()
        assertTrue(page, heading >= 0 && heading < tileWord)
        // Then the result, as usual: not a tile, without a heading of its own
        assertEquals(2, entries.size)
        assertTrue(page, entries[0] in tileWord until entries[1])
        assertFalse(page, "id=\"tile0\"" in page)
        assertEquals(1, Regex("class=\"section\"").findAll(page).count())
    }

    @Test
    fun theWordsTypedAreTilesTooThatTakeYouToTheirEntry() {
        val completion = term.copy(expression = "届け物", reading = "とどけもの")
        val result = LookupResult(
            0, 2, listOf(term, completion), emptyList(),
            listOf(ResultSection(1, "届 and words starting with it", count = 1, results = listOf(0)), ResultSection(0, "", count = 1, tiles = false)),
        )
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(result, null, emptyMap(), cards = false, tilesSearch = true)
        // Outlined, before the words it starts, with the form typed; without the result inside, which is below
        val typed = page.indexOf("<div class=\"tile common typed\"><div class=\"tile-head\" onclick=\"jumpTo(0)\">")
        val completed = page.indexOf("<div class=\"tile common\" id=\"tile1\"><div class=\"tile-head\" onclick=\"hiroi({type: 'searchTile', index: 1})\">")
        assertTrue(page, typed >= 0 && typed < completed)
        assertTrue(page, "<div class=\"tile-gloss\">« negative « -た · 5-dan; to reach</div></div></div>" in page)
        // The words it starts don't have their result in the page, which their tap searches
        assertEquals(1, Regex("<div class=\"entry\">").findAll(page).count())
        assertFalse(page, "tile-full\"><div" in page)
        assertTrue(page, "function jumpTo(i)" in page && ".tile.typed .tile-head { box-shadow: inset 0 0 0 1.5px #0055AA; }" in page)
        // Elsewhere a tile opens in place, its result inside
        val opening = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(result, null, emptyMap(), cards = false)
        assertTrue(opening, "onclick=\"openTile(1)\"" in opening && "<div class=\"tile-full\"><div class=\"entry\">" in opening)

        // More than five: four, then one for the rest, which takes you to the first of them
        val words = (0 until 7).map { term.copy(expression = "届$it") }
        val many = LookupResult(
            0, 2, words + completion, emptyList(),
            listOf(ResultSection(7, "届", count = 1, results = words.indices.toList()), ResultSection(0, "", count = 7, tiles = false)),
        )
        val manyPage = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(many, null, emptyMap(), cards = false, tilesSearch = true)
        assertEquals(listOf(0, 1, 2, 3), Regex("onclick=\"jumpTo\\((\\d)\\)\"><div").findAll(manyPage).map { it.groupValues[1].toInt() }.toList())
        assertTrue(manyPage, "<div class=\"tile typed more\"><div class=\"tile-head\" onclick=\"jumpTo(4)\">+3 more ↓</div></div>" in manyPage)
    }

    @Test
    fun aTileShowsTheGlossThatWasSearchedForFirst() {
        val result = LookupResult(0, 6, listOf(term), emptyList(), listOf(ResultSection(0, "Meaning", listOf("arrive"))))
        val sectioned = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(result, null, emptyMap(), cards = false)
        assertTrue(sectioned, "<div class=\"tile-gloss\">to arrive; 5-dan</div>" in sectioned)
    }

    @Test
    fun aWordFoundByMeaningFoldsTheRestOfItsEntry() {
        // Found by JMdict's "to arrive"; Jitendex's definition is the rest of the word's entry
        val found = term.copy(entries = term.entries.drop(1), more = term.entries.take(1))
        val result = LookupResult(0, 6, listOf(found), emptyList(), listOf(ResultSection(0, "Meaning", listOf("arrive"))))
        val sectioned = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(result, null, emptyMap(), cards = false)
        val matching = sectioned.indexOf("to reach")
        val toggle = sectioned.indexOf("<button class=\"more-toggle\" aria-expanded=\"false\" aria-controls=\"more0\" onclick=\"toggleMore(this)\">" +
            "Full entry: 1 more definition · Jitendex</button><ol class=\"definitions more\" id=\"more0\" start=\"2\" hidden>")
        val rest = sectioned.indexOf("5-dan</span>")
        assertTrue(sectioned, matching in 0 until toggle && toggle < rest)
        // Inside the result, which closes after it (and its conjugations and words with it)
        assertTrue(sectioned, sectioned.indexOf("</ol><details class=\"conjugations\"", rest) > rest)
        assertTrue(sectioned, sectioned.indexOf("</table></details></details></details><details class=\"words-with\"", rest) > rest)
        assertTrue(sectioned, sectioned.indexOf("…</div></details></div></div></div>", rest) > rest)
        // The tile's gloss is from what was found
        assertTrue(sectioned, "<div class=\"tile-gloss\">to arrive; to reach</div>" in sectioned)
        // Its styles are on the page
        assertTrue(sectioned, "data-dictionary=\"Jitendex\"" in sectioned)
        assertFalse(html, "more-toggle\"" in html)
    }

    @Test
    fun explainsTheInflectionsOnATap() {
        assertTrue(html, "<div class=\"inflections\">« <span class=\"inflection\" role=\"button\"" in html)
        assertTrue(html, "onclick=\"inflection(this, 'inflection0-1')\">-た</span></div>" in html)
        // Yomitan's description, hidden until the step is tapped
        assertTrue(html, "<div class=\"inflection-info\" id=\"inflection0-0\" hidden><div class=\"inflection-name\">negative</div><div class=\"inflection-text\">1. Negative form of verbs." in html)
        val unknown = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 6, listOf(term.copy(inflections = listOf("no such step"))), emptyList()), null, emptyMap(), cards = false,
        )
        assertTrue("a step without a description stays plain", "<div class=\"inflections\">« no such step</div>" in unknown)
    }

    @Test
    fun aResultHasTheWordsWithItsWordInThem() {
        // A closed row, which asks for them when opened
        assertTrue(html, "<details class=\"words-with\" data-word=\"${term.expression}\" ontoggle=\"wordsWithOpened(this)\"><summary>" +
            "<span class=\"kanji-label\">Words with</span> <span lang=\"ja\">${term.expression}</span></summary><div class=\"words-with-body\">…</div></details>" in html)
        val results = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
        val words = results.wordsWith(
            "勉強",
            WordsWith(listOf(Headword("勉強会", "べんきょうかい"), Headword("勉強家", "べんきょうか")), emptyList(), listOf(Headword("不勉強者", "ふべんきょうしゃ"))),
            limit = 1,
        )
        // A line each, words to look up; past the limit, "All ›" for the wildcard search; none without words
        assertEquals(
            "<div class=\"words-with-line\" lang=\"ja\"><span class=\"kanji-label\">勉強…</span> <span class=\"word-with\" data-query=\"勉強会\">勉強会</span> " +
                "<span class=\"words-with-all\" role=\"button\" lang=\"en\" data-wildcard=\"勉強*\">All ›</span></div>" +
                "<div class=\"words-with-line\" lang=\"ja\"><span class=\"kanji-label\">…勉強…</span> <span class=\"word-with\" data-query=\"不勉強者\">不勉強者</span> </div>",
            words,
        )
        assertEquals("<div class=\"words-with-line\">No other words have it.</div>", results.wordsWith("勉強", WordsWith(emptyList(), emptyList(), emptyList()), 1))
        // None for one kana
        val kana = results.document(LookupResult(0, 1, listOf(term.copy(expression = "の", reading = "の")), emptyList()), null, emptyMap(), cards = false)
        assertFalse(kana, "words-with\" data-word" in kana)
    }

    @Test
    fun aKanjisCardHasYourWordsWithIt() {
        val withKanji = term.copy(kanji = listOf(KanjiEntry("届", "カイ", "とど.く", "", listOf("deliver"), "KANJIDIC")))
        val words = (1..14).map { "届$it" to 0xFF28C85A.toInt() }
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), deckWords = { if (it == "届") words else emptyList() })
            .document(LookupResult(0, 6, listOf(withKanji), emptyList()), null, emptyMap(), cards = false)
        // Each a word to look up, in its marks' colour; past 12, folded
        assertTrue(page, "<div class=\"kanji-deck\"><span class=\"kanji-label\">In your deck</span> 14 " +
            "<span class=\"deck-word\" lang=\"ja\" data-query=\"届1\" style=\"border-bottom-color: #28C85A\">届1</span> " in page)
        assertTrue(page, "<details class=\"used-in-more\"><summary>+2</summary><span class=\"deck-word\" lang=\"ja\" data-query=\"届13\"" in page)
        // A kanji result's too (the 漢字 tab, a kanji written by hand)
        val kanji = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), deckWords = { words.take(1) })
            .document(LookupResult(0, 1, emptyList(), withKanji.kanji), null, emptyMap(), cards = false)
        assertTrue(kanji, "data-query=\"届1\"" in kanji)
        // Nothing without words
        assertFalse(html, "kanji-deck\">" in html)
    }

    @Test
    fun aKanjisCardSaysWhereTheKanjiPageHasIt() {
        val withKanji = term.copy(kanji = listOf(KanjiEntry("届", "カイ", "とど.く", "", listOf("deliver"), "KANJIDIC")))
        val mature = "Mature" to 0xFF28C85A.toInt()
        // 届 is N2; with the rule it's coloured by, in its colour
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), kanjiRule = { if (it == "届") mature else null })
            .document(LookupResult(0, 6, listOf(withKanji), emptyList()), null, emptyMap(), cards = false)
        assertTrue(page, "<div class=\"kanji-place\"><span class=\"kanji-label\">Kanji page</span> N2 · <span style=\"color: #28C85A\">●</span> Mature</div>" in page)
        // Its level alone without marks, in a kanji result too
        val plain = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(LookupResult(0, 1, emptyList(), withKanji.kanji), null, emptyMap(), cards = false)
        assertTrue(plain, "<span class=\"kanji-label\">Kanji page</span> N2</div>" in plain)
        // A kanji no list has is in "Others in your deck" only if your words have it
        val rare = KanjiEntry("龘", "", "", "", listOf("dragons"), "KANJIDIC")
        val yours = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), deckWords = { listOf("龘龘" to 0xFF28C85A.toInt()) })
            .document(LookupResult(0, 1, emptyList(), listOf(rare)), null, emptyMap(), cards = false)
        assertTrue(yours, "Kanji page</span> ${KanjiLevels.DECK}</div>" in yours)
        val notYours = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(LookupResult(0, 1, emptyList(), listOf(rare)), null, emptyMap(), cards = false)
        assertFalse(notYours, "kanji-place\">" in notYours)
    }

    @Test
    fun foldsTheKanjiOfTheWord() {
        val withKanji = term.copy(kanji = listOf(KanjiEntry("届", "カイ", "とど.く", "", listOf("deliver", "reach"), "KANJIDIC", stats = """{"strokes":"8","grade":"6","skip":"3-3-5"}""")))
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(LookupResult(0, 6, listOf(withKanji), emptyList()), null, emptyMap(), cards = false)
        // The kanji in the headword opens its card, right under the tags, and closes it again
        val link = page.indexOf("<ruby><span class=\"kanji-link\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" aria-controls=\"kanji0-0\" " +
            "onclick=\"toggleKanji(this, event)\">届</span><rt>とど</rt></ruby>く")
        assertTrue(page, link in 0 until page.indexOf("<div class=\"actions\">"))
        assertFalse("no tag for it", "kanji-toggle" in page)
        val cards = page.indexOf("<div class=\"kanji-breakdown\" id=\"kanji0\"><div class=\"kanji-card\" id=\"kanji0-0\" hidden>")
        assertTrue(page, cards in page.indexOf(">NHK<") until page.indexOf("<ol class=\"definitions\""))
        assertTrue(page, "<span class=\"label\">KANJIDIC</span></span> deliver, reach" in page)
        assertTrue(page, "<span class=\"kanji-label\">On</span> カイ · <span class=\"kanji-label\">Kun</span> とど.く" in page)
        assertTrue(page, "<div class=\"kanji-numbers\">8 strokes · grade 6</div>" in page)
        assertFalse("a word without kanji data has no kanji row", "kanji-breakdown\"" in html)
        assertFalse("nor kanji to tap", "class=\"kanji-link\"" in html)
    }

    @Test
    fun combinesTheKanjiDictionariesInAKanjisCard() {
        val withKanji = term.copy(
            expression = "損なう",
            kanji = listOf(
                KanjiEntry("損", "ソン", "そこ.なう -そこ.なう そこ.ねる", "", listOf("damage", "loss"), "KANJIDIC", stats = """{"strokes": "13"}"""),
                KanjiEntry("損", "", "そん(68%) そこ(29%) ぞん(1%) ぞこ", "", listOf("損ねる", "損傷", "", "漢字分解:", "扌 員"), "JPDB Kanji", stats = """{"漢字検定": "6", "strokes": "13"}"""),
            ),
        )
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(LookupResult(0, 3, listOf(withKanji), emptyList()), null, emptyMap(), cards = false)
        val card = page.substringAfter("<div class=\"kanji-character\" lang=\"ja\">損</div>").substringBefore("</div></div></div>")
        // The meanings of the dictionary that has some, by its name; the readings once, with their share of words
        assertTrue(card, "<span class=\"label\">KANJIDIC</span></span> damage, loss</div>" in card)
        assertFalse(card, ">JPDB Kanji<" in card)
        assertTrue(card, "<span class=\"kanji-label\">On</span> ソン <span class=\"kanji-share\">68%</span> · " +
            "<span class=\"kanji-label\">Kun</span> そこ.なう・そこ.ねる <span class=\"kanji-share\">29%</span></div>" in card)
        assertTrue(card, "<span class=\"kanji-label\">Also in words</span> ぞん <span class=\"kanji-share\">1%</span></div>" in card)
        // The numbers once, the words, each looked up whole when tapped, and the parts as a note, Hiroi knowing none
        assertTrue(card, "<div class=\"kanji-numbers\">13 strokes · Kanken 6</div>" in card)
        assertTrue(card, "<span class=\"kanji-label\">Words</span> <span class=\"kanji-word\" data-query=\"損ねる\">損ねる</span>、" +
            "<span class=\"kanji-word\" data-query=\"損傷\">損傷</span></div>" in card)
        assertTrue(card, "<span class=\"kanji-label\">漢字分解</span> 扌 員" in card)
        // The commonest first
        val common = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), commonestFirst = { it.reversed() })
            .document(LookupResult(0, 3, listOf(withKanji), emptyList()), null, emptyMap(), cards = false)
        assertTrue(common, "<span class=\"kanji-label\">Words</span> <span class=\"kanji-word\" data-query=\"損傷\">損傷</span>、" +
            "<span class=\"kanji-word\" data-query=\"損ねる\">損ねる</span></div>" in common)

        // Those in your deck underlined in their marks' colour, as in "In your deck"
        val yours = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), deckWords = { if (it == "損") listOf("損傷" to 0xFF28C85A.toInt()) else emptyList() })
            .document(LookupResult(0, 3, listOf(withKanji), emptyList()), null, emptyMap(), cards = false)
        assertTrue(yours, "<span class=\"kanji-word\" data-query=\"損ねる\">損ねる</span>、" +
            "<span class=\"kanji-word in-deck\" style=\"border-bottom-color: #28C85A\" data-query=\"損傷\">損傷</span></div>" in yours)
        // A kanji result (the kanji page, a kanji written by hand) once, as the card, then each dictionary on its own
        val result = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), deckWords = { listOf("損傷" to 0xFF28C85A.toInt()) })
            .document(LookupResult(0, 1, emptyList(), withKanji.kanji), null, emptyMap(), cards = false)
        assertEquals(result, 1, Regex("<div class=\"entry kanji\"").findAll(result).count())
        val summary = result.substringAfter("<div class=\"kanji-summary\">").substringBefore("<div class=\"kanji-dictionaries\">")
        assertTrue(summary, "<span class=\"label\">KANJIDIC</span></span> damage, loss</div>" in summary)
        assertTrue(summary, "<span class=\"kanji-label\">On</span> ソン <span class=\"kanji-share\">68%</span>" in summary)
        assertTrue(summary, "<span class=\"kanji-word in-deck\" style=\"border-bottom-color: #28C85A\" data-query=\"損傷\">損傷</span></div>" in summary)
        assertTrue(summary, "<span class=\"kanji-label\">漢字分解</span> 扌 員" in summary)
        assertFalse(summary, "<ol class=\"definitions\">" in result)
        val dictionaries = result.substringAfter("<div class=\"kanji-dictionaries\">")
        assertEquals(dictionaries, 2, Regex("<div class=\"kanji-each\">").findAll(dictionaries).count())
        assertTrue(dictionaries, dictionaries.indexOf(">KANJIDIC</span></span> damage, loss</div>") in 0 until dictionaries.indexOf(">JPDB Kanji</span></span></div>"))
        assertTrue(dictionaries, "<span class=\"kanji-label\">Readings</span> そん <span class=\"kanji-share\">68%</span>" in dictionaries)
        // One dictionary: just the card
        val one = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(LookupResult(0, 1, emptyList(), withKanji.kanji.take(1)), null, emptyMap(), cards = false)
        assertTrue(one, "kanji-summary\">" in one && "kanji-dictionaries\">" !in one)

        // With each kanji dictionary on its own: both by name, JPDB's readings as readings in words, not kun
        val each = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), kanjiByDictionary = { true })
            .document(LookupResult(0, 3, listOf(withKanji), emptyList()), null, emptyMap(), cards = false)
        val cards = each.substringAfter("<div class=\"kanji-character\" lang=\"ja\">損</div>").substringBefore("</div></div></div></div>")
        assertTrue(cards, cards.indexOf(">KANJIDIC</span></span> damage, loss</div>") in 0 until cards.indexOf(">JPDB Kanji</span></span></div>"))
        assertTrue(cards, "<span class=\"kanji-label\">On</span> ソン · <span class=\"kanji-label\">Kun</span> そこ.なう、-そこ.なう、そこ.ねる</div>" in cards)
        assertTrue(cards, "<span class=\"kanji-label\">Readings</span> そん <span class=\"kanji-share\">68%</span>、そこ <span class=\"kanji-share\">29%</span>、" in cards)
        assertFalse(cards, "Also in words" in cards)
    }

    @Test
    fun showsTabsOfDictionariesAndKanji() {
        val other = TermGroup(
            expression = "届け", reading = "とどけ", source = "届け", inflections = emptyList(),
            entries = listOf(TermEntry("届け", "とどけ", "", "", 0, """["届けること"]""", 0, "", "大辞林", 3)),
            meta = emptyList(),
        )
        val withKanji = term.copy(kanji = listOf(KanjiEntry("届", "カイ", "とど.く", "", listOf("deliver"), "KANJIDIC")))
        val tabs = ResultsHtml.Tabs(mapOf("Jitendex" to "EN", "JMdict <b>" to "EN", "大辞林" to "国語"), listOf("EN", "国語"), kanji = true)
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 6, listOf(withKanji, other), emptyList()), null, emptyMap(), cards = false, tabs = tabs)
        // All first, each with how many results it has; 漢字 how many kanji
        val bar = page.substringAfter("<div class=\"tabs\" id=\"tabs\"").substringBefore("</div>")
        assertTrue(bar, "data-tab=\"\" onclick=\"selectTab(this)\">All <span class=\"count\">2</span>" in bar)
        // A language's tab as its flag
        val en = "data-tab=\"EN\" onclick=\"selectTab(this)\"><span class=\"flag\" role=\"img\" aria-label=\"English\">🇺🇸</span> <span class=\"count\">1</span>"
        val ja = "data-tab=\"国語\" onclick=\"selectTab(this)\"><span class=\"flag\" role=\"img\" aria-label=\"Japanese\">🇯🇵</span> <span class=\"count\">1</span>"
        assertTrue(bar, en in bar && ja in bar && ">漢字 <span class=\"count\">1</span>" in bar)
        assertTrue(bar, bar.indexOf(en) < bar.indexOf(ja) && bar.indexOf(ja) < bar.indexOf(">漢字 "))
        // Each result says its tabs, each definition its dictionary's
        assertTrue(page, "<div class=\"entry\" data-tabs=\"EN 漢字\">" in page)
        assertTrue(page, "<div class=\"entry\" data-tabs=\"国語\">" in page)
        assertTrue(page, "<li data-tab=\"国語\">" in page && "<li data-tab=\"EN\">" in page)
    }

    @Test
    fun leavesOutEmptyTabsAndShowsNoneForOne() {
        val tabs = ResultsHtml.Tabs(mapOf("Jitendex" to "EN", "JMdict <b>" to "EN", "大辞林" to "国語"), listOf("EN", "国語"), kanji = false)
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false, tabs = tabs)
        val bar = page.substringAfter("<div class=\"tabs\" id=\"tabs\"").substringBefore("</div>")
        assertTrue(bar, ">All <span class=\"count\">1</span>" in bar && "data-tab=\"EN\"" in bar && ">🇺🇸</span> <span class=\"count\">1</span>" in bar)
        assertFalse(bar, "国語" in bar || "🇯🇵" in bar || "disabled" in bar)
        // Only All has results: no bar
        val none = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false,
            tabs = ResultsHtml.Tabs(mapOf("大辞林" to "国語", "明鏡" to "国語2"), listOf("国語", "国語2"), kanji = false),
        )
        assertFalse(none, "id=\"tabs\"" in none.substringAfter("<body>"))
        // One tab is no choice: no bar, nothing marked
        val one = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false, tabs = ResultsHtml.Tabs(mapOf("Jitendex" to "EN"), listOf("EN"), kanji = false))
        val body = one.substringAfter("<body>")
        assertFalse(body, "id=\"tabs\"" in body || "data-tab" in body)
    }

    @Test
    fun hidesTheTabsChosenFromOutsideThePage() {
        val tabs = ResultsHtml.Tabs(mapOf("Jitendex" to "EN", "大辞林" to "国語"), listOf("EN", "国語"), kanji = false)
        val other = term.copy(entries = listOf(TermEntry("届け", "とどけ", "", "", 0, """["届けること"]""", 0, "", "大辞林", 3)))
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 6, listOf(term, other), emptyList()), null, emptyMap(), cards = false, tabs = tabs, tabPicker = true)
        // The bar is there for the tabs' script, hidden, which sends its tabs and their counts
        assertTrue(page, "<div class=\"tabs picked\" id=\"tabs\"" in page)
        assertTrue(page, ".tabs.picked { display: none; }" in page)
        assertTrue(page, "hiroi({type: 'tabs', selected: tab" in page)
        val plain = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 6, listOf(term, other), emptyList()), null, emptyMap(), cards = false, tabs = tabs)
        assertTrue(plain, "<div class=\"tabs\" id=\"tabs\"" in plain)
    }

    @Test
    fun showsWhatKanjiAreBuiltFromAndWith() {
        val parts = KanjiParts("働\t⿰亻動\t1\n動\t⿰重力\t1\n" + (1..30).joinToString("") { "${(0x4E00 + it).toChar()}\t⿰動木\t2\n" })
        val withKanji = term.copy(expression = "動く", kanji = listOf(KanjiEntry("動", "ドウ", "うご.く", "", listOf("move"), "KANJIDIC")))
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), kanjiParts = { parts })
            .document(LookupResult(0, 6, listOf(withKanji), listOf(KanjiEntry("働", "ドウ", "はたら.く", "", listOf("work"), "KANJIDIC"))), null, emptyMap(), cards = false)
        // Each part a link to its kanji, a form as the kanji it's of
        assertTrue(page, "<span class=\"kanji-label\">Parts</span> <span class=\"link\" data-kanji=\"重\">重</span> + <span class=\"link\" data-kanji=\"力\">力</span>" in page)
        assertTrue(page, "<span class=\"link\" data-kanji=\"人\">亻(人)</span> + <span class=\"link\" data-kanji=\"動\">動</span>" in page)
        // The kanji built with it, the commonest first, the rest folded
        val usedIn = page.substringAfter("<span class=\"kanji-label\">Used in</span> ")
        assertTrue(usedIn, usedIn.startsWith("<span class=\"link\" data-kanji=\"働\">働</span> "))
        assertTrue(usedIn, "<details class=\"used-in-more\"><summary>+7</summary>" in usedIn)

        // A kanji that's a part of its own (子): the kanji built with it, and not a dictionary's parts, its strokes
        val ko = term.copy(expression = "子", kanji = listOf(KanjiEntry("子", "", "こ(80%) し(15%) す(3%)", "", listOf("子供", "", "漢字分解:", "乛 亅 一"), "JPDB Kanji")))
        val basic = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), kanjiParts = { KanjiParts("字\t⿱宀子\t1\n") })
            .document(LookupResult(0, 1, listOf(ko), emptyList()), null, emptyMap(), cards = false)
        assertTrue(basic, "<span class=\"kanji-label\">Used in</span> <span class=\"link\" data-kanji=\"字\">字</span>" in basic)
        assertFalse(basic, "漢字分解" in basic)
    }

    @Test
    fun showsAKanjisStrokesAndTreeWhenAsked() {
        val strokes = KanjiStrokes("働\t働:1-3(亻=人:1-2,力:3)\tM1,1|M2,2|M3,3\t5,5 6,6 7,7\n人\t人:1-2\tM1,1|M2,2\t \n".toByteArray())
        val html = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), kanjiStrokes = { strokes })
        val withKanji = term.copy(expression = "働く", kanji = listOf(KanjiEntry("働", "ドウ", "はたら.く", "", listOf("work"), "KANJIDIC")))
        val page = html.document(LookupResult(0, 6, listOf(withKanji), listOf(KanjiEntry("届", "カイ", "とど.く", "", listOf("deliver"), "KANJIDIC"))), null, emptyMap(), cards = false)
        // A closed row, the word's kanji's; none for a kanji whose strokes aren't known
        assertTrue(page, "<details class=\"kanji-strokes\" data-character=\"働\" ontoggle=\"strokesOpened(this)\"><summary><span class=\"kanji-label\">Strokes</span> 3</summary><div class=\"strokes-body\"></div></details>" in page)
        assertFalse(page, "data-character=\"届\"" in page)

        // Opened: the strokes drawn one after another, the tree with parts to tap, and what tapping does
        val opened = html.kanjiStrokes("働")!!
        assertTrue(opened, opened.startsWith("<svg class=\"stroke-order play\" data-character=\"働\" viewBox=\"0 0 109 109\" role=\"img\" aria-label=\"働, 3 strokes\">"))
        assertTrue(opened, "<path class=\"stroke\" pathLength=\"1\" style=\"animation-delay: 1.00s\" d=\"M3,3\"/>" in opened)
        assertTrue(opened, "<g class=\"tree-node\" role=\"button\" data-strokes=\"1 2\" data-kanji=\"人\">" in opened)
        assertTrue(opened, opened.endsWith("<div class=\"strokes-hint\">Tap a part to see its strokes, again to look it up; tap the strokes to draw them again.</div>"))
        // A kanji without parts has no tree; one without strokes, nothing
        assertFalse(html.kanjiStrokes("人")!!.contains("kanji-tree"))
        assertEquals(null, html.kanjiStrokes("届"))
    }

    @Test
    fun foldsTheConjugationsOfAVerbWithTheFormLookedUpInBold() {
        // Which form was looked up, and the verb's transitive partner, to look up
        assertTrue(html, "<details class=\"conjugations\" ontoggle=\"conjugationsOpened(this)\"><summary><span class=\"kanji-label\">Conjugations</span> godan verb · " +
            "<span class=\"form-looked-up\">Past, negative</span></summary><div class=\"verb-pair\">Intransitive (no object) · transitive: " +
            "<span class=\"pair-word\" lang=\"ja\" role=\"link\" tabindex=\"0\" data-query=\"届ける\">届ける</span> <span class=\"guessed\">(guessed)</span></div><table class=\"conjugation-table\" data-kind=\"godan verb\">" in html)
        // A form's name says what it's for when tapped
        assertTrue(html, "<span class=\"form-name\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" onclick=\"formInfo(this)\">Potential</span>" in html)
        assertTrue(html, "<tr class=\"form-info\" hidden><td colspan=\"3\">&quot;Can&quot;: 食べられる" in html)
        // The more forms folded, closed if the form looked up isn't among them
        // ...each group of what they're made from folded too, with how many and its first endings
        assertTrue(html, Regex("<details class=\"conjugation-more\"><summary>More forms <span class=\"form-count\">\\d+</span></summary>" +
            "<details class=\"form-group\"><summary>て-form <span class=\"form-count\">\\d+</span> <span class=\"form-endings\" lang=\"ja\">ている・てる・てしまう…</span></summary>" +
            "<table class=\"conjugation-table\"><tr><th><span class=\"form-name\"").containsMatchIn(html))
        assertTrue(html, "<details class=\"form-group\"><summary>Negative <span class=\"form-count\">" in html)
        assertTrue(html, "<div class=\"plain\">届いている</div>" in html)
        assertTrue(html, "<div class=\"plain\">届いた</div>" in html)
        assertTrue(html, "<div class=\"polite\">届きませんでした</div>" in html)
        assertTrue(html, "<div class=\"plain\"><b class=\"looked-up\">届かなかった</b></div>" in html)
        // Looked up as it's written: nothing in bold; a noun: no conjugations
        fun page(term: TermGroup) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(LookupResult(0, 2, listOf(term), emptyList()), null, emptyMap(), cards = false)
        val plain = page(term.copy(source = "届く", inflections = emptyList()))
        assertTrue(plain, "class=\"conjugation-table\"" in plain && "looked-up\">" !in plain && "<span class=\"form-looked-up\">" !in plain)
        // Looked up as one of the more forms: they're open
        val progressive = page(term.copy(source = "届いている", transformed = "届いている", inflections = listOf("-て", "-いる")))
        assertTrue(progressive, "<span class=\"form-looked-up\">Progressive (ている)</span>" in progressive)
        assertTrue(progressive, "<details class=\"conjugation-more\" open>" in progressive)
        // ...and its group, but not the others
        assertTrue(progressive, "<details class=\"form-group\" open><summary>て-form " in progressive)
        assertTrue(progressive, "<details class=\"form-group\"><summary>ます-stem " in progressive)
        // A form of one in the tables: that one, with the rest of the steps
        val chatta = page(term.copy(source = "届いちゃった", transformed = "届いちゃった", inflections = listOf("-ちゃう", "-た")))
        assertTrue(chatta, "<span class=\"form-looked-up\">Completed (てしまう) + -た</span>" in chatta)
        assertTrue(chatta, "<b class=\"looked-up\">届いちゃう</b>" in chatta)
        val made = page(term.copy(source = "届かせられなかった", transformed = "届かせられなかった", inflections = listOf("causative", "potential or passive", "negative", "-た")))
        assertTrue(made, "<span class=\"form-looked-up\">Causative-passive, negative + -た</span>" in made)
        val noun = page(term.copy(expression = "猫", reading = "ねこ", source = "猫", inflections = emptyList(), entries = term.entries.map { it.copy(expression = "猫", reading = "ねこ", rules = "") }))
        assertFalse(noun, "class=\"conjugations\"" in noun)
        // The regular honorific and humble forms are a guess (届く, a pair's intransitive verb, has none)
        val matsu = page(term.copy(expression = "待つ", reading = "まつ", source = "待つ", inflections = emptyList(), entries = term.entries.map { it.copy(expression = "待つ", reading = "まつ") }))
        assertTrue(matsu, "onclick=\"formInfo(this)\">Honorific</span> <span class=\"guessed\">(guessed)</span></th><td lang=\"ja\"><div class=\"plain\">お待ちになる</div>" in matsu)
        assertFalse(html, "formInfo(this)\">Honorific" in html)
        // A な-adjective has them too, and a word with two kinds says both
        val shizuka = page(term.copy(expression = "静か", reading = "しずか", source = "静か", inflections = emptyList(), entries = term.entries.map { it.copy(expression = "静か", reading = "しずか", rules = "", definitionTags = "adj-na n vs") }))
        assertTrue(shizuka, "<span class=\"kanji-label\">Conjugations</span> な-adjective · する verb</summary>" in shizuka)
    }

    @Test
    fun anotherSpellingOfTheWordShowsTheFormLookedUpAsItsTablesHaveIt() {
        fun page(term: TermGroup) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(LookupResult(0, 2, listOf(term), emptyList()), null, emptyMap(), cards = false)
        fun spelling(expression: String, reading: String, source: String, inflections: List<String>) = page(term.copy(
            expression = expression, reading = reading, source = source, transformed = source, inflections = inflections,
            entries = term.entries.map { it.copy(expression = expression, reading = reading) },
        ))
        // 足が付く, the other spelling of 足がつく, which 足がついた found; and the other way round
        val tsuku = spelling("足が付く", "あしがつく", "足がついた", listOf("-た"))
        assertTrue(tsuku, "<span class=\"form-looked-up\">Past</span>" in tsuku)
        assertTrue(tsuku, "<b class=\"looked-up\">足が付いた</b>" in tsuku)
        val kana = spelling("足がつく", "あしがつく", "足が付かなかった", listOf("negative", "-た"))
        assertTrue(kana, "<span class=\"form-looked-up\">Past, negative</span>" in kana)
        // 観る, the other spelling of 見る, which 見ません found
        val miru = page(term.copy(
            expression = "観る", reading = "みる", source = "見ません", transformed = "見ません", inflections = listOf("-ます", "negative"),
            entries = term.entries.map { it.copy(expression = "観る", reading = "みる", rules = "v1") },
        ))
        assertTrue(miru, "<span class=\"form-looked-up\">Present, polite negative</span>" in miru)
        assertTrue(miru, "<b class=\"looked-up\">観ません</b>" in miru)
    }

    @Test
    fun showsImmersionKitsExampleAndTheOthersOneByOne() {
        // An empty row under each result, if there are example sources, filled once it's on screen
        val html = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), exampleSources = { listOf("tatoeba", "immersion-kit") })
        val page = html.document(LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false)
        assertTrue(page, "<div class=\"examples\" data-word=\"届く\" data-reading=\"とどく\"></div></div>" in page)
        val none = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false)
        assertFalse("class=\"examples\"" in none)

        fun tatoeba(n: Int, furigana: String = "", audio: String? = null) = Example(
            "tatoeba", "手紙が届く。", 3..4, furigana, "The letter arrives.", audio, null, "<a href=\"https://tatoeba.org/sentences/show/$n\">Tatoeba #$n</a> (CC BY 2.0 FR)", "hiroi_tatoeba_$n",
        )
        fun immersionKit(n: Int) = Example(
            "immersion-kit", "声が届く", 2..3, "", "", "https://example.org/$n.mp3", "https://example.org/$n.jpg", "Immersion Kit · Show $n", "hiroi_immersionkit_$n",
        )
        val tatoebaOnly = html.examples(listOf(
            "tatoeba" to Result.success(listOf(tatoeba(1, furigana = " 手紙[てがみ]が 届[とど]く。", audio = "https://api.tatoeba.org/v1/audios/7/file"), tatoeba(2))),
            "immersion-kit" to Result.failure(IllegalStateException("Immersion Kit didn't answer")),
        ))
        // Without Immersion Kit's, all hidden behind a button, each with its furigana (the word in bold), translation, recording and credit (without its link)
        assertTrue(tatoebaOnly, tatoebaOnly.startsWith(
            "<div class=\"example\" hidden><div class=\"example-sentence\" lang=\"ja\"><ruby><rb>手紙</rb><rt>てがみ</rt></ruby>が<b><ruby><rb>届</rb><rt>とど</rt></ruby>く</b>。" +
                " <button class=\"example-audio\" data-url=\"https://api.tatoeba.org/v1/audios/7/file\" onclick=\"hiroi({type: 'playExample', url: this.dataset.url})\">🔊</button></div>" +
                "<div class=\"example-translation\">The letter arrives.</div><div class=\"example-credit\">Tatoeba #1 (CC BY 2.0 FR)</div></div>",
        ))
        // The word in bold where there's no furigana; a source that can't be reached says nothing
        assertTrue(tatoebaOnly, "<div class=\"example\" hidden><div class=\"example-sentence\" lang=\"ja\">手紙が<b>届く</b>。</div>" in tatoebaOnly)
        assertTrue(tatoebaOnly, tatoebaOnly.endsWith("<button class=\"example-more\" onclick=\"moreExamples(this)\">Examples (2)</button>"))

        // Immersion Kit's first shown, with its picture's thumbnail; the others taking turns, in the sources' order
        val both = html.examples(listOf(
            "tatoeba" to Result.success(listOf(tatoeba(1), tatoeba(2))),
            "immersion-kit" to Result.success(listOf(immersionKit(1), immersionKit(2), immersionKit(3))),
        ))
        assertTrue(both, both.startsWith(
            "<div class=\"example\"><div class=\"example-image\" role=\"button\" aria-label=\"Picture\" data-url=\"https://example.org/1.jpg\" onclick=\"viewExampleImage(this)\"></div>" +
                "<div class=\"example-sentence\" lang=\"ja\">声が<b>届く</b>",
        ))
        val order = Regex("Tatoeba #\\d|Show \\d").findAll(both).map { it.value }.toList()
        assertEquals(listOf("Show 1", "Tatoeba #1", "Show 2", "Tatoeba #2", "Show 3"), order)
        assertTrue(both, both.endsWith("<button class=\"example-more\" onclick=\"moreExamples(this)\">More examples (4)</button>"))
        assertFalse(both, "example-more" in html.examples(listOf("immersion-kit" to Result.success(listOf(immersionKit(1))))))

        // Nothing at all when no source has one
        assertEquals("", html.examples(listOf("tatoeba" to Result.success(emptyList()), "immersion-kit" to Result.failure(IllegalStateException()))))
    }

    @Test
    fun showsThePhonesExamplesInGroupsByTheParticleAfterOrBeforeTheWord() {
        val html = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), exampleSources = { listOf("tatoeba") })
        fun example(n: Int) = Example("tatoeba", "時間は十分だ。", 3..4, "", "Time is enough.", null, null, "Tatoeba #$n", "hiroi_tatoeba_$n")
        val after = ResultsHtml.CorpusSide(
            false,
            listOf(ExampleCorpus.Group("だ", 3), ExampleCorpus.Group(null, 1)),
            mapOf("だ" to listOf(example(1), example(2)), null to listOf(example(3))),
        )
        val before = ResultsHtml.CorpusSide(true, listOf(ExampleCorpus.Group("は", 4)), mapOf("は" to listOf(example(1))))
        val corpus = html.corpusExamples(listOf(after, before))
        // Closed at first, behind a button saying how many there are
        assertTrue(corpus, corpus.startsWith(
            "<div class=\"example-corpus\"><button class=\"example-more example-open\" aria-expanded=\"false\" onclick=\"toggleCorpus(this)\">Tatoeba: 4 sentences</button>" +
                "<div class=\"example-sides\" hidden><div class=\"example-switch\" role=\"tablist\">" +
                "<button role=\"tab\" aria-selected=\"true\" data-side=\"after\" onclick=\"switchExampleSide(this)\">Particle after</button>" +
                "<button role=\"tab\" aria-selected=\"false\" data-side=\"before\" onclick=\"switchExampleSide(this)\">Particle before</button></div>" +
                "<div class=\"example-groups\" data-side=\"after\"><div class=\"example-group\" data-particle=\"だ\">" +
                "<div class=\"example-group-label\"><span lang=\"ja\">〜だ</span> <span class=\"example-share\">3 · 75.0%</span></div>" +
                "<div class=\"example\"><div class=\"example-sentence\" lang=\"ja\">時間は<b>十分</b>だ。</div>",
        ))
        // The rest of a group behind More, the others last; the groups by the particle before hidden until switched to
        assertTrue(corpus, "<button class=\"example-more\" onclick=\"moreGroupExamples(this)\">More (1)</button></div>" in corpus)
        assertTrue(corpus, "<div class=\"example-group\" data-particle=\"\"><div class=\"example-group-label\">Other <span class=\"example-share\">1 · 25.0%</span>" in corpus)
        assertTrue(corpus, "<div class=\"example-groups\" data-side=\"before\" hidden><div class=\"example-group\" data-particle=\"は\">" +
            "<div class=\"example-group-label\"><span lang=\"ja\">は〜</span> <span class=\"example-share\">4 · 100.0%</span></div>" in corpus)
        assertEquals("", html.corpusExamples(listOf(ResultsHtml.CorpusSide(false, emptyList(), emptyMap()))))

        // After the examples of the sources asked online, if any
        val row = html.examples(listOf("immersion-kit" to Result.success(emptyList())), corpus)
        assertEquals(corpus, row)
        assertTrue(html.examplePage(listOf(example(4))).startsWith("<div class=\"example\"><div class=\"example-sentence\" lang=\"ja\">時間は<b>十分</b>だ。"))
    }

    @Test
    fun showsEveryKanjiOfTheWordWhoseDictionaryOrPartsHaveIt() {
        val parts = KanjiParts("勉\t⿺免力\t1\n強\t⿰弓⿱厶虫\t1\n")
        // 勉 from a kanji dictionary, 強 only from its parts; 学 from neither
        val word = TermGroup(
            expression = "勉強学", reading = "", source = "勉強学", inflections = emptyList(),
            entries = listOf(TermEntry("勉強学", "", "", "", 0, """["x"]""", 0, "", "J", 1)), meta = emptyList(),
            kanji = listOf(KanjiEntry("勉", "ベン", "", "", listOf("exertion"), "KANJIDIC")),
        )
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), kanjiParts = { parts })
            .document(LookupResult(0, 3, listOf(word), emptyList()), null, emptyMap(), cards = false)
        // 勉 and 強 can be tapped for their cards, 学 can't
        assertTrue(page, "aria-controls=\"kanji0-0\" onclick=\"toggleKanji(this, event)\">勉</span>" in page)
        assertTrue(page, "aria-controls=\"kanji0-1\" onclick=\"toggleKanji(this, event)\">強</span>学" in page)
        val card = page.substringAfter("<div class=\"kanji-character\" lang=\"ja\">強</div>").substringBefore("</div></div></div>")
        assertTrue(card, card.startsWith("<div><div class=\"kanji-parts\" lang=\"ja\"><div><span class=\"kanji-label\">Parts</span> "))
        assertFalse(card, "kanji-dictionary" in card)
        assertFalse(page, "kanji-character\" lang=\"ja\">学" in page)
    }

    @Test
    fun numbersDefinitionsWithTheirDictionary() {
        assertTrue(html, ">★</span></span><span class=\"tag dictionary\" title=\"Jitendex\" data-details=\"Jitendex\" role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">Jitendex</span></span>" in html)
        // Each item with its place, for marking it (MARKS)
        assertTrue(html, "<ul class=\"glossary-items\"><li class=\"glossary-item\" data-item=\"0\">to reach</li><li class=\"glossary-item\" data-item=\"1\">to arrive</li></ul>" in html)
        assertTrue("dictionary names are escaped", "JMdict &lt;b&gt;" in html)
        assertFalse(html, "JMdict <b>" in html)
    }

    @Test
    fun coloursTagsByTheirCategoryAndShowsTheirNotesOnATap() {
        val bank = mapOf(
            "Jitendex" to listOf(TagInfo("★", "popular", -10, "high priority entry", 0), TagInfo("v5", "partOfSpeech", 0, "Godan verb", 0), TagInfo("ateji", "expression", 0, "ateji reading", 0)),
            "NHK" to listOf(TagInfo("東京", "", 0, "Tokyo accent", 0)),
        )
        val grouped = term.copy(
            headwords = listOf(Headword("届く", "とどく"), Headword("屆く", "とどく")),
            entries = term.entries + TermEntry("屆く", "とどく", "", "v5", 0, "[\"to reach\"]", 0, "ateji", "Jitendex", 1),
            meta = term.meta + TermMeta("届く", "ipa", """[{"reading":"とどく","transcriptions":[{"ipa":"[to̞do̞kɯ̟]","tags":["東京"]}]}]""", "NHK", 4),
        )
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 6, listOf(grouped), emptyList()), null, emptyMap(), cards = false,
            tags = { dictionary, names -> bank[dictionary].orEmpty().filter { it.name in names } },
        )
        assertTrue(page, "<span class=\"tag label\" data-category=\"popular\" title=\"high priority entry\" data-details=\"high priority entry\" " +
            "role=\"button\" tabindex=\"0\" onclick=\"showTag(this)\"><span class=\"label\">★</span></span>" in page)
        assertTrue("one with notes but no category is in default", "data-category=\"default\" title=\"Tokyo accent\"" in page)
        // A headword's tag, only for 屆く: tapped, it says so
        val headwordTags = page.substringAfter("<div class=\"tags headword-tags\">").substringBefore("</div>")
        assertTrue(headwordTags, "data-category=\"expression\"" in headwordTags)
        assertTrue(headwordTags, "data-headwords=\"&lt;span class=&quot;tag-details-disambiguation&quot;&gt;&lt;ruby&gt;屆" in headwordTags)
        assertTrue("before the inflections", page.indexOf("headword-tags") < page.indexOf("<div class=\"inflections\">"))
        assertTrue(page, ".tag[data-category=\"popular\"] .label { background: #025caa; }" in page)
        assertTrue(page, "function showTag(t)" in page)
    }

    @Test
    fun saysWhatADictionaryIsWhenItsTagIsTapped() {
        val summaries = mapOf(
            "Jitendex" to DictionarySummary("Jitendex", "2026.08.11", "Stephen Kraus", "Japanese-English dictionary", "https://jitendex.org", terms = 290000),
            "JPDB" to DictionarySummary("JPDB", "1", frequencies = 600000),
            "KANJIDIC" to DictionarySummary("KANJIDIC", "1", kanji = 13108),
        )
        val kanji = KanjiEntry("届", "カイ", "とど.く", "", listOf("deliver"), "KANJIDIC")
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), summaries = { summaries })
            .document(LookupResult(0, 6, listOf(term), listOf(kanji)), null, emptyMap(), cards = false)
        val jitendex = "Jitendex\nrev.2026.08.11\nAuthor: Stephen Kraus\nDescription: Japanese-English dictionary\nURL: https://jitendex.org\nTerm Count: 290000"
        assertTrue(page, "<span class=\"tag dictionary\" title=\"$jitendex\" data-details=\"$jitendex\"" in page)
        assertTrue(page, "data-details=\"JPDB\nDictionary size: 600000 terms\"" in page)
        // A kanji's dictionary, without its revision, with its number of kanji
        assertTrue(page, "data-details=\"KANJIDIC\nKanji Count: 13108\"" in page)
        // One with no summary: its title
        assertTrue(page, "data-details=\"JMdict &lt;b&gt;\"" in page)
    }

    @Test
    fun leavesOutTagsThatRepeatThePreviousDefinitionsWithCompactTags() {
        val bank = listOf(TagInfo("v5k", "partOfSpeech", 0, "Godan verb", 0), TagInfo("★", "popular", 0, "", 0))
        val three = term.copy(
            entries = listOf(
                TermEntry("届く", "とどく", "★ v5k", "v5", 0, "[\"to reach\"]", 0, "", "Jitendex", 1),
                TermEntry("届く", "とどく", "v5k", "v5", 0, "[\"to arrive\"]", 0, "", "Jitendex", 1),
                TermEntry("届く", "とどく", "v5k", "v5", 0, "[\"to be delivered\"]", 0, "", "JMdict", 2),
            ),
        )
        fun definitionTags(compact: Boolean): List<List<String>> = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(
                LookupResult(0, 6, listOf(three), emptyList()), null, emptyMap(), cards = false,
                tags = { _, names -> bank.filter { it.name in names } }, compactTags = compact,
            )
            .split("<div class=\"definition-tags\">").drop(1)
            .map { Regex("<span class=\"label\">([^<]*)</span>").findAll(it.substringBefore("</div>")).map { m -> m.groupValues[1] }.toList() }
        assertEquals(listOf(listOf("v5k", "★", "Jitendex"), listOf("v5k", "Jitendex"), listOf("v5k", "JMdict")), definitionTags(compact = false))
        // The part of speech and dictionary the definition before has; another dictionary's start anew
        assertEquals(listOf(listOf("v5k", "★", "Jitendex"), emptyList(), listOf("v5k", "JMdict")), definitionTags(compact = true))
    }

    private fun frequencyTags(average: Boolean, occurrenceBased: Set<String> = emptySet()): List<String> {
        val meta = listOf(
            TermMeta("届く", "freq", """[{"reading":"とどく","frequency":120}]""", "JPDB", 3),
            TermMeta("届く", "freq", """[{"reading":"とどく","frequency":{"value":200,"displayValue":"200㋕"}}]""", "JPDB", 3),
            TermMeta("届く", "freq", "[480]", "BCCWJ", 5),
            TermMeta("届く", "freq", "[30000]", "Counts", 6),
        )
        val html = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 2, listOf(term.copy(meta = meta)), emptyList()), null, emptyMap(), cards = false,
            frequencies = ResultsHtml.Frequencies(average, occurrenceBased),
        )
        // The tags hidden until the rank tag is tapped in brackets
        val hidden = html.substringAfter("<span class=\"more-tags\" hidden>", "").substringBefore("</span></span></span>") + "</span>"
        return Regex("<span class=\"tag frequency[^\"]*\"[^>]*><span class=\"label\"(?: role=\"img\" aria-label=\"([^\"]*)\">.*?|>([^<]*))</span><span class=\"value\">([^<]*)</span>")
            .findAll(html).map { m -> "${m.groupValues[1] + m.groupValues[2]}: ${m.groupValues[3]}".let { tag -> if (hidden.isNotEmpty() && m.value in hidden) "($tag)" else tag } }.toList()
    }

    @Test
    fun groupsFrequenciesByDictionaryOrAveragesThem() {
        assertEquals(listOf("JPDB: 120, 200㋕", "BCCWJ: 480", "Counts: 30000"), frequencyTags(average = false))
        // Harmonic mean of each list's lowest value: 3 / (1/120 + 1/480 + 1/30000)
        // Each list's tag after it, shown when it's tapped
        assertEquals(listOf("Rank: 287", "(JPDB: 120, 200㋕)", "(BCCWJ: 480)", "(Counts: 30000)"), frequencyTags(average = true))
        assertEquals(listOf("Rank: 192", "(JPDB: 120, 200㋕)", "(BCCWJ: 480)", "(Counts: 30000)"), frequencyTags(average = true, occurrenceBased = setOf("Counts")))
        // One list of ranks left: no mean of one, each list's tag
        assertEquals(listOf("JPDB: 120, 200㋕", "BCCWJ: 480", "Counts: 30000"), frequencyTags(average = true, occurrenceBased = setOf("BCCWJ", "Counts")))
    }

    @Test
    fun theAverageFrequencyTagShowsTheRankInKanaBesideIfItsLower() {
        fun kana(value: Int) = """[{"reading":"とどく","frequency":{"value":$value,"displayValue":"$value㋕"}}]"""
        fun value(vararg meta: TermMeta, expression: String = "届く") = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 2, listOf(term.copy(expression = expression, headwords = listOf(Headword(expression, "とどく")), meta = meta.map { it.copy(expression = expression) })), emptyList()), null, emptyMap(), cards = false,
            frequencies = ResultsHtml.Frequencies(average = true),
        ).substringAfter("<span class=\"value\">").substringBefore("</span><span class=\"more\">")
        // Mostly written in kana: the spelling's mean, then that in kana, compared in the lists that rank it in kana (740 and 400 against 3000 and 3200)
        assertEquals(
            "2285<span class=\"kana-rank\"> · 519<span role=\"img\" aria-label=\" in kana\">㋕</span></span>",
            value(TermMeta("", "freq", "[3000]", "JPDB", 3), TermMeta("", "freq", kana(740), "JPDB", 3), TermMeta("", "freq", "[3200]", "Jiten", 4), TermMeta("", "freq", kana(400), "Jiten", 4), TermMeta("", "freq", "[1500]", "BCCWJ", 5)),
        )
        // Lower than the mean of all lists but not than its spelling's in JPDB: not shown
        assertEquals("287", value(TermMeta("", "freq", "[120]", "JPDB", 3), TermMeta("", "freq", kana(200), "JPDB", 3), TermMeta("", "freq", "[480]", "BCCWJ", 5), TermMeta("", "freq", "[30000]", "Counts", 6)))
        // A word written in kana has only ranks in kana, its spelling's
        assertEquals("160", value(TermMeta("", "freq", kana(120), "JPDB", 3), TermMeta("", "freq", "[240]", "BCCWJ", 5), expression = "とどく"))
    }

    @Test
    fun theAverageFrequencyTagShowsEachListsWhenTapped() {
        fun page(meta: List<TermMeta>) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).document(
            LookupResult(0, 2, listOf(term.copy(meta = meta)), emptyList()), null, emptyMap(), cards = false,
            frequencies = ResultsHtml.Frequencies(average = true),
        )
        val html = page(listOf(TermMeta("届く", "freq", "[120]", "JPDB", 3), TermMeta("届く", "freq", "[480]", "BCCWJ", 5)))
        assertTrue(html, "<span class=\"tag frequency average\" role=\"button\" tabindex=\"0\" aria-expanded=\"false\" onclick=\"moreTags(this)\">" +
            "<span class=\"label\" role=\"img\" aria-label=\"Rank\"><svg " in html)
        // No count of the lists; − only while they show
        assertTrue(html, "<span class=\"value\">192</span><span class=\"more\">−</span></span><span class=\"more-tags\" hidden><span class=\"tag frequency\"" in html)
        assertTrue(html, ".tag.average[aria-expanded=\"false\"] .more { display: none; }" in html)
        assertTrue(html, "function moreTags(t)" in html)
        // One list: its own tag, no average of one
        val one = page(listOf(TermMeta("届く", "freq", "[120]", "JPDB", 3)))
        assertFalse(one, "frequency average" in one)
        assertTrue(one, "<span class=\"label\">JPDB</span><span class=\"value\">120</span>" in one)
    }

    @Test
    fun showsOnePronunciationInTheTagsUntilPlusShowsAll() {
        val more = TermMeta("届く", "pitch", """[{"reading":"とどく","pitches":[{"position":0}]}]""", "NHK", 4)
        val ipa = TermMeta("届く", "ipa", """[{"reading":"とどく","transcriptions":[{"ipa":"[to̞do̞kɯ̟]"}]}]""", "Wiktionary IPA", 5)
        fun page(meta: List<TermMeta>) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
            .document(LookupResult(0, 6, listOf(term.copy(meta = meta)), emptyList()), null, emptyMap(), cards = false)
        // In the tags' row, though there are no other tags
        val html = page(term.meta.filter { it.mode == "pitch" } + more + ipa)
        assertTrue(html, "<div class=\"tags\"><ul class=\"pronunciation-group-list\">" in html)
        // The first a pill that shows them all, saying how many more there are
        val pill = "<li class=\"pronunciation first\" role=\"button\" tabindex=\"0\" aria-label=\"All pronunciations\" aria-expanded=\"false\" onclick=\"morePronunciations(this)\" data-pronunciation-type=\"pitch-accent\" lang=\"ja\">"
        val count = "<span class=\"more\" data-more=\"+2\">+2</span></li>"
        assertTrue(html, pill in html && count in html)
        assertTrue(html, html.indexOf(pill) < html.indexOf("pronunciation-downstep-notation-number\">2<") && html.indexOf("pronunciation-downstep-notation-number\">2<") < html.indexOf(count) && html.indexOf(count) < html.indexOf("pronunciation-downstep-notation-number\">0<"))
        assertTrue(html, "function morePronunciations(b)" in html)
        // Its dictionary and tags only once it's tapped
        assertTrue(html, ".tags > .pronunciation-group-list:not(.all) .tag { display: none; }" in html)
        // Just one: still a pill, for its dictionary, without a count
        val one = page(term.meta)
        assertTrue(one, "morePronunciations(this)" in one)
        assertFalse(one, "data-more=" in one.substringAfter("pronunciation first").substringBefore("</li>"))
    }

    @Test
    fun makesThePageInParts() {
        val other = term.copy(expression = "届ける", reading = "とどける")
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).Page(
            LookupResult(0, 6, listOf(term, other), emptyList()), AnkiStatus.ASKING,
            styles = mapOf("Jitendex" to "span { color: red; }", "JMdict <b>" to "li { color: blue; }"), cards = false,
        )
        // The first definition only, with the styles it needs; the Anki tags wait hidden for Anki
        val first = page.first(budget = 1)
        assertTrue(first, "5-dan" in first && "color: red" in first)
        assertFalse(first, "to reach" in first || "color: blue" in first || "definitions1" in first)
        assertTrue(first, "<span class=\"tag not-anki asking\" id=\"anki0\">" in first)
        // Then the other styles, the first result's other definitions, and the other result
        val rest = page.rest()!!
        assertTrue(rest, rest.startsWith("addStyles(") && "color: blue" in rest)
        assertTrue(rest, rest.indexOf("addDefinitions(0,") in 0 until rest.indexOf("to reach"))
        assertTrue(rest, rest.indexOf("addResults(") in 0 until rest.indexOf("id=\\\"definitions1\\\""))
        assertEquals(null, page.rest())
    }

    @Test
    fun showsResultsInThePageThatStaysLoaded() {
        val results = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
        val shell = results.shell()
        assertTrue(shell, "function showResults(" in shell && "<body></body>" in shell)
        // The body to show, and each dictionary's styles for the page to add unless it has them
        val show = results.Page(LookupResult(0, 6, listOf(term), emptyList()), null, mapOf("Jitendex" to "span { color: red; }"), cards = false).show()
        assertTrue(show, show.startsWith("showResults({\"Jitendex\":\".glossary[data-dictionary=\\\"Jitendex\\\"] {\\nspan { color: red; }"))
        assertTrue(show, "to reach" in show && "<body>" !in show)
        // Not those the page has already
        val again = results.Page(LookupResult(0, 6, listOf(term), emptyList()), null, mapOf("Jitendex" to "span { color: red; }"), cards = false, hasStyles = { true }).show()
        assertTrue(again, again.startsWith("showResults({},"))
    }

    @Test
    fun buttonsTheScriptMakesKeepTheirTapsWhenResultsComeBack() {
        val shell = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA")).shell()
        // popResults puts results back as HTML, which keeps a tap set as an attribute but not one set as a property:
        // the bar back of results two lookups deep did nothing once they were back
        assertTrue(shell, "document.body.innerHTML = s.html" in shell)
        assertTrue(shell, "b.setAttribute('onclick', \"hiroi({type: 'back'})\")" in shell)
        assertTrue(shell, "t.setAttribute('onclick', 'showTag(this)')" in shell)
        assertFalse(shell, ".onclick =" in shell)
    }

    @Test
    fun takesTheTextSizeAndCustomCssChosen() {
        var look = ResultsHtml.Look(18, ".glossary { color: teal; } /* </style><script> */")
        val results = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), look = { look })
        val shell = results.shell()
        // Last among the styles, so it wins over the dictionaries' (added before it), and it can't end its element
        assertTrue(shell, "<style id=\"look\">:root { font-size: 18px; --long-lines: 70; }\n.glossary { color: teal; } /* <\\/style><script> */</style><script>" in shell)
        assertTrue(shell, "document.head.insertBefore(s, document.getElementById('look'))" in shell)
        fun show() = results.Page(LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false).show()
        assertTrue("the page has it", show().startsWith("showResults("))
        // Changed while the page stays loaded: the next results bring it, once
        look = ResultsHtml.Look(20)
        val changed = show()
        assertTrue(changed, changed.startsWith("setLook(\":root { font-size: 20px; --long-lines: 70; }\\n\");showResults("))
        // Long results' lines too, 0 for off
        look = ResultsHtml.Look(20, longLines = 0)
        assertTrue(show().startsWith("setLook(\":root { font-size: 20px; --long-lines: 0; }\\n\");showResults("))
        assertTrue(show().startsWith("showResults("))
    }

    @Test
    fun givesEachResultAShowMoreButton() {
        val page = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"))
        val first = page.Page(LookupResult(0, 6, listOf(term, term), emptyList()), null, emptyMap(), cards = false)
        // After each result's definitions, also when the page ends in the middle of one (the rest go into its list)
        val html = first.first(budget = 1)
        assertEquals(html, 1, Regex("</ol><button class=\"long-toggle\" aria-expanded=\"false\" onclick=\"toggleLong\\(this\\)\"></button><details class=\"conjugations\"").findAll(html).count())
        val rest = first.rest()!!
        assertTrue(rest, "addResults(" in rest && "toggleLong(this)" in rest)
        // The page measures them, shown or not by the look's lines
        assertTrue(html, "function checkLong(" in html && "--long-lines" in html)
    }

    @Test
    fun scopesEachDictionarysStyles() {
        assertTrue(html, ".glossary[data-dictionary=\"Jitendex\"] {\nspan[data-sc-class=\"tag\"] { color: red; }\n}" in html)
    }

    @Test
    fun definitionsCollapseAsTheirDictionarySays() {
        fun page(mode: String) = ResultsHtml(ResultsHtml.Colors("#000000", "#666666", "#0055AA"), collapsible = { mapOf("Jitendex" to mode) })
            .document(LookupResult(0, 6, listOf(term), emptyList()), null, emptyMap(), cards = false)
        fun li(page: String) = Regex("<li[^>]*><div class=\"definition-tags\">").findAll(page).map { it.value }.toList()
        // Only Jitendex's; measured by the page unless forced
        assertEquals(listOf("<li class=\"collapse-check collapsed\"><div class=\"definition-tags\">", "<li><div class=\"definition-tags\">"), li(page("collapsed")))
        assertEquals("<li class=\"collapse-check\"><div class=\"definition-tags\">", li(page("expanded")).first())
        assertEquals("<li class=\"collapsible collapsed\"><div class=\"definition-tags\">", li(page("force-collapsed")).first())
        assertTrue("<button class=\"expand\" aria-label=\"Show all\" aria-expanded=\"false\" onclick=\"toggleCollapsed(this)\"></button></li>" in page("force-collapsed"))
        assertTrue("<button class=\"expand\" aria-label=\"Show all\" aria-expanded=\"true\"" in page("force-expanded"))
        assertEquals(1, Regex("class=\"expand\"").findAll(page("expanded")).count())
        assertTrue("class=\"expand\"" !in html)
    }
}
