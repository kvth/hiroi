package io.github.kvth.hiroi

import io.github.kvth.hiroi.anki.AnkiConnect
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.anki.CardCreator
import io.github.kvth.hiroi.anki.CardData
import io.github.kvth.hiroi.anki.CardEditing
import io.github.kvth.hiroi.anki.CardEdits
import io.github.kvth.hiroi.anki.CardFormat
import io.github.kvth.hiroi.anki.CardSentence
import io.github.kvth.hiroi.anki.RenderedNote
import io.github.kvth.hiroi.anki.Screenshot
import io.github.kvth.hiroi.anki.ScreenshotBox
import io.github.kvth.hiroi.anki.Screenshots
import io.github.kvth.hiroi.anki.WordNote
import io.github.kvth.hiroi.anki.YomitanNoteData
import io.github.kvth.hiroi.anki.hiroiMarkers
import io.github.kvth.hiroi.audio.AudioSettings
import io.github.kvth.hiroi.audio.AudioSource
import io.github.kvth.hiroi.audio.WordAudio
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.DictionarySettings
import io.github.kvth.hiroi.settings.MemoryStore
import io.github.kvth.hiroi.stats.LookupHistory
import io.github.kvth.hiroi.stats.WordComments
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.concurrent.CompletableFuture
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Semaphore
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class LookupSessionTest {
    @get:Rule
    val temp = TemporaryFolder()

    /** A host whose main thread is whichever thread calls it, which keeps what the session runs on the page */
    private class Host : LookupHost {
        val scripts: MutableList<String> = java.util.Collections.synchronizedList(ArrayList())

        override fun onMain(action: () -> Unit) = action()
        /** Whether the results are closed, for what's done after */
        @Volatile var gone = false
        override fun onMain(action: () -> Unit, gone: () -> Unit) = if (this.gone) gone() else action()
        override fun runScript(script: String) {
            scripts += script
        }
        override fun text(text: LookupText, vararg args: Any) = (listOf(text.name) + args).joinToString(" ")
        override fun toast(text: String) {}
        override fun message(text: String) {}
        val notices: MutableList<String> = java.util.Collections.synchronizedList(ArrayList())
        override fun notice(text: String) {
            notices += text
        }
        override fun log(message: String, error: Throwable?) {}
        override fun documentTitle() = ""
        override fun selection() = ""
        /** The address of the page the text is from */
        var url = ""
        override fun pageUrl() = url
        override fun playbackTime() = ""
        override fun hiroiVersion() = ""
        /** The screenshots a card gets */
        var screenshots = Screenshots()
        override fun screenshots() = screenshots
        /** Translates for the card's dialog */
        var translations: (String) -> String = { throw UnsupportedOperationException() }
        override fun translate(sentence: String) = translations(sentence)
        /** Makes the cards, if the test has Anki */
        var creator: (() -> CardCreator)? = null
        /** The clipboard's text, and what the last card was made with */
        @Volatile var clipboard: String? = null
        @Volatile var cardClipboard: String? = null
        override fun cardCreator(clipboard: String?): CardCreator {
            cardClipboard = clipboard
            return creator?.invoke() ?: throw UnsupportedOperationException()
        }
        override fun clipboardText() = clipboard
        override fun browseInLocalAnki(query: String, note: Long) = false
        /** The words from Anki with a mark rule */
        var wordRules: Map<String, WordRule> = emptyMap()
        override fun wordRule(word: String) = wordRules[word]
        override fun play(audio: ByteArray, volume: Int) {}
        override fun speak(text: String, volume: Int, onFailure: () -> Unit) {}
        override fun playFallback(sound: String, volume: Int) {}
        override fun audioSourceLabel(source: AudioSource) = source.type
        override fun choose(title: String, items: List<String>, onChosen: (Int) -> Unit) {}

        /** What the text editor was opened with, and what it gives back ([edited]: null, nothing, as cancelled) */
        var editing: Pair<String, String>? = null
        var edited: String? = null
        override fun editText(title: String, text: String, hint: String, onDone: (String) -> Unit) {
            editing = title to text
            edited?.let(onDone)
        }

        /** What the card's dialog was opened with, and what it gives back (null: cancelled) */
        var cardEditing: CardEditing? = null
        var cardEdits: CardEdits? = null
        override fun editCard(editing: CardEditing, onDone: (CardEdits) -> Unit) {
            cardEditing = editing
            cardEdits?.let(onDone)
        }

        /** Waits until a script the page got [matches] */
        fun await(matches: (String) -> Boolean) {
            val until = System.nanoTime() + TimeUnit.SECONDS.toNanos(10)
            while (synchronized(scripts) { scripts.none(matches) }) {
                check(System.nanoTime() < until) { "No such script: $scripts" }
                Thread.sleep(10)
            }
        }
    }

    private val host = Host()
    private val settings = DictionarySettings(MemoryStore())
    private val dictionaries by lazy { DictionaryDb(File(temp.root, "dictionaries"), File(temp.root, "dictionaries.json")) { null } }
    private val anki = AnkiSettings(MemoryStore())
    private val history by lazy { LookupHistory(File(temp.root, "lookups.tsv")) }
    private val comments by lazy { WordComments(File(temp.root, "comments.json")) }
    private val session by lazy {
        LookupSession(
            host, dictionaries, settings, anki, AudioSettings(MemoryStore()), WordAudio(WordAudio::httpFetch),
            ResultsHtml.Colors("#000", "#666", "#00f"), history, comments,
        )
    }

    @After
    fun close() = session.close()

    /** The test dictionary, with [more] terms (each a JSON array after a comma) */
    private fun import(more: String = "") {
        val zip = temp.newFile("test.zip")
        ZipOutputStream(zip.outputStream()).use { out ->
            fun put(name: String, text: String) {
                out.putNextEntry(ZipEntry(name))
                out.write(text.toByteArray())
                out.closeEntry()
            }
            put("index.json", """{"title":"Test","revision":"1","format":3}""")
            put("term_bank_1.json", """[["食べる","たべる","","v1",0,["to eat"],0,""],["猫","ねこ","","n",0,["cat"],0,""]$more]""")
        }
        dictionaries.import(zip) {}
    }

    private fun lookUp(text: String, offset: Int = 0, screen: Any? = null, page: PageMarkup = PageMarkup()): Lookup {
        val outcome = CompletableFuture<Lookup>()
        session.lookUp(text, offset, screen, page) { outcome.complete(it) }
        return outcome.get(10, TimeUnit.SECONDS)
    }

    @Test
    fun findsTheWordAndShowsIt() {
        import()
        val found = lookUp("猫が食べた", 2) as Lookup.Found
        assertEquals("食べる", found.result.terms.first().expression)
        session.show(found)
        assertTrue(host.scripts.first().startsWith("showResults("))
        assertTrue(host.scripts.any { it.startsWith("useTab(") })
    }

    @Test
    fun theWordInShortHasItsOwnRuleNotItsPartsOne() {
        import(""",["大麦","おおむぎ","","n",0,["barley"],0,""],["大","だい","","n",0,["large"],0,""]""")
        host.wordRules = mapOf("大" to WordRule("Mature", 0xFF28C85A.toInt(), ""), "食べる" to WordRule("Learning", 0, "", formOf = "喰べる"))
        val barley = lookUp("大麦") as Lookup.Found
        assertEquals("大麦", barley.result.terms.first().expression)
        assertEquals(null, barley.rule)
        assertEquals("Mature", (lookUp("大") as Lookup.Found).rule?.shortName)
        // Conjugated in the text, and another spelling of a note's word
        assertEquals("Learning · 喰べる", (lookUp("食べた") as Lookup.Found).rule?.shortName)
    }

    @Test
    fun tellsTheTabsChosenFromOutsideThePageAndChoosesOne() {
        var told: Pair<List<Pair<String, Int>>, String>? = null
        session.onTabs = { tabs, selected -> told = tabs to selected }
        assertTrue(host.scripts.contains("window.tabPicker = true;"))
        session.handle("""{"type": "tabs", "selected": "EN", "tabs": [["", 3], ["EN", 2], ["漢字", 1]]}""")
        assertEquals(listOf("" to 3, "EN" to 2, "漢字" to 1) to "EN", told)
        session.handle("""{"type": "tabs", "selected": "", "tabs": []}""")
        assertEquals(emptyList<Pair<String, Int>>() to "", told)
        session.selectTab("漢字")
        assertEquals("漢字", settings.lastTab)
        assertTrue(host.scripts.any { it.startsWith("useTab(\"漢字\")") })
    }

    @Test
    fun countsAWordOncePerScreenAndShowsTheCount() {
        import()
        lookUp("食べた")
        assertEquals("not counted without a screen", null, history.stats("食べる"))
        lookUp("食べた", screen = 1)
        lookUp("食べる", screen = 1)
        assertEquals(1, history.stats("食べる")?.lookups)
        val found = lookUp("食べなかった", screen = 2) as Lookup.Found
        assertEquals(2, history.stats("食べる")?.lookups)
        assertTrue(found.script, ">2×<" in found.script)
        // Lookups from a definition don't count
        session.show(found)
        session.handle("""{"type": "lookUpIn", "text": "猫", "offset": 0}""")
        host.await { it.startsWith("backBar(") }
        assertEquals(null, history.stats("猫"))
    }

    @Test
    fun countsTheCardsAdded() {
        import()
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"), checkForDuplicates = false)
        anki.cardFormat = format
        // Anki that adds every note as note 42; the word is the field
        val ankiConnect = AnkiConnect(null) { body ->
            val result: Any = if (JSONObject(body).getString("action") == "addNote") 42 else JSONObject.NULL
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        // Where the box is in the screenshot, as the card is made with it
        var box: ScreenshotBox? = null
        var pictureBox: ScreenshotBox? = null
        host.screenshots = Screenshots(box = ScreenshotBox(10, 20, 110, 70, 1080, 2400))
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ ->
                box = data.screenshotBox
                pictureBox = data.screenshotPictureBox
                RenderedNote(mapOf("Word" to data.term.expression), emptyList(), JSONArray())
            }, wordAudio = false)
        }
        session.show(lookUp("食べた") as Lookup.Found)
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals(ScreenshotBox(10, 20, 110, 70, 1080, 2400), box)
        // Without a picture, {screenshot-picture} is the whole screenshot, and so is where the box is on it
        assertEquals(box, pictureBox)
        assertEquals(1, history.stats("食べる")?.cards)
        assertEquals(0, history.stats("食べる")?.lookups)
        // With one, where the box is on the picture
        host.screenshots = Screenshots(picture = { _, _ -> ByteArray(0) }, box = box, pictureBox = ScreenshotBox(5, 5, 105, 55, 500, 700))
        host.scripts.clear()
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals(ScreenshotBox(5, 5, 105, 55, 500, 700), pictureBox)
    }

    @Test
    fun aCardHasWhatThePageSaidAboutItsText() {
        import()
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"), checkForDuplicates = false)
        anki.cardFormat = format
        val ankiConnect = AnkiConnect(null) { body ->
            val result: Any = if (JSONObject(body).getString("action") == "addNote") 42 else JSONObject.NULL
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        var card: CardData? = null
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ ->
                card = data
                RenderedNote(mapOf("Word" to data.term.expression), emptyList(), JSONArray())
            }, wordAudio = false)
        }
        host.url = "https://ja.wikipedia.org/wiki/猫#歴史"
        // 猫が食べた, 猫 a link, under the heading 生態, with the page's furigana over 猫
        val page = PageMarkup(listOf(Ruby(0, 1, "ねこ")), listOf(PageLink(0, 1, "https://ja.wikipedia.org/wiki/ネコ")), "生態")
        session.show(lookUp("猫が食べた", 0, page = page) as Lookup.Found)
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals("https://ja.wikipedia.org/wiki/猫#%E7%94%9F%E6%85%8B", card!!.sectionUrl)
        assertEquals("https://ja.wikipedia.org/wiki/ネコ", card!!.linkUrl)
        assertEquals(page.rubies, card!!.rubies)
        // 食べた isn't in the link
        host.scripts.clear()
        session.show(lookUp("猫が食べた", 2, page = page) as Lookup.Found)
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals("", card!!.linkUrl)
    }

    @Test
    fun aCardBeingAddedWhenTheResultsCloseIsStillAddedAndToldOf() {
        import()
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}", "Clip" to "{clipboard-text}"), checkForDuplicates = false)
        anki.cardFormat = format
        // Anki that holds the note until it's let go
        val asked = CountDownLatch(1)
        val letGo = CountDownLatch(1)
        val ankiConnect = AnkiConnect(null) { body ->
            val action = JSONObject(body).getString("action")
            if (action == "addNote") {
                asked.countDown()
                letGo.await()
            }
            val result: Any = if (action == "addNote") 42 else JSONObject.NULL
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = { CardCreator(format, ankiConnect, { data, _, _ -> RenderedNote(mapOf("Word" to data.term.expression), emptyList(), JSONArray()) }, wordAudio = false) }
        host.clipboard = "コピーした"
        session.show(lookUp("食べた") as Lookup.Found)
        session.handle("""{"type": "addCard", "index": 0}""")
        assertTrue(asked.await(10, TimeUnit.SECONDS))
        // Closed while Anki has it, and the clipboard is no longer Hiroi's to read
        host.clipboard = null
        host.gone = true
        session.close()
        letGo.countDown()
        val until = System.nanoTime() + TimeUnit.SECONDS.toNanos(10)
        while (host.notices.isEmpty()) {
            check(System.nanoTime() < until) { "Not told" }
            Thread.sleep(10)
        }
        assertEquals(listOf("ANKI_CARD_OF 食べる ANKI_ADDED"), host.notices)
        assertEquals(1, history.stats("食べる")?.cards)
        assertEquals("read as the card was asked for", "コピーした", host.cardClipboard)
        assertTrue(host.scripts.none { it.startsWith("setCard(0, \"ANKI_ADDED\"") })
    }

    /** Anki whose duplicate check (canAddNotes) is [canAdd] for each note, after [answer]; findNotes finds note 7 */
    private fun duplicateChecking(format: CardFormat, answer: () -> Unit = {}, canAdd: () -> Any = { JSONArray().put(false) }) {
        anki.cardFormat = format
        val ankiConnect = AnkiConnect(null) { body ->
            val result: Any = when (JSONObject(body).getString("action")) {
                "canAddNotes" -> {
                    answer()
                    canAdd()
                }
                "findNotes" -> JSONArray().put(7)
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = { CardCreator(format, ankiConnect, { _, _, _ -> error("no cards here") }, wordAudio = false) }
    }

    @Test
    fun cardButtonsWaitHiddenForTheDuplicateCheckAskedWhileThePageIsMade() {
        import()
        val asked = CountDownLatch(1)
        val letGo = CountDownLatch(1)
        duplicateChecking(CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"), duplicateBehavior = "prevent"), answer = {
            asked.countDown()
            letGo.await()
        })
        val told = java.util.Collections.synchronizedList(ArrayList<String>())
        session.onCard = { index, label, enabled, kind, inAnki -> told += "$index $label $enabled $kind $inAnki" }
        val found = lookUp("食べた") as Lookup.Found
        // Anki is asked before the results show, and their button waits for it, hidden and not to be tapped
        assertTrue(asked.await(10, TimeUnit.SECONDS))
        assertTrue(found.script, "class=\\\"card icon checking\\\" disabled id=\\\"card0\\\"" in found.script)
        session.show(found)
        assertTrue(host.scripts.none { it.startsWith("cardsChecked(") })
        // 食べる has a note: its button says so, and can't be tapped (prevent)
        letGo.countDown()
        host.await { it.startsWith("cardsChecked(") }
        assertTrue(host.scripts.toString(), host.scripts.contains("duplicate(0, \"ANKI_DUPLICATE\", false, \"ANKI_OPEN\", 'dup', 1)"))
        assertEquals("cardsChecked({\"0\":[\"ANKI_DUPLICATE\",false,\"ANKI_OPEN\",\"dup\",1]})", host.scripts.last())
        assertEquals(listOf(7L), found.duplicates[0])
        // The word in short is told it's in Anki, the card button not shown: Open in Anki's icon instead
        assertEquals(listOf("0 ANKI_DUPLICATE false dup true"), told.toList())
        told.clear()
        // Without duplicates the button shows as it is
        host.scripts.clear()
        duplicateChecking(CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}")), canAdd = { JSONArray().put(true) })
        session.show(lookUp("食べた") as Lookup.Found)
        host.await { it.startsWith("cardsChecked(") }
        assertEquals("cardsChecked({})", host.scripts.last())
        assertTrue(host.scripts.none { it.startsWith("duplicate(") })
        // ＋ and Anki's card, to add it
        assertEquals(listOf("0 ANKI_ADD true add false"), told.toList())
    }

    @Test
    fun tilesThatSearchTheirWordHaveNoResultInThePageNorAskAnki() {
        import(""",["食べ物","たべもの","","n",0,["food"],0,""]""")
        val asked = java.util.Collections.synchronizedList(ArrayList<Int>())
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"))
        anki.cardFormat = format
        val ankiConnect = AnkiConnect(null) { body ->
            val request = JSONObject(body)
            val result: Any = when (request.getString("action")) {
                "canAddNotes" -> request.getJSONObject("params").getJSONArray("notes").length().let { n ->
                    asked += n
                    JSONArray().apply { repeat(n) { put(true) } }
                }
                "findNotes" -> JSONArray()
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = { CardCreator(format, ankiConnect, { _, _, _ -> error("no cards here") }, wordAudio = false) }
        var searched: Pair<String, String>? = null
        session.onTileSearch = { word, reading -> searched = word to reading }
        val outcome = CompletableFuture<Lookup>()
        session.lookUpCompleting("食べ", 0) { outcome.complete(it) }
        val found = outcome.get(10, TimeUnit.SECONDS) as Lookup.Found
        // 食べる, the result, and 食べ物 as a tile starting with it, which only has its word, reading and gloss
        assertEquals(listOf("食べる", "食べ物"), found.result.terms.map { it.expression })
        assertFalse(found.script, "tile-full" in found.script)
        session.show(found)
        host.await { it.startsWith("cardsChecked(") }
        assertEquals("only 食べる's card is checked", listOf(1), asked)
        session.handle("""{"type": "searchTile", "index": 1}""")
        assertEquals("食べ物" to "たべもの", searched)
    }

    @Test
    fun aDuplicateNotStudiedYetIsReplaced() {
        import()
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}", "Sentence" to "{sentence}"), duplicateBehavior = "prevent")
        anki.cardFormat = format
        // Note 7 is 食べる's, with a card that's new until [studied]
        var studied = false
        val updated = CopyOnWriteArrayList<JSONObject>()
        val ankiConnect = AnkiConnect(null) { body ->
            val request = JSONObject(body)
            val params = request.optJSONObject("params")
            val result: Any = when (request.getString("action")) {
                "canAddNotes" -> JSONArray().put(false)
                "findNotes" -> if (params.getString("query").endsWith("-is:new") && !studied) JSONArray() else JSONArray().put(7)
                "notesInfo" -> JSONArray().put(JSONObject().put("noteId", 7).put("fields", JSONObject()
                    .put("Word", JSONObject().put("value", "食べる").put("order", 0))
                    .put("Sentence", JSONObject().put("value", "古い文").put("order", 1))))
                "updateNoteFields" -> JSONObject.NULL.also { updated += params.getJSONObject("note") }
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ -> RenderedNote(mapOf("Word" to data.term.expression, "Sentence" to "新しい文"), emptyList(), JSONArray()) }, wordAudio = false)
        }
        // Not studied: the button replaces it, though duplicates are prevented
        session.show(lookUp("食べた") as Lookup.Found)
        host.await { it.startsWith("cardsChecked(") }
        assertEquals("cardsChecked({\"0\":[\"ANKI_REPLACE\",true,\"ANKI_OPEN\",\"dup\",1]})", host.scripts.last())
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_REPLACED\"") }
        assertTrue(host.scripts.contains("setCard(0, \"ANKI_REPLACING\", true, 'text')"))
        // Each field the new one
        assertEquals(7L, updated.single().getLong("id"))
        assertEquals("新しい文", updated.single().getJSONObject("fields").getString("Sentence"))
        // Studied, it's in Anki as before
        studied = true
        host.scripts.clear()
        session.show(lookUp("食べた") as Lookup.Found)
        host.await { it.startsWith("cardsChecked(") }
        assertEquals("cardsChecked({\"0\":[\"ANKI_DUPLICATE\",false,\"ANKI_OPEN\",\"dup\",1]})", host.scripts.last())
        // Studied after the button said Replace: it isn't replaced
        studied = false
        val found = lookUp("食べた") as Lookup.Found
        session.show(found)
        host.await { it.startsWith("cardsChecked({\"0\":[\"ANKI_REPLACE\"") }
        studied = true
        host.scripts.clear()
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_REPLACE\", true, 'dup')") }
        assertEquals(1, updated.size)
        // Without the option, a duplicate is a duplicate
        anki.cardFormat = format.copy(replaceNew = false)
        studied = false
        host.scripts.clear()
        session.show(lookUp("食べた") as Lookup.Found)
        host.await { it.startsWith("cardsChecked(") }
        assertEquals("cardsChecked({\"0\":[\"ANKI_DUPLICATE\",false,\"ANKI_OPEN\",\"dup\",1]})", host.scripts.last())
    }

    @Test
    fun aCardWithAContextIsANoteOfItsOwn() {
        import()
        val format = CardFormat(
            deck = "Mining", model = "Vocab", contextField = "Sense",
            fields = linkedMapOf("Word" to "{expression}", "Sentence" to "{sentence}", "Sense" to ""),
        )
        anki.cardFormat = format
        // Note 7 is 食べる's, not studied yet, with [sense] as its context
        var sense = ""
        val added = CopyOnWriteArrayList<JSONObject>()
        val updated = CopyOnWriteArrayList<JSONObject>()
        val ankiConnect = AnkiConnect(null) { body ->
            val request = JSONObject(body)
            val params = request.optJSONObject("params")
            val result: Any = when (request.getString("action")) {
                "canAddNotes" -> JSONArray().put(false)
                "findNotes" -> if (params.getString("query").endsWith("-is:new")) JSONArray() else JSONArray().put(7)
                "notesInfo" -> JSONArray().put(JSONObject().put("noteId", 7).put("fields", JSONObject()
                    .put("Word", JSONObject().put("value", "食べる").put("order", 0))
                    .put("Sentence", JSONObject().put("value", "古い文").put("order", 1))
                    .put("Sense", JSONObject().put("value", sense).put("order", 2))))
                "updateNoteFields" -> JSONObject.NULL.also { updated += params.getJSONObject("note") }
                "addNote" -> 8.also { added += params.getJSONObject("note") }
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ ->
                RenderedNote(mapOf("Word" to data.term.expression, "Sentence" to "新しい文", "Sense" to ""), emptyList(), JSONArray())
            }, wordAudio = false)
        }
        session.show(lookUp("食べた") as Lookup.Found)
        host.await { it.startsWith("cardsChecked(") }
        // Without a context the card would replace 食べる's note, which has none
        assertEquals("cardsChecked({\"0\":[\"ANKI_REPLACE\",true,\"ANKI_OPEN\",\"dup\",1]})", host.scripts.last())
        // With one it's a note of its own, the context in its field
        host.cardEdits = CardEdits(context = "multiply")
        session.handle("""{"type": "editCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertTrue(updated.isEmpty())
        assertEquals("multiply", added.single().getJSONObject("fields").getString("Sense"))
        // The dialog is told the word's notes, with their contexts and whether they're studied
        val notes = CompletableFuture<List<WordNote>>()
        host.cardEditing!!.notes { notes.complete(it.getOrThrow()) }
        assertEquals(listOf(WordNote(7, "", studied = false)), notes.get(10, TimeUnit.SECONDS))
        // The context 食べる's note has: that note is replaced
        sense = "hang"
        host.scripts.clear()
        host.cardEdits = CardEdits(context = "hang")
        session.handle("""{"type": "editCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_REPLACED\"") }
        assertEquals(7L, updated.single().getLong("id"))
        assertEquals("新しい文", updated.single().getJSONObject("fields").getString("Sentence"))
        assertEquals(1, added.size)
    }

    @Test
    fun theDialogChoosesWhatToDoAboutADuplicate() {
        import()
        // Duplicates prevented, 食べる's note 7 studied: the button can't add it
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = linkedMapOf("Word" to "{expression}", "Sentence" to "{sentence}"), duplicateBehavior = "prevent")
        anki.cardFormat = format
        val added = CopyOnWriteArrayList<JSONObject>()
        val updated = CopyOnWriteArrayList<JSONObject>()
        val ankiConnect = AnkiConnect(null) { body ->
            val request = JSONObject(body)
            val params = request.optJSONObject("params")
            val result: Any = when (request.getString("action")) {
                "canAddNotes" -> JSONArray().put(false)
                "findNotes" -> JSONArray().put(7)
                "notesInfo" -> JSONArray().put(JSONObject().put("noteId", 7).put("fields", JSONObject()
                    .put("Word", JSONObject().put("value", "食べる").put("order", 0))
                    .put("Sentence", JSONObject().put("value", "").put("order", 1))))
                "updateNoteFields" -> JSONObject.NULL.also { updated += params.getJSONObject("note") }
                "addNote" -> 8.also { added += params.getJSONObject("note") }
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ ->
                RenderedNote(mapOf("Word" to data.term.expression, "Sentence" to "新しい文"), emptyList(), JSONArray())
            }, wordAudio = false)
        }
        session.show(lookUp("食べた") as Lookup.Found)
        host.await { it.startsWith("cardsChecked(") }
        assertEquals("cardsChecked({\"0\":[\"ANKI_DUPLICATE\",false,\"ANKI_OPEN\",\"dup\",1]})", host.scripts.last())
        // Another note chosen in the dialog: added all the same
        host.cardEdits = CardEdits(duplicate = CardEdits.Duplicate.NEW)
        session.handle("""{"type": "editCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertTrue(added.single().getJSONObject("options").getBoolean("allowDuplicate"))
        assertTrue(updated.isEmpty())
        // Overwrite chosen: note 7 gets the sentence it doesn't have, by the field's overwrite mode
        host.scripts.clear()
        host.cardEdits = CardEdits(duplicate = CardEdits.Duplicate.OVERWRITE)
        session.handle("""{"type": "editCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_OVERWRITTEN\"") }
        assertTrue(host.scripts.contains("setCard(0, \"ANKI_OVERWRITING\", true, 'text')"))
        assertEquals(7L, updated.single().getLong("id"))
        assertEquals("新しい文", updated.single().getJSONObject("fields").getString("Sentence"))
        // Replace chosen, but the note is studied: it isn't replaced
        host.scripts.clear()
        host.cardEdits = CardEdits(duplicate = CardEdits.Duplicate.REPLACE)
        session.handle("""{"type": "editCard", "index": 0}""")
        host.await { it.startsWith("ANKI_ADD_FAILED") || it.startsWith("setCard(0, \"ANKI_DUPLICATE\"") }
        assertEquals(1, updated.size)
        assertEquals(1, added.size)
    }

    @Test
    fun aWordsNotesWithContextsAreAllInAnkiAndCounted() {
        import()
        val format = CardFormat(
            deck = "Mining", model = "Vocab", contextField = "Sense",
            fields = linkedMapOf("Word" to "{expression}", "Sense" to ""),
        )
        anki.cardFormat = format
        // 食べる has notes 7 and 9, both with a context
        val contexts = mapOf(7L to "hang", 9L to "<i>multiply</i>")
        val ankiConnect = AnkiConnect(null) { body ->
            val request = JSONObject(body)
            val params = request.optJSONObject("params")
            val result: Any = when (request.getString("action")) {
                "canAddNotes" -> JSONArray().put(false)
                "findNotes" -> if (params.getString("query").endsWith("-is:new")) JSONArray() else JSONArray().put(7).put(9)
                "notesInfo" -> JSONArray().also { notes ->
                    val ids = params.getJSONArray("notes")
                    for (i in 0 until ids.length()) notes.put(JSONObject().put("noteId", ids.getLong(i)).put("fields", JSONObject()
                        .put("Word", JSONObject().put("value", "食べる").put("order", 0))
                        .put("Sense", JSONObject().put("value", contexts.getValue(ids.getLong(i))).put("order", 1))))
                }
                "addNote" -> 8
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ -> RenderedNote(mapOf("Word" to data.term.expression, "Sense" to ""), emptyList(), JSONArray()) }, wordAudio = false)
        }
        val found = lookUp("食べた") as Lookup.Found
        session.show(found)
        host.await { it.startsWith("cardsChecked(") }
        // Not a duplicate of a card without a context, but in Anki: Open in Anki has both notes, the tag says which contexts
        assertEquals("cardsChecked({})", host.scripts.last())
        assertTrue(host.scripts.toString(), host.scripts.contains("openNotes(0, \"ANKI_OPEN_NOTES 2\", 2)"))
        assertTrue(host.scripts.toString(), host.scripts.contains("contextsTag(0, \"ANKI_CONTEXTS 2\", ${JSONObject.quote("ANKI_CONTEXTS_DETAILS “hang”\n“multiply”")})"))
        assertTrue(host.scripts.any { it.startsWith("inAnki(0, ") })
        assertEquals(listOf(7L, 9L), found.notes[0])
        // Added without a context: one more, listed last
        host.scripts.clear()
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("contextsTag(") }
        assertTrue(host.scripts.toString(), host.scripts.contains("contextsTag(0, \"ANKI_CONTEXTS 3\", ${JSONObject.quote("ANKI_CONTEXTS_DETAILS “hang”\n“multiply”\nANKI_NO_CONTEXT")})"))
        assertTrue(host.scripts.contains("openNotes(0, \"ANKI_OPEN_NOTES 3\", 3)"))
    }

    @Test
    fun aWarningSaysWhenAnotherFormOfTheWordIsInAnki() {
        val zip = temp.newFile("spellings.zip")
        ZipOutputStream(zip.outputStream()).use { out ->
            out.putNextEntry(ZipEntry("index.json"))
            out.write("""{"title":"Spellings","revision":"1","format":3}""".toByteArray())
            out.putNextEntry(ZipEntry("term_bank_1.json"))
            out.write("""[["いつ","いつ","","",0,["when"],100,""],["何時","いつ","","",0,["when"],100,""],["五","いつ","","",0,["five"],101,""]]""".toByteArray())
        }
        dictionaries.import(zip) {}
        // Anki has 何時, not いつ; 五 is another word, with a sequence of its own
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"))
        anki.cardFormat = format
        val ankiConnect = AnkiConnect(null) { body ->
            val request = JSONObject(body)
            val result: Any = when (request.getString("action")) {
                "canAddNotes" -> JSONArray().apply {
                    val notes = request.getJSONObject("params").getJSONArray("notes")
                    for (i in 0 until notes.length()) put(notes.getJSONObject(i).getJSONObject("fields").getString("Word") != "何時")
                }
                "findNotes" -> if ("何時" in request.getJSONObject("params").getString("query")) JSONArray().put(7) else JSONArray()
                "addNote" -> 8
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ -> RenderedNote(mapOf("Word" to data.term.expression), emptyList(), JSONArray()) }, wordAudio = false)
        }
        val found = lookUp("いつ") as Lookup.Found
        assertEquals(listOf("いつ", "何時"), found.result.terms.filter { it.expression != "五" }.map { it.expression })
        assertEquals(1, found.result.terms.indexOfFirst { it.spellingOf != null })
        session.show(found)
        host.await { it.startsWith("cardsChecked(") }
        // いつ's ⚠ shows, before the buttons do; 何時's doesn't: いつ has no note
        assertTrue(host.scripts.toString(), host.scripts.contains("otherForms(0, \"ANKI_OTHER_FORMS 何時\")"))
        assertTrue(host.scripts.none { it.startsWith("otherForms(1, ") || it.startsWith("otherForms(2, ") })
        assertTrue(host.scripts.last().startsWith("cardsChecked("))
        // Once いつ is added, neither shows: each is in Anki itself (inAnki() hides いつ's)
        host.scripts.clear()
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("openNotes(0, ") }
        assertTrue(host.scripts.toString(), host.scripts.none { it.startsWith("otherForms(") })
    }

    @Test
    fun noContextsTagForAWordsOneNoteWithoutAContext() {
        import()
        val format = CardFormat(deck = "Mining", model = "Vocab", contextField = "Sense", fields = linkedMapOf("Word" to "{expression}", "Sense" to ""))
        anki.cardFormat = format
        val ankiConnect = AnkiConnect(null) { body ->
            val request = JSONObject(body)
            val result: Any = when (request.getString("action")) {
                "canAddNotes" -> JSONArray().put(false)
                "findNotes" -> JSONArray().put(7)
                "notesInfo" -> JSONArray().put(JSONObject().put("noteId", 7).put("fields", JSONObject()
                    .put("Word", JSONObject().put("value", "食べる").put("order", 0))
                    .put("Sense", JSONObject().put("value", "").put("order", 1))))
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = { CardCreator(format, ankiConnect, { _, _, _ -> error("no card") }, wordAudio = false) }
        session.show(lookUp("食べた") as Lookup.Found)
        host.await { it.startsWith("cardsChecked(") }
        // Its duplicate, as without a context field
        assertEquals("cardsChecked({\"0\":[\"ANKI_ADD_AGAIN\",true,\"ANKI_OPEN\",\"dup\",1]})", host.scripts.last())
        assertTrue(host.scripts.none { it.startsWith("contextsTag(") })
    }

    @Test
    fun cardButtonsShowWhenTheDuplicateCheckFailsOrIsntDone() {
        import()
        duplicateChecking(CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}")), canAdd = { error("Anki is gone") })
        session.show(lookUp("食べた") as Lookup.Found)
        host.await { it.startsWith("cardsChecked(") }
        assertEquals("cardsChecked({})", host.scripts.last())
        // Not checked, they don't wait
        duplicateChecking(CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"), checkForDuplicates = false))
        val found = lookUp("食べた") as Lookup.Found
        assertTrue(found.script, "class=\\\"card icon\\\" id=\\\"card0\\\"" in found.script)
        assertEquals(null, found.duplicateCheck)
    }

    @Test
    fun anAnkiCheckForResultsAlreadyReplacedIsDropped() {
        import()
        val checks = AtomicInteger()
        val asked = CountDownLatch(1)
        val letGo = CountDownLatch(1)
        duplicateChecking(CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}")), answer = {
            if (checks.incrementAndGet() == 1) {
                asked.countDown()
                letGo.await()
            }
        })
        // The first lookup's check holds Anki while two more come: the second one's is dropped, the third one's done
        lookUp("食べた")
        assertTrue(asked.await(10, TimeUnit.SECONDS))
        val second = lookUp("猫") as Lookup.Found
        val third = lookUp("食べる") as Lookup.Found
        letGo.countDown()
        assertEquals(listOf(listOf(7L)), third.duplicateCheck!!.get(10, TimeUnit.SECONDS)!!.notes)
        assertEquals(null, second.duplicateCheck!!.get(10, TimeUnit.SECONDS))
        assertEquals(2, checks.get())
    }

    @Test
    fun aCardButtonTappedAgainWhileTheCardIsMadeCancelsIt() {
        import()
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"), checkForDuplicates = false)
        anki.cardFormat = format
        val added = AtomicInteger()
        val ankiConnect = AnkiConnect(null) { body ->
            val action = JSONObject(body).getString("action")
            if (action == "addNote") added.incrementAndGet()
            val result: Any = if (action == "addNote") 42 else JSONObject.NULL
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        // A card whose fields take until they're let go
        val rendering = CountDownLatch(1)
        val letGo = CountDownLatch(1)
        val rendered = Semaphore(0)
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ ->
                rendering.countDown()
                letGo.await()
                rendered.release()
                RenderedNote(mapOf("Word" to data.term.expression), emptyList(), JSONArray())
            }, wordAudio = false)
        }
        session.show(lookUp("食べた") as Lookup.Found)
        session.handle("""{"type": "addCard", "index": 0}""")
        assertTrue(host.scripts.contains("setCard(0, \"ANKI_ADDING\", true, 'text')"))
        assertTrue(rendering.await(10, TimeUnit.SECONDS))
        // A long press meanwhile doesn't start another
        session.handle("""{"type": "editCard", "index": 0}""")
        assertEquals(null, host.cardEditing)
        // Tapped again: the button is back at once, and the card never reaches Anki
        session.handle("""{"type": "addCard", "index": 0}""")
        assertEquals("setCard(0, \"ANKI_ADD\", true, 'add')", host.scripts.last())
        letGo.countDown()
        assertTrue(rendered.tryAcquire(10, TimeUnit.SECONDS))
        Thread.sleep(200)
        assertEquals(0, added.get())
        assertTrue(host.scripts.toString(), host.scripts.none { it.startsWith("setCard(0, \"ANKI_ADDED\"") })
        assertEquals(0, history.stats("食べる")?.cards ?: 0)
        // Tapped once more, it's added
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals(1, added.get())
    }

    @Test
    fun aLongPressedCardButtonMakesTheCardWithTheSentenceChosen() {
        import()
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"), checkForDuplicates = false)
        anki.cardFormat = format
        val ankiConnect = AnkiConnect(null) { body ->
            val result: Any = if (JSONObject(body).getString("action") == "addNote") 42 else JSONObject.NULL
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        var context: JSONObject? = null
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ ->
                context = YomitanNoteData.context(data)
                RenderedNote(mapOf("Word" to data.term.expression), emptyList(), JSONArray())
            }, wordAudio = false)
        }
        session.show(lookUp("猫だ。昨日食べたよ", 5) as Lookup.Found)
        // Cancelled: no card
        session.handle("""{"type": "editCard", "index": 0}""")
        val editing = host.cardEditing!!
        assertEquals(Triple("猫だ。昨日食べたよ", 3 to 9, 5 to 8), Triple(editing.text, editing.sentence, editing.word))
        assertEquals("食べた", editing.wordText)
        assertEquals(format, editing.format)
        assertTrue(host.scripts.none { it.startsWith("setCard(") })
        // Chosen: the card has it, the word where it says
        host.cardEdits = CardEdits(CardSentence("食べた", 0))
        session.handle("""{"type": "editCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals("食べた", context!!.getJSONObject("sentence").getString("text"))
        assertEquals(0, context!!.getJSONObject("sentence").getInt("offset"))
        assertEquals("猫だ。昨日食べたよ", context!!.getString("fullQuery"))
        // Without a sentence: an empty one, so the sentence and cloze markers are empty
        host.scripts.clear()
        host.cardEdits = CardEdits(CardSentence("", 0))
        session.handle("""{"type": "editCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals("", context!!.getJSONObject("sentence").getString("text"))
        assertEquals("猫だ。昨日食べたよ", context!!.getString("fullQuery"))
        // A tap still cuts the sentence out around the word
        host.scripts.clear()
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals("昨日食べたよ", context!!.getJSONObject("sentence").getString("text"))
        assertEquals(2, context!!.getJSONObject("sentence").getInt("offset"))
    }

    @Test
    fun aCardsDialogTranslatesAndTheCardGetsWhatMoreChose() {
        import()
        val format = CardFormat(
            deck = "Mining", model = "Vocab", fields = linkedMapOf("Word" to "{expression}", "Hint" to "{hint}", "Picture" to "{screenshot-region}"),
            checkForDuplicates = false,
        )
        anki.cardFormat = format
        val requests = java.util.Collections.synchronizedList(ArrayList<JSONObject>())
        val ankiConnect = AnkiConnect(null) { body ->
            val request = JSONObject(body).also { requests += it }
            val result: Any = when (request.getString("action")) {
                "addNote" -> 42
                "storeMediaFile" -> request.getJSONObject("params").getString("filename")
                else -> JSONObject.NULL
            }
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ -> RenderedNote(hiroiMarkers(format.fields, data).first.mapValues { it.value.replace("{expression}", data.term.expression) }, emptyList(), JSONArray()) }, wordAudio = false)
        }
        val screen = Screenshot { _, _ -> byteArrayOf(1) }
        host.screenshots = Screenshots(screen, screen)
        host.translations = { "I ate it ($it)" }
        session.show(lookUp("猫だ。昨日食べたよ", 5) as Lookup.Found)
        session.handle("""{"type": "editCard", "index": 0}""")
        // The dialog translates away from the main thread
        val translated = CompletableFuture<Result<String>>()
        host.cardEditing!!.translate("昨日食べた") { translated.complete(it) }
        assertEquals("I ate it (昨日食べた)", translated.get(10, TimeUnit.SECONDS).getOrThrow())

        host.cardEdits = CardEdits(hint = "a hint", tags = listOf("blur"), picture = CardEdits.Picture.NONE)
        session.handle("""{"type": "editCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        val note = requests.last { it.getString("action") == "addNote" }.getJSONObject("params").getJSONObject("note")
        assertEquals(mapOf("Word" to "食べる", "Hint" to "a hint", "Picture" to ""), note.getJSONObject("fields").toMap())
        assertEquals(listOf("hiroi", "blur"), note.getJSONArray("tags").toList())
        // No picture: none stored
        assertTrue(requests.none { it.getString("action") == "storeMediaFile" })
    }

    @Test
    fun aCommentWrittenShowsOnTheResultsAndTheNextLookupsAndGoesOnTheCard() {
        import()
        session.show(lookUp("食べた") as Lookup.Found)
        host.edited = "  ate it\nyesterday "
        session.handle("""{"type": "comment", "index": 0}""")
        assertEquals("COMMENT_TITLE 食べる" to "", host.editing)
        assertEquals("ate it\nyesterday", comments.get("食べる", "たべる"))
        assertTrue(host.scripts.toString(), host.scripts.contains("setComment(0, \"ate it\\nyesterday\")"))
        // The next lookup shows it, and the editor starts from it
        val found = lookUp("食べる") as Lookup.Found
        assertTrue(found.script, "ate it\\nyesterday<\\/div>" in found.script)
        session.show(found)
        host.edited = null
        session.handle("""{"type": "comment", "index": 0}""")
        assertEquals("COMMENT_TITLE 食べる" to "ate it\nyesterday", host.editing)
        assertEquals("cancelled, kept", "ate it\nyesterday", comments.get("食べる", "たべる"))
        // The card gets it
        val format = CardFormat(deck = "Mining", model = "Vocab", fields = mapOf("Word" to "{expression}"), checkForDuplicates = false)
        anki.cardFormat = format
        val ankiConnect = AnkiConnect(null) { body ->
            val result: Any = if (JSONObject(body).getString("action") == "addNote") 42 else JSONObject.NULL
            JSONObject().put("result", result).put("error", JSONObject.NULL).toString()
        }
        var comment: String? = null
        host.creator = {
            CardCreator(format, ankiConnect, { data, _, _ ->
                comment = data.comment
                RenderedNote(mapOf("Word" to data.term.expression), emptyList(), JSONArray())
            }, wordAudio = false)
        }
        session.handle("""{"type": "addCard", "index": 0}""")
        host.await { it.startsWith("setCard(0, \"ANKI_ADDED\"") }
        assertEquals("ate it\nyesterday", comment)
    }

    @Test
    fun aCommentChangedInResultsFromADefinitionIsShownOnTheWayBack() {
        import()
        // 猫 looked up from a definition of 猫's results
        session.show(lookUp("猫") as Lookup.Found)
        session.handle("""{"type": "lookUpIn", "text": "猫を見る", "offset": 0}""")
        host.await { it.startsWith("backBar(") }
        host.edited = "cat"
        session.handle("""{"type": "comment", "index": 0}""")
        assertEquals("cat", comments.get("猫", "ねこ"))
        host.scripts.clear()
        assertTrue(session.back())
        assertTrue(host.scripts.toString(), host.scripts.contains("setComment(0, \"cat\")"))
    }

    @Test
    fun saysWhyThereAreNoResults() {
        assertEquals("NO_DICTIONARIES", (lookUp("猫") as Lookup.Message).text)
        import()
        assertEquals("NO_MATCH", (lookUp("犬") as Lookup.Message).text)
    }

    @Test
    fun aWordInADefinitionShowsInPlaceOfTheResultsWithABarBack() {
        import()
        session.show(lookUp("食べた") as Lookup.Found)
        session.handle("""{"type": "lookUpIn", "text": "猫を見る", "offset": 0}""")
        host.await { it.startsWith("backBar(") }
        assertTrue(host.scripts.contains("pushResults()"))
        assertTrue(host.scripts.contains("backBar(\"食べる\")"))
        assertTrue(session.back())
        assertTrue(host.scripts.contains("popResults()"))
        assertFalse(session.back())
    }

    @Test
    fun theChosenTabIsKeptForTheNextResults() {
        session.handle("""{"type": "selectTab", "tab": "EN"}""")
        assertEquals("EN", settings.lastTab)
        // What isn't a message is left alone
        session.handle("selectTab")
        session.handle("""{"type": "nothing"}""")
        assertEquals("EN", settings.lastTab)
    }
}
