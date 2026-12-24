package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.ConjugationTable
import io.github.kvth.hiroi.KanjiCards
import io.github.kvth.hiroi.Ruby
import io.github.kvth.hiroi.audio.AudioInfo
import io.github.kvth.hiroi.audio.WordAudio
import io.github.kvth.hiroi.dictionary.FrequencySort
import io.github.kvth.hiroi.dictionary.KanjiEntry
import io.github.kvth.hiroi.dictionary.TermEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import io.github.kvth.hiroi.dictionary.TermMeta
import io.github.kvth.hiroi.dictionary.Yomitan
import io.github.kvth.hiroi.japanese.Deinflector
import io.github.kvth.hiroi.japanese.KanjiParts
import io.github.kvth.hiroi.japanese.KanjiStrokes
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.time.LocalDateTime

class CardCreatorTest {
    private val requests = mutableListOf<JSONObject>()

    /** The note type's Styling, and the error AnkiConnect gives for it (AnkiConnect Android's) */
    private var styling = ".card { }"
    private var stylingError: String? = null

    /** Note 7's Notes field */
    private var notes = ""

    /** Anki with one note, 食べる (id 7), whose fields are Word, Meaning and Notes ([notes]). */
    private val anki = AnkiConnect(null) { body ->
        val request = JSONObject(body).also { requests += it }
        val params = request.getJSONObject("params")
        val result: Any = when (request.getString("action")) {
            "canAddNotes" -> {
                val notes = params.getJSONArray("notes")
                JSONArray((0 until notes.length()).map { notes.getJSONObject(it).getJSONObject("fields").optString("Word") != "食べる" })
            }
            "findNotes" -> JSONArray(if ("Word:食べる" in params.getString("query")) listOf(7L) else emptyList())
            "notesInfo" -> JSONArray().put(
                JSONObject().put("noteId", 7).put(
                    "fields",
                    JSONObject()
                        .put("Word", JSONObject().put("value", "食べる").put("order", 0))
                        .put("Meaning", JSONObject().put("value", "old meaning").put("order", 1))
                        .put("Notes", JSONObject().put("value", notes).put("order", 2)),
                ),
            )
            "updateNoteFields", "updateNoteTags", "changeDeck" -> JSONObject.NULL
            "findCards" -> JSONArray(listOf(70L, 71L))
            "addNote" -> 42
            "storeMediaFile" -> params.getString("filename")
            "modelStyling" -> stylingError?.let { return@AnkiConnect JSONObject().put("result", JSONObject.NULL).put("error", it).toString() }
                ?: JSONObject().put("css", styling)
            "updateModelStyling" -> JSONObject.NULL.also { styling = params.getJSONObject("model").getString("css") }
            else -> error("unexpected action")
        }
        JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
    }

    private val format = CardFormat(
        deck = "Mining::Core", model = "Vocab",
        fields = linkedMapOf("Word" to "{expression}", "Meaning" to "new meaning", "Notes" to "{selection}"),
    )

    /** What each pass of the renderer got: requirements and media (both null in the first pass). */
    private val passes = mutableListOf<Pair<JSONArray?, JSONObject?>>()

    /**
     * Stands in for Yomitan's templates: {expression} is the word; {selection} needs the
     * selection and sentence furigana, as Yomitan's markers report such needs, and shows what
     * was injected for them in the second pass.
     */
    private fun renderer(format: CardFormat) = NoteRenderer { data, requirements, media ->
        passes += requirements to media
        val needs = JSONArray()
        val fields = format.fields.mapValues { (_, template) ->
            if ("{selection}" in template) {
                needs.put(JSONObject().put("type", "popupSelectionText")).put(JSONObject().put("type", "textFurigana").put("text", data.text))
            }
            template.replace("{expression}", data.term.expression).replace("{selection}", media?.optString("selectionText").orEmpty())
        }
        RenderedNote(fields, listOf("Template render error for {x}").filter { "{x}" in format.fields.values.joinToString() }, needs)
    }

    private fun creator(format: CardFormat = this.format) = CardCreator(format, anki, renderer(format))

    private fun term(word: String) = TermGroup(word, "", word, emptyList(), emptyList(), emptyList())

    private fun card(word: String) =
        CardData(term(word), word, 0, word.length, parse = { listOf(listOf(Furigana.Segment(it, "よみ"))) }, selection = "選択")

    private fun query() = requests.last { it.getString("action") == "findNotes" }.getJSONObject("params").getString("query")

    @Test
    fun theGlossarySummaryHasALineForEachLanguage() {
        fun entry(glossary: String, dictionary: String) = TermEntry("新しい", "あたらしい", "", "adj-i", 0, glossary, 0, "", dictionary)
        val term = TermGroup("新しい", "あたらしい", "新しい", emptyList(), listOf(entry("[\"new\", \"<novel>\"]", "Jitendex"), entry("[\"neu\"]", "Wadoku")), emptyList())
        val languages = mapOf("Jitendex" to "en", "Wadoku" to "de")
        val fields = mapOf("Short" to "{glossary-summary}", "Plain" to "{glossary-summary-plain}")
        val filled = hiroiMarkers(fields, CardData(term, "", 0, 3), languages).first
        assertEquals(
            "<div class=\"hiroi-summary\"><div class=\"hiroi-summary-line\" lang=\"en\">new; &lt;novel&gt;</div>" +
                "<div class=\"hiroi-summary-line\" lang=\"de\"><span class=\"hiroi-summary-language\">DE</span> neu</div></div>",
            filled["Short"],
        )
        assertEquals("new; &lt;novel&gt;<br>DE neu", filled["Plain"])
        // Of the meanings marked, if some are; empty without any
        val marked = term.copy(entries = listOf(entry("[\"neu\"]", "Wadoku")))
        assertEquals("DE neu", hiroiMarkers(fields, CardData(term, "", 0, 3, marked = marked), languages).first["Plain"])
        assertEquals(mapOf("Short" to "", "Plain" to ""), hiroiMarkers(fields, CardData(term("新しい"), "", 0, 3), languages).first)
    }

    @Test
    fun aWordLinkHasTheWordAndItsReading() {
        assertEquals("hiroi://word?term=%E9%A3%9F%E3%81%B9%E3%82%8B&reading=%E3%81%9F%E3%81%B9%E3%82%8B", wordLink("食べる", "たべる"))
        assertEquals("hiroi://word?term=%E3%81%99%E3%82%8B", wordLink("する", "する"))
        assertEquals("hiroi://word?term=a%20b", wordLink("a b", ""))
    }

    @Test
    fun findsTheNotesEachTermWouldDuplicate() {
        assertEquals(listOf(listOf(7L), emptyList()), creator().duplicates(listOf(term("食べる"), term("届く"))))
        // One canAddNotes for all, with the headword in the first field as Yomitan checks it,
        // then a search only for the duplicate: in the note type, anywhere in the collection
        assertEquals(listOf("canAddNotes", "findNotes"), requests.map { it.getString("action") })
        assertEquals("\"note:Vocab\" \"Word:食べる\"", query())
        assertTrue("no rendering for the check", passes.isEmpty())
    }

    @Test
    fun searchesInTheDuplicateScope() {
        creator(format.copy(duplicateScope = "deck")).duplicates(listOf(term("食べる")))
        assertEquals("\"deck:Mining::Core\" \"note:Vocab\" \"Word:食べる\"", query())
        creator(format.copy(duplicateScope = "deck-root", checkAllModels = true)).duplicates(listOf(term("食べる")))
        assertEquals("\"deck:Mining\" \"Word:食べる\"", query())
        val options = requests.last { it.getString("action") == "canAddNotes" }
            .getJSONObject("params").getJSONArray("notes").getJSONObject(0).getJSONObject("options")
        assertEquals("deck", options.getString("duplicateScope"))
        assertEquals("Mining", options.getJSONObject("duplicateScopeOptions").getString("deckName"))
        assertTrue(options.getJSONObject("duplicateScopeOptions").getBoolean("checkChildren"))
    }

    @Test
    fun withAContextFieldADuplicateHasTheSameContext() {
        val context = format.copy(fields = linkedMapOf("Word" to "{expression}", "Meaning" to "new meaning", "Notes" to "from the format"), contextField = "Notes")
        // 食べる's note has no context: a card without one duplicates it, one with a context doesn't
        assertEquals(listOf(listOf(7L), emptyList()), creator(context).duplicates(listOf(term("食べる"), term("届く"))))
        assertEquals(listOf(emptyList<Long>()), creator(context).duplicates(listOf(term("食べる")), "hang"))
        assertEquals(listOf(WordNote(7, "", studied = false)), creator(context).wordNotes(term("食べる")))
        // With one, the same context (as text, without the HTML) is the duplicate
        notes = "<b>hang</b>"
        assertEquals(listOf(listOf(7L)), creator(context).duplicates(listOf(term("食べる")), " hang "))
        assertEquals(listOf(emptyList<Long>()), creator(context).duplicates(listOf(term("食べる"))))
        assertEquals(listOf(WordNote(7, "hang", studied = false)), creator(context).wordNotes(term("食べる")))
        assertEquals(emptyList<WordNote>(), creator(context).wordNotes(term("届く")))
        // Compared as typed: brackets kept, the HTML's entities and spaces as text
        notes = "hang [up]&nbsp;&amp; down"
        assertEquals(listOf(listOf(7L)), creator(context).duplicates(listOf(term("食べる")), "hang [up]  & down"))
        assertEquals("hang [up] & down", creator(context).wordNotes(term("食べる")).single().context)
        // Without a context field, a context changes nothing, and the notes have none
        assertEquals(listOf(listOf(7L)), creator().duplicates(listOf(term("食べる")), "multiply"))
        assertEquals(listOf(WordNote(7, "", studied = false)), creator().wordNotes(term("食べる")))
    }

    @Test
    fun aCardWithAContextOfItsOwnIsAddedThoughDuplicatesArePrevented() {
        val context = format.copy(
            fields = linkedMapOf("Word" to "{expression}", "Meaning" to "new meaning", "Notes" to "from the format"),
            contextField = "Notes", duplicateBehavior = "prevent",
        )
        notes = "hang"
        fun add(edits: CardEdits) = creator(context).add(CardData(term("食べる"), "食べる", 0, 3, edits = edits), null)
        fun added() = requests.last { it.getString("action") == "addNote" }.getJSONObject("params").getJSONObject("note")
        assertEquals(42L, add(CardEdits(context = "multiply")).noteId)
        // Anki only knows the first field, so it's told to add it; the context is all the field gets
        assertTrue(added().getJSONObject("options").getBoolean("allowDuplicate"))
        assertEquals("multiply", added().getJSONObject("fields").getString("Notes"))
        // Without a context it's a note of its own too, as 食べる's has one; the field is empty
        add(CardEdits())
        assertEquals("", added().getJSONObject("fields").getString("Notes"))
        // The same context is a duplicate
        val adds = requests.count { it.getString("action") == "addNote" }
        assertTrue(runCatching { add(CardEdits(context = "hang")) }.exceptionOrNull() is DuplicateNoteException)
        assertEquals(adds, requests.count { it.getString("action") == "addNote" })
    }

    @Test
    fun anotherNoteChosenIsAddedThoughDuplicatesArePrevented() {
        val prevented = format.copy(duplicateBehavior = "prevent")
        val data = CardData(term("食べる"), "食べる", 0, 3)
        assertTrue(runCatching { creator(prevented).add(data, null) }.exceptionOrNull() is DuplicateNoteException)
        assertEquals(42L, creator(prevented).add(data, null, allowDuplicate = true).noteId)
        val note = requests.last { it.getString("action") == "addNote" }.getJSONObject("params").getJSONObject("note")
        assertTrue(note.getJSONObject("options").getBoolean("allowDuplicate"))
    }

    @Test
    fun checksNothingWhenTurnedOff() {
        assertEquals(listOf(emptyList<Long>()), creator(format.copy(checkForDuplicates = false)).duplicates(listOf(term("食べる"))))
        assertTrue(requests.isEmpty())
    }

    @Test
    fun takesTheWordAudioFromThePanelsDownloads() {
        val format = format.copy(fields = linkedMapOf("Word" to "{expression}", "Audio" to "{audio}"))
        val fetched = mutableListOf<String>()
        val audio = WordAudio({ url -> fetched += url; byteArrayOf(1) }, noAudio = "")
        val renderer = NoteRenderer { data, _, media ->
            val needs = JSONArray().put(JSONObject().put("type", "audio"))
            RenderedNote(mapOf("Word" to data.term.expression, "Audio" to media?.optString("audio").orEmpty()), emptyList(), needs)
        }
        val panel = mutableListOf<AudioInfo>()
        val data = CardData(TermGroup("届く", "とどく", "届く", emptyList(), emptyList(), emptyList()), "届く", 0, 2, downloadAudio = { panel += it; byteArrayOf(2) })
        CardCreator(format, anki, renderer, audio = audio).add(data, null)
        // The panel's download (what it played, if it did), not one of the card's own
        assertEquals(listOf(WordAudio.jpod101Url("届く", "とどく")), panel.map { it.url })
        assertTrue(fetched.isEmpty())
        val stored = requests.single { it.getString("action") == "storeMediaFile" }.getJSONObject("params")
        assertEquals("hiroi_audio_届く_とどく.mp3", stored.getString("filename"))
    }

    @Test
    fun rendersTwiceWithTheMediaTheFieldsNeed() {
        val added = creator().add(card("届く"), null)
        assertEquals(42, added.noteId)
        // First pass without media; the second gets what the first asked for
        assertEquals(2, passes.size)
        assertNull(passes[0].second)
        val media = passes[1].second!!
        assertEquals("選択", media.getString("selectionText"))
        val segment = media.getJSONObject("parsedText").getJSONArray("届く").getJSONArray(0).getJSONObject(0)
        assertEquals(mapOf("text" to "届く", "reading" to "よみ"), segment.toMap())
        val fields = requests.last().getJSONObject("params").getJSONObject("note").getJSONObject("fields")
        assertEquals("選択", fields.getString("Notes"))
    }

    @Test
    fun rendersOnceWithoutMedia() {
        creator(format.copy(fields = linkedMapOf("Word" to "{expression}", "Meaning" to "{x}"))).add(card("届く"), null).let {
            assertEquals(listOf("Template render error for {x}"), it.errors)
        }
        assertEquals(1, passes.size)
    }

    @Test
    fun overwritesFieldByFieldWithTheirModes() {
        // coalesce, Yomitan's default ("Fill if empty"): only the empty Notes gets the new value
        creator().overwrite(7, card("食べる"), null)
        val update = requests.last().getJSONObject("params").getJSONObject("note")
        assertEquals("updateNoteFields", requests.last().getString("action"))
        assertEquals(7, update.getLong("id"))
        assertEquals(mapOf("Notes" to "選択"), update.getJSONObject("fields").toMap())

        creator(format.copy(overwriteModes = mapOf("Meaning" to "append", "Notes" to "skip"))).overwrite(7, card("食べる"), null)
        assertEquals(
            mapOf("Meaning" to "old meaningnew meaning"),
            requests.last().getJSONObject("params").getJSONObject("note").getJSONObject("fields").toMap(),
        )
    }

    @Test
    fun aCardGetsWhatWasChosenForItByHand() {
        val edits = CardEdits(
            hint = "said <sarcastically>\n{really}",
            tags = listOf("nsfw", "hiroi", "check"),
            deck = "Mining::Manga",
            fields = mapOf("Meaning" to "my <own>\nmeaning", "Gone" to "no such field"),
        )
        val data = CardData(term("届く"), "届く", 0, 2, selection = "選択", edits = edits)
        creator().add(data, null)
        val note = requests.last { it.getString("action") == "addNote" }.getJSONObject("params").getJSONObject("note")
        // The field's text in place of the format's, as HTML; no field the note type hasn't
        assertEquals(mapOf("Word" to "届く", "Meaning" to "my &lt;own&gt;<br>meaning", "Notes" to "選択"), note.getJSONObject("fields").toMap())
        assertEquals("Mining::Manga", note.getString("deckName"))
        assertEquals(listOf("hiroi", "nsfw", "check"), note.getJSONArray("tags").toList())
        // {hint}, with no marker left in it
        assertEquals("said &lt;sarcastically&gt;<br>&#123;really}", hiroiMarkers(mapOf("Hint" to "{hint}"), data).first["Hint"])
        assertEquals("", hiroiMarkers(mapOf("Hint" to "{hint}"), card("届く")).first["Hint"])

        // Overwriting: by the field's mode, as the format's value would; deck and tags stay the note's
        creator(format.copy(overwriteModes = mapOf("Meaning" to "overwrite"))).overwrite(7, CardData(term("食べる"), "食べる", 0, 3, selection = "選択", edits = edits), null)
        assertEquals(
            mapOf("Meaning" to "my &lt;own&gt;<br>meaning", "Notes" to "選択"),
            requests.last().getJSONObject("params").getJSONObject("note").getJSONObject("fields").toMap(),
        )
    }

    @Test
    fun overwritingWithoutASentenceTakesTheOldOneOff() {
        notes = "old sentence"
        val withSentence = format.copy(fields = linkedMapOf("Word" to "{expression}", "Meaning" to "new meaning", "Notes" to "{sentence}"))
        val sentenceRenderer = NoteRenderer { data, _, _ ->
            RenderedNote(withSentence.fields.mapValues { (_, template) -> template.replace("{expression}", data.term.expression).replace("{sentence}", data.sentence.text) }, emptyList(), JSONArray())
        }
        fun overwrite(format: CardFormat, sentence: CardSentence?) {
            requests.clear()
            CardCreator(format, anki, sentenceRenderer).overwrite(7, CardData(term("食べる"), "食べる。", 0, 3, edits = CardEdits(sentence)), null)
        }
        fun updated() = requests.lastOrNull { it.getString("action") == "updateNoteFields" }?.getJSONObject("params")?.getJSONObject("note")?.getJSONObject("fields")?.toMap()

        // Left off in the card's dialog: the field with only the sentence is emptied, whatever its mode says
        overwrite(withSentence, CardSentence("", 0))
        assertEquals(mapOf("Notes" to ""), updated())
        overwrite(withSentence.copy(overwriteModes = mapOf("Notes" to "coalesce-new")), CardSentence("", 0))
        assertEquals(mapOf("Notes" to ""), updated())
        // But not one that's never overwritten
        overwrite(withSentence.copy(overwriteModes = mapOf("Notes" to "skip")), CardSentence("", 0))
        assertNull(updated())
        // The sentence around the word goes by the field's mode, as before: kept where there is one
        overwrite(withSentence, null)
        assertNull(updated())
    }

    @Test
    fun replacingANoteMakesItTheCardAsItWouldBeAdded() {
        notes = "old notes"
        // Even skipped, and emptied: every field as the card has it
        val replacing = format.copy(fields = linkedMapOf("Word" to "{expression}", "Meaning" to "new meaning"), overwriteModes = mapOf("Meaning" to "skip"))
        creator(replacing).overwrite(7, CardData(term("食べる"), "食べる", 0, 3, edits = CardEdits(tags = listOf("manga"), deck = "Mining::Manga")), null, replace = true)
        val actions = requests.map { it.getString("action") }
        assertEquals(listOf("updateNoteFields", "updateNoteTags", "findCards", "changeDeck"), actions.dropWhile { it != "updateNoteFields" })
        fun params(action: String) = requests.last { it.getString("action") == action }.getJSONObject("params")
        assertEquals(mapOf("Meaning" to "new meaning", "Notes" to ""), params("updateNoteFields").getJSONObject("note").getJSONObject("fields").toMap())
        assertEquals(listOf("hiroi", "manga"), params("updateNoteTags").getJSONArray("tags").toList())
        assertEquals("Mining::Manga", params("changeDeck").getString("deck"))
        assertEquals(listOf(70L, 71L), params("changeDeck").getJSONArray("cards").toList().map { (it as Number).toLong() })
    }

    @Test
    fun aTranslationWrittenForTheCardIsntTranslatedAgain() {
        val data = CardData(term("雨"), "雨が降る。", 0, 1, translate = { error("not asked for") }, edits = CardEdits(translation = "It <rains>."))
        assertEquals(mapOf("Back" to "It &lt;rains&gt;.") to null, hiroiMarkers(mapOf("Back" to "{sentence-translation}"), data))
    }

    @Test
    fun aCardWithoutASentenceHasNoTranslation() {
        val data = CardData(term("雨"), "雨が降る。", 0, 1, translate = { error("not asked for") }, edits = CardEdits(CardSentence("", 0)))
        assertEquals("", data.sentence.text)
        assertEquals(mapOf("Back" to "[]") to null, hiroiMarkers(mapOf("Back" to "[{sentence-translation}]"), data))
    }

    @Test
    fun theScreenshotMarkersAllGetThePictureChosen() {
        val full = Screenshot { _, _ -> byteArrayOf(1) }
        val region = Screenshot { _, _ -> byteArrayOf(2) }
        val picture = Screenshot { _, _ -> byteArrayOf(3) }
        val box = ScreenshotBox(1, 2, 3, 4, 10, 10)
        val pictureBox = ScreenshotBox(0, 0, 1, 1, 5, 5)
        val screenshots = Screenshots(full, region, picture, box, pictureBox)
        fun Screenshots.all() = listOf(this.full, this.region, this.picture, this.box, this.pictureBox)
        assertEquals(screenshots.all(), screenshots.chosen(CardEdits.Picture.FORMAT).all())
        assertEquals(listOf(null, null, null, null, null), screenshots.chosen(CardEdits.Picture.NONE).all())
        assertEquals(listOf(full, full, full, box, box), screenshots.chosen(CardEdits.Picture.SCREEN).all())
        assertEquals(listOf(region, region, region, null, null), screenshots.chosen(CardEdits.Picture.REGION).all())
        assertEquals(listOf(picture, picture, picture, pictureBox, pictureBox), screenshots.chosen(CardEdits.Picture.PICTURE).all())
        // No picture under the text: the whole screen
        assertEquals(listOf(full, full, full, box, box), Screenshots(full, region, null, box).chosen(CardEdits.Picture.PICTURE).all())
    }

    @Test
    fun sentenceTranslationOnlyWhenAFieldHasIt() {
        val asked = mutableListOf<String>()
        val text = "昨日は晴れ。明日は雨が降る。"
        val data = CardData(term("雨"), text, 8, 9, translate = { asked += it; "It will <rain> {tomorrow}." })
        val (fields, error) = hiroiMarkers(mapOf("Word" to "{expression}", "Back" to "{sentence}<br>{sentence-translation}"), data)
        // The sentence of the word, translated once for both passes, as HTML with no marker left in it
        assertEquals(listOf("明日は雨が降る。"), asked)
        assertEquals("{sentence}<br>It will &lt;rain&gt; &#123;tomorrow}.", fields["Back"])
        assertEquals("{expression}", fields["Word"])
        assertNull(error)
        hiroiMarkers(mapOf("Back" to "{sentence-translation}"), data)
        assertEquals(1, asked.size)

        // Not asked for: no translation
        val untouched = CardData(term("雨"), text, 8, 9, translate = { error("not asked for") })
        assertEquals(mapOf("Word" to "{expression}") to null, hiroiMarkers(mapOf("Word" to "{expression}"), untouched))

        // Failed: empty, and why
        val failing = CardData(term("雨"), text, 8, 9, translate = { throw IllegalStateException("offline") })
        val (empty, reason) = hiroiMarkers(mapOf("Back" to "[{sentence-translation}]"), failing)
        assertEquals("[]", empty["Back"])
        assertEquals("sentence-translation: offline", reason)
    }

    @Test
    fun fillsHiroisOwnMarkers() {
        val term = TermGroup(
            "食べる", "たべる", "食べた", listOf("-た", "no such step"), emptyList(),
            listOf(TermMeta("食べる", "freq", "[300]", "JPDB"), TermMeta("食べる", "freq", "[900]", "JPDB"), TermMeta("食べる", "freq", "[5]", "Other")),
            kanji = listOf(
                KanjiEntry("食", "", "", "", emptyList(), "Empty"),
                KanjiEntry("食", "ショク ジキ", "く.う た.べる", "", listOf("eat", "food"), "KANJIDIC"),
                KanjiEntry("食", "ショク", "", "", listOf("食べる"), "Kanken"),
            ),
        )
        val data = CardData(term, "昨日、{ラーメン}を\n食べた。", 5, 8, frequencySort = FrequencySort("JPDB", ascending = true))
        data.screenshotRegion = "hiroi_screenshot_region_1.png"
        data.screenshotPicture = "hiroi_screenshot_picture_1.png"
        data.screenshotBox = ScreenshotBox(45, 1476, 1035, 1626, 1080, 2400)
        data.screenshotPictureBox = ScreenshotBox(0, 50, 500, 100, 1000, 500)
        val fields = mapOf(
            "Kanji" to "{kanji-meanings}|{kanji-readings}",
            "Conjugation" to "{conjugation-description}",
            "Context" to "{text-block}",
            "Rank" to "{frequency-sort-rank}",
            "Picture" to "{screenshot-region}",
            "Page" to "{screenshot-picture}",
            "Box" to "{screenshot-box}",
            "PictureBox" to "{screenshot-picture-box}",
            "Word" to "{expression}",
        )
        val (filled, error) = hiroiMarkers(fields, data)
        assertNull(error)
        // The first kanji dictionary that has something for the kanji
        assertEquals("食: eat, food|食: On ショク、ジキ · Kun く.う、た.べる", filled["Kanji"])
        assertEquals("-た: " + Deinflector.description("-た")!!.replace("\n", " ") + "<br>no such step", filled["Conjugation"])
        assertEquals("昨日、&#123;ラーメン}を<br>食べた。", filled["Context"])
        // Ranks: the lowest of the sorting dictionary's; occurrence counts: the highest
        assertEquals("300", filled["Rank"])
        assertEquals("900", hiroiMarkers(fields, CardData(term, "", 0, 0, frequencySort = FrequencySort("JPDB", ascending = false))).first["Rank"])
        assertEquals("""<img src="hiroi_screenshot_region_1.png">""", filled["Picture"])
        assertEquals("""<img src="hiroi_screenshot_picture_1.png">""", filled["Page"])
        // Where the box is in the screenshot, in percent of it; nothing without a box
        assertEquals("left: 4.17%; top: 61.5%; width: 91.67%; height: 6.25%;", filled["Box"])
        assertEquals("left: 0%; top: 10%; width: 50%; height: 10%;", filled["PictureBox"])
        assertEquals("left: 0%; top: 0%; width: 100%; height: 10%;", ScreenshotBox(0, 0, 1080, 240, 1080, 2400).css())
        assertEquals("", hiroiMarkers(fields, CardData(term, "", 0, 0)).first["Box"])
        assertEquals("{expression}", filled["Word"])
        // Without a sorting dictionary or a region: empty
        val bare = hiroiMarkers(fields, CardData(term, "", 0, 0)).first
        assertEquals(listOf("", ""), listOf(bare["Rank"], bare["Picture"]))
    }

    @Test
    fun fillsTheConjugationTable() {
        val entry = TermEntry("食べる", "たべる", "", "v1", 0, "[\"to eat\"]", 1, "", "JMdict")
        val term = TermGroup("食べる", "たべる", "食べた", listOf("-た"), listOf(entry), emptyList())
        val table = hiroiMarkers(mapOf("Forms" to "{conjugations}"), CardData(term, "食べた", 0, 3)).first["Forms"]!!
        assertTrue(table, table.startsWith("<table class=\"conjugation-table\" data-kind=\"ichidan verb\" style=\"border-collapse: collapse;\">"))
        // The form looked up in bold, the polite ones fainter
        assertTrue(table, "<div class=\"plain\"><b class=\"looked-up\">食べた</b></div>" in table)
        assertTrue(table, "<div class=\"polite\" style=\"opacity: 0.65;\">食べませんでした</div>" in table)
        // The forms' descriptions as tooltips, without the more forms nor anything to tap
        assertTrue(table, "<th style=\"padding: 1px 12px 1px 0; vertical-align: top; text-align: left; font-weight: normal; opacity: 0.65;\" title=\"&quot;Can&quot;: " in table)
        assertFalse(table, "conjugation-more" in table || "onclick" in table || "form-info" in table)
        // A verb's transitive or intransitive partner
        val aku = TermGroup("開く", "あく", "開いた", listOf("-た"), listOf(entry.copy(expression = "開く", reading = "あく", rules = "v5")), emptyList())
        val pair = hiroiMarkers(mapOf("Forms" to "{conjugations}"), CardData(aku, "開いた", 0, 3)).first["Forms"]!!
        assertTrue(pair, pair.startsWith("<div class=\"verb-pair\" style=\"margin-bottom: 0.3em; opacity: 0.8;\">Intransitive (no object) · transitive: <span lang=\"ja\">開ける</span> <span class=\"guessed\" style=\"opacity: 0.65; font-size: 0.85em;\">(guessed)</span></div><table"))
        // A word that doesn't conjugate: empty
        val noun = TermGroup("猫", "ねこ", "猫", emptyList(), listOf(entry.copy(expression = "猫", reading = "ねこ", rules = "")), emptyList())
        assertEquals("", hiroiMarkers(mapOf("Forms" to "{conjugations}"), CardData(noun, "猫", 0, 1)).first["Forms"])
        // Two tables, each under what it's for, if the rows chosen have both: the な-adjective's have none by default
        val shinpai = TermGroup("心配", "しんぱい", "心配した", listOf("する", "-た"), listOf(entry.copy(expression = "心配", reading = "しんぱい", rules = "", definitionTags = "adj-na n vs")), emptyList())
        val both = hiroiMarkers(mapOf("Forms" to "{conjugations}"), CardData(shinpai, "心配した", 0, 4, conjugationRows = ConjugationTable.CARD_DEFAULT + "adj-na:Before a noun")).first["Forms"]!!
        assertTrue(both, both.startsWith("<div class=\"conjugation-kind\" style=\"margin-top: 0.5em; opacity: 0.65;\">する verb</div><table"))
        assertTrue(both, "<div class=\"conjugation-kind\" style=\"margin-top: 0.5em; opacity: 0.65;\">な-adjective</div><table" in both)
        assertTrue(both, "<b class=\"looked-up\">心配した</b>" in both)
        val one = hiroiMarkers(mapOf("Forms" to "{conjugations}"), CardData(shinpai, "心配した", 0, 4)).first["Forms"]!!
        assertFalse(one, "conjugation-kind" in one || "心配だ" in one)
    }

    @Test
    fun putsOnlyTheChosenConjugationsOnTheCard() {
        val entry = TermEntry("待つ", "まつ", "", "v5", 0, "[\"to wait\"]", 1, "", "JMdict")
        val term = TermGroup("待つ", "まつ", "待った", listOf("-た"), listOf(entry), emptyList())
        fun card(rows: Set<String> = ConjugationTable.CARD_DEFAULT) = hiroiMarkers(mapOf("Forms" to "{conjugations}"), CardData(term, "待った", 0, 3, conjugationRows = rows)).first["Forms"]!!
        // By default the forms where it changes, not those made from them, nor the guessed keigo
        val default = card()
        val rows = Regex("<tr><th[^>]*>([^<]+)").findAll(default).map { it.groupValues[1] }.toList()
        assertEquals(listOf("Present", "Past", "て-form", "Volitional", "Potential"), rows)
        assertFalse(default, "お待ちになる" in default || "待たれる" in default || "待っている" in default)
        // A verb's own keigo words are
        val tabemasu = TermGroup("食べる", "たべる", "食べる", emptyList(), listOf(entry.copy(expression = "食べる", reading = "たべる", rules = "v1")), emptyList())
        assertTrue(hiroiMarkers(mapOf("F" to "{conjugations}"), CardData(tabemasu, "食べる", 0, 3)).first["F"]!!.contains("召し上がる"))
        // Chosen rows, more forms after the others; nothing chosen of it: empty
        val chosen = card(setOf("verb:Past", "verb:Honorific (guessed)", "more:Progressive (ている)"))
        assertEquals(listOf("Past", "Honorific", "Progressive (ている)"), Regex("<tr><th[^>]*>([^<]+)").findAll(chosen).map { it.groupValues[1].trim() }.toList())
        assertTrue(chosen, "お待ちになる" in chosen && "(guessed)" in chosen)
        assertEquals("", card(setOf("adj-i:Present")))
        // Every row there is can be chosen, and the defaults are among them
        val keys = ConjugationTable.CARD_ROWS.map { it.first }
        assertTrue(keys.toString(), keys.containsAll(ConjugationTable.CARD_DEFAULT))
        // The keigo rows where the table has them: own words, then guessed
        assertEquals(listOf("verb:Causative-passive", "verb:Honorific", "verb:Humble", "verb:Honorific (guessed)", "verb:Humble (guessed)", "verb:ます-stem"),
            keys.subList(keys.indexOf("verb:Causative-passive"), keys.indexOf("verb:ます-stem") + 1))
        assertTrue(keys.toString(), listOf("verb:Causative-passive", "verb:Humble (guessed)", "more:Done and so (てある)", "more:Command, written (よ)", "adj-na:Adverb", "more:Become (なる)").all { it in keys })
    }

    @Test
    fun fillsTheTextAroundTheWordAndTheTime() {
        // The word 食べ in a text block of two lines, spaces around it
        val text = "  昨日、ラーメンを\n食べた。今日は{寿司}。  "
        val start = text.indexOf("食べ")
        val data = CardData(
            term("食べる"), text, start, start + 2, playbackTime = "12:34", hiroiVersion = "0.1.0 (7e3b759)", now = { LocalDateTime.of(2026, 11, 26, 9, 5, 30) },
            comment = "<i>ate</i> {it}\ntoday",
        )
        val fields = mapOf(
            "Before" to "{text-block-prefix}", "After" to "{text-block-suffix}", "Added" to "{local-time}", "At" to "{playback-time}", "By" to "{hiroi-version}",
            "Comment" to "{comment}", "Link" to "{word-link}",
        )
        val filled = hiroiMarkers(fields, data).first
        assertEquals("昨日、ラーメンを<br>", filled["Before"])
        assertEquals("た。今日は&#123;寿司}。", filled["After"])
        assertEquals("2026-11-26 09:05", filled["Added"])
        assertEquals("12:34", filled["At"])
        assertEquals("0.1.0 (7e3b759)", filled["By"])
        assertEquals("&lt;i&gt;ate&lt;/i&gt; &#123;it}<br>today", filled["Comment"])
        // A link to the word, as HTML for an href
        assertEquals(wordLink(data.term.expression, data.term.reading).replace("&", "&amp;"), filled["Link"])
        assertEquals("", hiroiMarkers(fields, CardData(term("食べる"), text, start, start + 2)).first["Comment"])
        assertEquals("", hiroiMarkers(fields, CardData(term("食べる"), text, start, start + 2)).first["At"])
    }

    @Test
    fun linksToTheSectionAndToWhereTheLinkTheWordIsInGoes() {
        val text = "江戸時代は江戸幕府の時代。"
        val start = text.indexOf("江戸幕府")
        val data = CardData(
            term("江戸幕府"), text, start, start + 4, url = "https://ja.wikipedia.org/wiki/江戸時代",
            sectionUrl = "https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9", linkUrl = "https://ja.wikipedia.org/wiki/江戸幕府?a=1&b=2",
        )
        val fields = mapOf("Section" to "{section-url}", "SectionPlain" to "{section-url-plain}", "Link" to "{link-url}", "LinkPlain" to "{link-url-plain}")
        val filled = hiroiMarkers(fields, data).first
        assertEquals(
            "<a href=\"https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9\">https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9</a>",
            filled["Section"],
        )
        assertEquals("https://ja.wikipedia.org/wiki/江戸時代#%E6%B2%BF%E9%9D%A9", filled["SectionPlain"])
        assertEquals("<a href=\"https://ja.wikipedia.org/wiki/江戸幕府?a=1&amp;b=2\">https://ja.wikipedia.org/wiki/江戸幕府?a=1&amp;b=2</a>", filled["Link"])
        assertEquals("https://ja.wikipedia.org/wiki/江戸幕府?a=1&amp;b=2", filled["LinkPlain"])
        // Without a heading, the section is the page; outside a link or a page, nothing
        assertEquals("https://ja.wikipedia.org/wiki/江戸時代", hiroiMarkers(fields, CardData(term("江戸幕府"), text, start, start + 4, url = "https://ja.wikipedia.org/wiki/江戸時代")).first["SectionPlain"])
        assertEquals(mapOf("Section" to "", "SectionPlain" to "", "Link" to "", "LinkPlain" to ""), hiroiMarkers(fields, CardData(term("江戸幕府"), text, start, start + 4)).first)
    }

    @Test
    fun theSentencesFuriganaIsThePagesWhereItWroteSome() {
        val text = "吾輩は猫である。名前はまだ無い。名前は"
        val start = text.indexOf("名前")
        // Hiroi's own readings: one word each, read よみ
        val parse = { t: String -> listOf(listOf(Furigana.Segment(t, "よみ"))) }
        val data = CardData(term("名前"), text, start, start + 2, parse = parse, rubies = listOf(Ruby(0, 2, "わがはい"), Ruby(8, 10, "なまえ"), Ruby(16, 18, "なまえ")))
        assertEquals("名前はまだ無い。", data.sentence.text)
        assertEquals(listOf(listOf(Furigana.Segment("名前", "なまえ"), Furigana.Segment("はまだ無い。", null))), data.furigana(data.sentence.text))
        // A text from elsewhere in it: where it's nearest the word
        assertEquals(listOf(listOf(Furigana.Segment("名前", "なまえ"), Furigana.Segment("は", null))), data.furigana("名前は"))
        // One that isn't in it, or a card without the page's furigana: Hiroi's readings
        assertEquals(parse("犬"), data.furigana("犬"))
        assertEquals(parse(data.sentence.text), CardData(term("名前"), text, start, start + 2, parse = parse).furigana(data.sentence.text))
    }

    @Test
    fun fillsTheKanjiGlossaryWithEveryKanjiDictionary() {
        val parts = KanjiParts("働\t⿰亻動\t1\n動\t⿰重力\t1\n")
        val frequency = listOf("Freq" to Yomitan.Frequency(500, "500"))
        val term = TermGroup(
            "働動", "", "働動", emptyList(), emptyList(), emptyList(),
            kanji = listOf(
                KanjiEntry("働", "ドウ", "はたら.く", "", listOf("work"), "KANJIDIC", frequency, """{"strokes": "13", "grade": "4"}"""),
                KanjiEntry("働", "", "", "", listOf("labour", "{x}"), "Other", frequency),
            ),
        )
        val data = CardData(term, "", 0, 2, kanjiParts = parts, aliases = mapOf("Other" to "Mine"))
        val glossary = hiroiMarkers(mapOf("Kanji" to "{kanji-glossary}"), data).first["Kanji"]!!
        // A box for each kanji in the word's order: 動 has no dictionary, only its parts
        val boxes = glossary.split("<div class=\"kanji-card\"").drop(1)
        assertEquals(2, boxes.size)
        assertTrue(boxes[0], ">働</div>" in boxes[0] && ">動</div>" in boxes[1])
        // Every kanji dictionary's meanings, readings and numbers on their own, in their order, by their names
        val first = boxes[0]
        val kanjidic = first.indexOf("<div class=\"kanji-dictionary\" data-dictionary=\"KANJIDIC\"")
        assertTrue(first, kanjidic in 0 until first.indexOf("<div class=\"kanji-dictionary\" data-dictionary=\"Other\""))
        assertTrue(first, ">KANJIDIC</span> <span class=\"kanji-meaning\">work</span></div>" in first)
        assertTrue(first, ">Mine</span> <span class=\"kanji-meaning\">labour</span>, <span class=\"kanji-meaning\">&#123;x}</span></div>" in first)
        // Each item says what it is, a reading also which one it is in any dictionary
        assertTrue(first, "<b>On</b> <span class=\"kanji-reading\" data-kind=\"on\" data-key=\"どう\">ドウ</span> · " +
            "<b>Kun</b> <span class=\"kanji-reading\" data-kind=\"kun\" data-key=\"はたら\">はたら.く</span>" in first)
        assertTrue(first, "<span class=\"kanji-number\" data-stat=\"strokes\">13 strokes</span> · <span class=\"kanji-number\" data-stat=\"grade\">grade 4</span>" in first)
        // The frequency dictionaries' ranks once, not with each kanji dictionary
        assertEquals(first, 1, Regex(">Freq 500</span>").findAll(first).count())
        assertTrue(first, "<div class=\"kanji-frequencies\"" in first)
        assertTrue(first, "Parts</b> 亻(人) + 動</div>" in first)
        assertTrue(boxes[1], "Parts</b> 重 + 力</div>" in boxes[1] && "Used in</b> 働</div>" in boxes[1])
        assertFalse(glossary, "<details" in glossary)
        // Without kanji, empty
        assertEquals("", hiroiMarkers(mapOf("Kanji" to "{kanji-glossary}"), CardData(term("たべる"), "", 0, 3)).first["Kanji"])
    }

    @Test
    fun marksJpdbsReadingsWordsAndPartsInTheKanjiGlossary() {
        // JPDB Kanji: all readings in the kun field with their share of words, words in place of meanings, then its parts
        val jpdb = KanjiEntry("損", "", "そん(68%) そこ(29%) ぞん(1%) ぞこ", "", listOf("損", "損ねる", "", "漢字分解:", "扌 員"), "JPDB Kanji", stats = """{"漢字検定": "6"}""")
        val term = TermGroup("損", "そん", "損", emptyList(), emptyList(), emptyList(), kanji = listOf(jpdb))
        val glossary = hiroiMarkers(mapOf("Kanji" to "{kanji-glossary}"), CardData(term, "", 0, 1)).first["Kanji"]!!
        assertTrue(glossary, "<b>Readings</b> <span class=\"kanji-reading\" data-kind=\"usage\" data-key=\"そん\" data-share=\"68\">そん</span> <span class=\"kanji-share\">68%</span>、" in glossary)
        assertTrue(glossary, "<span class=\"kanji-reading\" data-kind=\"usage\" data-key=\"ぞこ\">ぞこ</span></div>" in glossary)
        assertTrue(glossary, "<b>Words</b> <span class=\"kanji-word\">損</span>、<span class=\"kanji-word\">損ねる</span></div>" in glossary)
        assertTrue(glossary, "<div class=\"kanji-note\" data-label=\"漢字分解\" lang=\"ja\"" in glossary && "<b>漢字分解</b> 扌 員</div>" in glossary)
        assertTrue(glossary, "data-stat=\"漢字検定\">Kanken 6</span>" in glossary)
        assertFalse(glossary, "kanji-meaning\"" in glossary)
        // {kanji-meanings} has no meanings from it, {kanji-readings} its readings in words, there being no on or kun
        val lines = hiroiMarkers(mapOf("Meanings" to "{kanji-meanings}", "Readings" to "{kanji-readings}"), CardData(term, "", 0, 1)).first
        assertEquals("", lines["Meanings"])
        assertEquals("損: Readings そん(68%)、そこ(29%)、ぞん(1%)、ぞこ", lines["Readings"])
    }

    @Test
    fun foldsTheKanjiBuiltWithAKanjiAfterTheFirst() {
        // 木 is part of more kanji than a card shows: the rest are folded
        val users = (1..KanjiCards.USED_IN + 2).joinToString("") { "${'一' + it}\t⿰木口\t1\n" }
        val data = CardData(term("木"), "", 0, 1, kanjiParts = KanjiParts(users))
        val glossary = hiroiMarkers(mapOf("Kanji" to "{kanji-glossary}"), data).first["Kanji"]!!
        assertTrue(glossary, "<summary style=\"display: inline; cursor: pointer; opacity: 0.7;\">+2</summary>" in glossary)
    }

    @Test
    fun fillsTheKanjiParts() {
        val parts = KanjiParts("働\t⿰亻動\t1\n動\t⿰重力\t1\n")
        val data = CardData(term("働動"), "", 0, 2, kanjiParts = parts)
        assertEquals("働: 亻(人) + 動<br>動: 重 + 力", hiroiMarkers(mapOf("Parts" to "{kanji-parts}"), data).first["Parts"])
        // Kanji without parts are left out; without the data, empty
        assertEquals("", hiroiMarkers(mapOf("Parts" to "{kanji-parts}"), CardData(term("木"), "", 0, 1, kanjiParts = parts)).first["Parts"])
        assertEquals("", hiroiMarkers(mapOf("Parts" to "{kanji-parts}"), CardData(term("働"), "", 0, 1)).first["Parts"])
    }

    @Test
    fun drawsTheKanjisStrokesAndTrees() {
        val strokes = KanjiStrokes("働\t働:1-3(亻=人:1-2,力:3)\tM1,1|M2,2|M3,3\t\n人\t人:1-2\tM1,1|M2,2\t\n".toByteArray())
        val data = CardData(term("働人く"), "", 0, 3, kanjiStrokes = strokes)
        val fields = hiroiMarkers(mapOf("Strokes" to "{kanji-strokes}", "Tree" to "{kanji-tree}"), data).first
        // Each kanji's strokes, side by side, still and in the text's colour
        val drawn = fields["Strokes"]!!
        assertEquals(drawn, 2, Regex("<svg class=\"stroke-order\"").findAll(drawn).count())
        assertTrue(drawn, "aria-label=\"働, 3 strokes\"" in drawn && "aria-label=\"人, 2 strokes\"" in drawn)
        assertTrue(drawn, "</svg> <svg" in drawn)
        // Each says which kanji it is, for a note type's script
        assertTrue(drawn, "<svg class=\"stroke-order\" data-character=\"人\"" in drawn)
        assertFalse(drawn, "animation" in drawn)
        // The trees of those that have parts, without buttons
        val tree = fields["Tree"]!!
        assertTrue(tree, tree.startsWith("<svg class=\"kanji-tree\"") && tree.endsWith("</svg>"))
        assertTrue(tree, "data-kanji=\"人\"" in tree)
        assertEquals(tree, 1, Regex("<svg class=\"kanji-tree\"").findAll(tree).count())
        assertFalse(tree, "role=\"button\"" in tree)
        // Without the data, empty
        assertEquals("", hiroiMarkers(mapOf("Tree" to "{kanji-tree}"), CardData(term("働"), "", 0, 1)).first["Tree"])
    }

    @Test
    fun putsTheDictionaryStylesIntoTheNoteTypeIfOn() {
        val sheet = """[data-dictionary="J"] b { color: red; }"""
        val styled = format.copy(fields = linkedMapOf("Word" to "{expression}", "Meaning" to "<style>$sheet</style>m", "Notes" to ""))
        val styles = NoteTypeStyles(File.createTempFile("styles", ".json").apply { delete() })
        fun creator(update: Boolean) = CardCreator(styled, anki, renderer(styled), styles = styles, updateNoteType = update)

        // Off: the sheet is kept for the note type, which isn't touched
        val kept = creator(false).add(card("届く"), null)
        assertTrue(kept.stylesChanged)
        assertFalse(kept.noteTypeUpdated)
        assertTrue(requests.none { it.getString("action").endsWith("Styling") })

        // On: the note type gets what it lacks, added to its Styling, and only once
        val added = creator(true).add(card("届く"), null)
        assertEquals(42, added.noteId)
        assertTrue(added.noteTypeUpdated)
        assertEquals(StyleDedup.withSheets(".card { }", mapOf("J" to sheet)), styling)
        assertEquals("Vocab", requests.last().getJSONObject("params").getJSONObject("model").getString("name"))
        requests.clear()
        assertFalse(creator(true).add(card("届く"), null).noteTypeUpdated)
        assertTrue(requests.none { it.getString("action").endsWith("Styling") })

        // Where Anki can't change it, the card is added all the same, with why
        stylingError = "unsupported action"
        val failed = CardCreator(styled, anki, renderer(styled), styles = NoteTypeStyles(File.createTempFile("styles", ".json").apply { delete() }), updateNoteType = true)
            .add(card("届く"), null)
        assertEquals(42, failed.noteId)
        assertEquals("unsupported action", failed.noteTypeError)
    }

    @Test
    fun putsHiroisOwnStylesIntoTheNoteTypeWithTheDictionaries() {
        val entry = TermEntry("書く", "かく", "", "v5", 0, "[\"to write\"]", 1, "", "JMdict")
        val kanji = KanjiEntry("書", "ショ", "か.く", "", listOf("write"), "KANJIDIC", listOf("Freq" to Yomitan.Frequency(200, "200")))
        val term = TermGroup("書く", "かく", "書いた", listOf("-た"), listOf(entry), emptyList(), kanji = listOf(kanji))
        val users = (1..KanjiCards.USED_IN + 1).joinToString("") { "${'一' + it}\t⿰書口\t1\n" }
        fun data() = CardData(term, "書いた", 0, 3, kanjiParts = KanjiParts("書\t⿱聿曰\t1\n$users"))
        val styled = format.copy(fields = linkedMapOf("Word" to "{expression}", "Kanji" to "{kanji-glossary}", "Forms" to "{conjugations}"))
        // Stands in for Yomitan's templates with Hiroi's markers filled, as YomitanRenderer fills them
        val renderer = NoteRenderer { data, _, _ ->
            RenderedNote(hiroiMarkers(styled.fields, data).first.mapValues { (_, value) -> value.replace("{expression}", data.term.expression) }, emptyList(), JSONArray())
        }
        fun fields() = requests.last { it.getString("action") == "addNote" }.getJSONObject("params").getJSONObject("note").getJSONObject("fields")

        // Off: styled inline, as the previews are
        CardCreator(styled, anki, renderer).add(data(), null)
        val inline = fields()
        assertTrue(inline.getString("Kanji"), HiroiStyles.KANJI_SOURCE.attribute(true) in inline.getString("Kanji"))
        assertTrue(inline.getString("Forms"), HiroiStyles.CONJUGATION_TABLE.attribute(true) in inline.getString("Forms"))

        // On: only classes in the card, the same styles in the note type's sheets under Hiroi's key
        val styles = NoteTypeStyles(File.createTempFile("styles", ".json").apply { delete() })
        val result = CardCreator(styled, anki, renderer, styles = styles).add(data(), null)
        val classed = fields()
        for (field in listOf("Kanji", "Forms")) {
            assertFalse(classed.getString(field), "style=" in classed.getString(field))
            assertEquals(inline.getString(field).replace(Regex(" style=\"[^\"]*\""), ""), classed.getString(field))
        }
        assertTrue(classed.getString("Kanji"), "<details><summary>+1</summary>" in classed.getString("Kanji"))
        assertTrue(result.stylesChanged)
        assertEquals(HiroiStyles.SHEET, styles.sheets[HiroiStyles.KEY])
        assertTrue(HiroiStyles.SHEET, ".kanji-card .kanji-source { padding: 0 6px;" in HiroiStyles.SHEET)
        // Once there, the next card changes nothing
        assertFalse(CardCreator(styled, anki, renderer, styles = styles).add(data(), null).stylesChanged)

        // A format without those markers doesn't bring them
        val plain = NoteTypeStyles(File.createTempFile("styles", ".json").apply { delete() })
        CardCreator(format, anki, renderer(format), styles = plain).add(card("届く"), null)
        assertNull(plain.sheets[HiroiStyles.KEY])
    }
}
