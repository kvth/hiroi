package io.github.kvth.hiroi

import io.github.kvth.hiroi.japanese.Japanese
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ScreenTextReaderTest {
    private val screen = Box(0, 0, 1080, 2400)

    private fun app(vararg views: RawNode, title: String? = null, active: Boolean = true) =
        RawWindow(RawWindow.TYPE_APPLICATION, active, title, "com.example", screen, RawNode("android.widget.FrameLayout", box = screen, children = views.toList()))

    private fun text(text: String, box: Box, characters: List<BoxF?>? = null, clickable: Boolean = false) =
        RawNode("android.widget.TextView", text = text, box = box, characters = characters, clickable = clickable)

    /** A vertical column of [text] from [top] down, a character [size] square each */
    private fun column(text: String, left: Int, top: Int, size: Int = 40): RawNode {
        val characters = text.indices.map { i -> BoxF(left.toFloat(), (top + i * size).toFloat(), (left + size).toFloat(), (top + (i + 1) * size).toFloat()) }
        return RawNode("android.view.View", text = text, box = Box(left, top, left + size, top + text.length * size), characters = characters)
    }

    private fun page(vararg views: RawNode) = RawNode(ScreenSourceCollector.WEB_VIEW, box = screen, children = views.toList())

    private fun read(vararg windows: RawWindow, label: String? = null) = ScreenTextReader.read(RawScreen(windows.toList(), label))

    @Test
    fun joinsTheLinesOfASpeechBubbleThatReadOn() {
        // mokuro's bubble: a text-less element with a column per line, the next one to its left
        val bubble = RawNode("android.view.View", box = Box(150, 100, 240, 260), children = listOf(column("無防備に", 200, 100), column("近づいて", 150, 100)))
        val blocks = read(app(page(bubble))).blocks
        assertEquals(listOf("無防備に近づいて"), blocks.map { it.text })
        assertEquals(Box(150, 100, 240, 260), blocks.single().bounds)
        assertEquals(8, blocks.single().characters!!.size)
        assertEquals(BoxF(150f, 100f, 190f, 140f), blocks.single().characters!![4])
    }

    @Test
    fun joinsTheLinesOfABubbleThatMokurosReaderPlacedWhereTheyWere() {
        // reader.mokuro.app puts each line (an inline-block) where mokuro found it in the picture,
        // and the picture's columns can be further apart: お and 来てるな, as Chrome had them
        fun line(text: String, box: Box, characters: List<BoxF>) = RawNode(
            "android.widget.TextView", text = text, box = box, characters = characters, extras = mapOf(RawNode.CHROME_DISPLAY to "inline-block"),
        )
        val lines = listOf(
            line("お", Box(897, 1368, 926, 1396), listOf(BoxF(897f, 1368f, 926f, 1396f))),
            line("来てるな", Box(842, 1354, 874, 1462), listOf(BoxF(837f, 1354f, 879f, 1383f), BoxF(837f, 1378f, 879f, 1410f), BoxF(837f, 1407f, 879f, 1436f), BoxF(837f, 1433f, 879f, 1462f))),
            line("ノラボス", Box(816, 1354, 845, 1465), listOf(BoxF(808f, 1354f, 850f, 1386f), BoxF(808f, 1381f, 850f, 1412f), BoxF(808f, 1410f, 850f, 1438f), BoxF(808f, 1436f, 850f, 1465f))),
        )
        fun bubble(lines: List<RawNode>) = RawNode("android.view.View", box = Box(834, 1354, 929, 1462), extras = mapOf(RawNode.CHROME_ROLE to "paragraph"), children = lines)
        assertEquals(listOf("お来てるなノラボス"), read(app(page(bubble(lines)))).blocks.map { it.text })
        // Lines of an element the page lays out itself as far apart stay apart
        val flowing = lines.map { it.copy(extras = emptyMap()) }
        assertEquals(listOf("お", "来てるな", "ノラボス"), read(app(page(bubble(flowing)))).blocks.map { it.text })
    }

    /** A horizontal row of [text] from [left] on, a character [size] square each */
    private fun row(text: String, left: Int, top: Int, size: Int = 70, className: String = "android.widget.TextView"): RawNode {
        val characters = text.indices.map { i -> BoxF((left + i * size).toFloat(), top.toFloat(), (left + (i + 1) * size).toFloat(), (top + size).toFloat()) }
        return RawNode(className, text = text, box = Box(left, top, left + text.length * size, top + size), characters = characters)
    }

    /** A <ruby>'s base text, as Chrome reports it: its box reaches up over the reading, which isn't in its text */
    private fun ruby(text: String, left: Int, top: Int) = row(text, left, top, className = "android.view.View").let { it.copy(box = it.box.copy(top = top - 30)) }

    private fun link(vararg pieces: RawNode) =
        RawNode("android.view.View", description = pieces.joinToString("") { it.text!! }, box = pieces.map { it.box }.reduce(Box::union), clickable = true, children = pieces.toList())

    @Test
    fun joinsAParagraphCutIntoPiecesAroundItsRubyAndLinks() {
        // <p>今日は<ruby>漢字<rt>かんじ</rt></ruby>を<ruby>読<rt>よ</rt></ruby>みます。</p>
        val plain = RawNode("android.view.View", children = listOf(row("今日は", 0, 100), ruby("漢字", 210, 100), row("を", 350, 100), ruby("読", 420, 100), row("みます。", 490, 100)))
        assertEquals(listOf("今日は漢字を読みます。"), read(app(page(plain))).blocks.map { it.text })
        // <p>A:<ruby>漢字</ruby>を<a>読む</a>練習。</p>: the link's description doesn't come twice
        val withLink = RawNode("android.view.View", children = listOf(row("A:", 0, 100), ruby("漢字", 140, 100), row("を", 280, 100), link(row("読む", 350, 100)), row("練習。", 490, 100)))
        val blocks = read(app(page(withLink))).blocks
        assertEquals(listOf("A:漢字を読む練習。"), blocks.map { it.text })
        assertEquals(BoxF(350f, 100f, 420f, 170f), blocks.single().characters!![5])
        // A paragraph that's all one link: <p><a><ruby>東京</ruby>の<ruby>天気</ruby></a></p>
        val allLink = RawNode("android.view.View", children = listOf(link(ruby("東京", 0, 100), row("の", 140, 100), ruby("天気", 210, 100))))
        assertEquals(listOf("東京の天気"), read(app(page(allLink))).blocks.map { it.text })
        // Outside a web page, a link is its own: its description, and its text
        val native = RawNode("android.view.ViewGroup", children = listOf(row("今日は", 0, 100), link(row("読む", 210, 100))))
        assertEquals(listOf("今日は", "読む", "読む"), read(app(native)).blocks.map { it.text })
    }

    @Test
    fun readsWhatShowsOfAnElementOffScreen() {
        // The mobile Wikipedia: the article in an element a screen high at the top of the page,
        // which Chrome says is off screen once the page is scrolled down
        val wrapper = RawNode("android.view.View", box = Box(0, 0, 1080, 0), visible = false, text = "見えない", children = listOf(row("富士山は", 0, 300)))
        assertEquals(listOf("富士山は"), read(app(page(wrapper))).blocks.map { it.text })
    }

    @Test
    fun joinsAParagraphWithFootnoteMarksInIt() {
        // Wikipedia's 雄猫[28]。本編の: the [28] a link in a <sup>, its [, 28 and ] in a <span>
        fun inline(vararg children: RawNode, clickable: Boolean = false) = RawNode(
            "android.view.View", box = children.map { it.box }.reduce(Box::union), clickable = clickable,
            extras = mapOf(RawNode.CHROME_DISPLAY to "inline"), children = children.toList(),
        )
        val mark = inline(inline(inline(row("[", 420, 100, size = 20), row("28", 440, 100, size = 20), row("]", 480, 100, size = 20)), clickable = true))
        // Running on past the bottom of the screen: a link and a line that Chrome says are off it
        val offScreen = listOf(
            RawNode("android.view.View", box = Box(0, 2425, 200, 2400), visible = false, clickable = true, extras = mapOf(RawNode.CHROME_DISPLAY to "inline")),
            RawNode("android.widget.TextView", text = "を見ながら", box = Box(200, 2425, 500, 2400), visible = false),
        )
        val paragraph = RawNode("android.view.View", children = listOf(row("雄猫", 280, 100), mark, row("。本編の", 500, 100)) + offScreen)
        assertEquals(listOf("雄猫[28]。本編の"), read(app(page(paragraph))).blocks.map { it.text })
    }

    @Test
    fun leavesOutTheNameOfAnImagesFile() {
        // Wikipedia's photo without alt text, which Chrome names after its file, and its caption
        val file = "960px-Fuji_Plain.jpg?utm_source=ja.wikipedia"
        val image = RawNode(
            "android.widget.Image", text = file, box = Box(120, 320, 963, 409),
            extras = mapOf(RawNode.CHROME_ROLE to "image", RawNode.CHROME_URL to "https://thumb.wikimedia.org/wikipedia/commons/thumb/8/8a/Fuji_Plain.jpg/$file.org"),
        )
        val link = RawNode("android.view.View", description = file, box = image.box, clickable = true, children = listOf(image))
        val figure = RawNode("android.view.View", box = Box(120, 320, 963, 474), children = listOf(link, row("5月の富士平野と富士山", 120, 422, size = 40)))
        assertEquals(listOf("5月の富士平野と富士山"), read(app(page(figure))).blocks.map { it.text })
    }

    @Test
    fun joinsAParagraphThatWrapsAfterARuby() {
        // Game Gengo's card, centred: …という<ruby>事</ruby> ends the row, か? is the next one, under its middle
        val centred = RawNode("android.view.View", children = listOf(row("という", 400, 100), ruby("事", 610, 100), row("か?", 320, 190)))
        assertEquals(listOf("という事か?"), read(app(page(centred))).blocks.map { it.text })
        // Left-aligned: the next row starts at the left edge
        val left = RawNode("android.view.View", children = listOf(row("貝の", 0, 100), ruby("化", 140, 100), row("石です。", 0, 190)))
        assertEquals(listOf("貝の化石です。"), read(app(page(left))).blocks.map { it.text })
        // A paragraph a line apart, under its middle, stays apart
        val apart = RawNode("android.view.View", children = listOf(row("という", 400, 100), ruby("事", 610, 100), row("か?", 320, 260)))
        assertEquals(listOf("という", "事", "か?"), read(app(page(apart))).blocks.map { it.text })
    }

    /** Chrome's <br>: no wider than the cursor, so it says it's off screen */
    private fun lineBreak(left: Int, top: Int) = RawNode(
        "android.view.View", text = "\n", box = Box(left, top, left, top + 70), visible = false, extras = mapOf(RawNode.CHROME_ROLE to "lineBreak"),
    )

    private fun role(node: RawNode, role: String) = node.copy(extras = node.extras + (RawNode.CHROME_ROLE to role))

    private fun block(vararg children: RawNode) =
        RawNode("android.view.View", box = children.map { it.box }.reduce(Box::union), extras = mapOf(RawNode.CHROME_DISPLAY to "block"), children = children.toList())

    @Test
    fun joinsAParagraphWithLineBreaksInIt() {
        // Game Gengo's sentence: …<ruby>出現</ruby>し、<br><ruby>暴</ruby>れ…, the <br> in a corner of the element
        val sentence = RawNode(
            "android.view.View",
            children = listOf(role(ruby("出現", 0, 100), "ruby"), row("し、", 140, 100), lineBreak(800, 400), role(ruby("暴", 0, 190), "ruby"), row("れた。", 70, 190)),
        )
        val block = read(app(page(sentence))).blocks.single()
        assertEquals("出現し、\n暴れた。", block.text)
        assertEquals(Box(0, 70, 280, 260), block.bounds)
        assertNull(block.characters!![4])
        assertEquals(BoxF(0f, 190f, 70f, 260f), block.characters!![5])
        // Alone, it's nothing
        assertEquals(listOf("見出し"), read(app(page(RawNode("android.view.View", children = listOf(row("見出し", 0, 100), lineBreak(210, 100)))))).blocks.map { it.text })
    }

    @Test
    fun joinsTheTextBetweenTheBlocksOfAnElement() {
        // Kaishi's Anki card: <div><ruby>聞</ruby>こえる<br><div>キコエル</div><div>can hear</div><div>…</div></div>
        val card = block(
            role(ruby("聞", 300, 100), "ruby"), role(row("こえる", 370, 100), "staticText"), lineBreak(580, 100),
            block(row("キコエル", 300, 200)), RawNode("android.view.View", text = "can hear", box = Box(0, 300, 1080, 370), extras = mapOf(RawNode.CHROME_DISPLAY to "block")),
            block(role(ruby("隣", 0, 450), "ruby"), row("の", 70, 450)),
        )
        assertEquals(listOf("聞こえる", "キコエル", "隣の"), ScreenTextReader.boxes(read(app(page(card))).blocks).map { it.text })
        // A table's row with an empty cell: its cells stay apart, as Chrome gives them no display either
        val cells = listOf(role(row("強い雨", 0, 100), "cell"), role(row("どしゃ降り", 210, 100), "cell"), RawNode("android.view.View", text = "", box = Box(560, 100, 700, 170)))
        assertEquals(listOf("強い雨", "どしゃ降り"), read(app(page(RawNode("android.view.View", children = cells)))).blocks.map { it.text })
    }

    @Test
    fun keepsWhatsSelectedInTheApp() {
        val selected = text("吾輩は猫である", Box(0, 100, 700, 170)).copy(selection = 3..3)
        val blocks = read(app(selected, text("名前はまだ無い", Box(0, 200, 700, 270)))).blocks
        assertEquals(listOf(3..3, null), blocks.map { it.selection })
        // Not past its text, nor in a description
        assertNull(read(app(text("猫", Box(0, 100, 70, 170)).copy(selection = 0..4))).blocks.single().selection)
        assertNull(read(app(RawNode("android.widget.Button", description = "検索", box = Box(0, 0, 100, 50), selection = 0..1))).blocks.single().selection)
        // In a line of a speech bubble, where it is in the bubble's text
        val bubble = RawNode("android.view.View", box = Box(150, 100, 240, 260), children = listOf(column("無防備に", 200, 100), column("近づいて", 150, 100).copy(selection = 0..1)))
        assertEquals(4..5, read(app(page(bubble))).blocks.single().selection)
        // Trimmed, a box's text starts later in its source text; the selection stays where it was in that
        val box = ScreenTextReader.boxes(listOf(ScreenBlock("  猫が  ", Box(0, 0, 100, 50), selection = 2..2))).single()
        assertEquals(2..2, box.selection)
    }

    @Test
    fun keepsWhereTheCursorIsInTheFieldTypedIn() {
        val field = RawNode("android.widget.EditText", text = "寿司を食べたい", box = Box(0, 2000, 1080, 2100), editable = true, cursor = 7)
        val blocks = read(app(field, text("名前はまだ無い", Box(0, 200, 700, 270)))).blocks
        assertEquals(listOf(7, null), blocks.map { it.cursor })
        // Not past its text
        assertNull(read(app(field.copy(cursor = 9))).blocks.single().cursor)
        // Trimmed, it stays where it was in the source text, as the selection
        assertEquals(3, ScreenTextReader.boxes(listOf(ScreenBlock(" 猫が", Box(0, 0, 100, 50), cursor = 3))).single().cursor)
        // A link's description and the text in it: the one with the characters, and the selection either had
        val characters = listOf(BoxF(0f, 200f, 10f, 210f), BoxF(10f, 200f, 20f, 210f), BoxF(20f, 200f, 30f, 210f))
        val links = ScreenTextReader.boxes(
            listOf(ScreenBlock("リンク", Box(0, 200, 100, 250), selection = 1..2), ScreenBlock("リンク", Box(0, 200, 100, 250), characters)),
        )
        assertEquals(listOf(1..2), links.map { it.selection })
        assertEquals(characters, links.single().characters)
    }

    @Test
    fun keepsTheFuriganaAWebPageWroteOverItsText() {
        // Chrome's <p>: the <ruby>'s base text, its reading as its hint
        fun ruby(text: String, reading: String, top: Int) = column(text, 200, top).copy(
            extras = mapOf(RawNode.CHROME_ROLE to "ruby", RawNode.CHROME_HINT to reading),
        )
        val paragraph = RawNode(
            "android.view.View", box = Box(200, 100, 240, 300),
            children = listOf(ruby("縦書", "たてが", 100), column("きの", 200, 180), ruby("文", "ぶん", 260)),
        )
        val block = read(app(page(paragraph))).blocks.single()
        assertEquals("縦書きの文", block.text)
        assertEquals(listOf(Ruby(0, 2, "たてが"), Ruby(4, 5, "ぶん")), block.rubies)
        // Not a ruby's: a field's hint
        val field = text("入力", Box(0, 0, 100, 50)).copy(extras = mapOf(RawNode.CHROME_ROLE to "textField", RawNode.CHROME_HINT to "名前"))
        assertEquals(emptyList<Ruby>(), read(app(page(field))).blocks.single().rubies)
    }

    @Test
    fun joinsPiecesWhoseCharactersChromeHadntLoaded() {
        // A Jitendex example: もっと<ruby>果</ruby><ruby>物</ruby>を食べるべきです。, Chrome too slow with two pieces' positions
        fun unknown(text: String, left: Int, top: Int) = row(text, left, top).copy(characters = null)
        val sentence = RawNode("android.view.View", children = listOf(unknown("もっと", 0, 100), ruby("果", 210, 100), ruby("物", 280, 100), row("を", 350, 100), unknown("食べるべきです。", 420, 100)))
        val block = read(app(page(sentence))).blocks.single()
        assertEquals("もっと果物を食べるべきです。", block.text)
        assertEquals(BoxF(70f, 100f, 140f, 170f), block.characters!![1])
        assertEquals(BoxF(280f, 100f, 350f, 170f), block.characters!![4])
        assertEquals(BoxF(490f, 100f, 560f, 170f), block.characters!![7])
        // One that wraps onto the next line: where it breaks is unknown
        val wrapped = RawNode("android.view.View", children = listOf(ruby("決心", 560, 100), unknown("をした。", 0, 100).copy(box = Box(0, 100, 720, 240))))
        val joined = read(app(page(wrapped))).blocks.single()
        assertEquals("決心をした。", joined.text)
        assertEquals(listOf(null, null, null, null), joined.characters!!.drop(2))
    }

    @Test
    fun estimatesWhereALinesCharactersAreFromItsBox() {
        // Half a share for a Latin letter, a quarter for a space
        val row = ScreenTextReader.estimated(ScreenBlock("あa b", Box(0, 0, 225, 50)), 50f)
        assertEquals(listOf(BoxF(0f, 0f, 100f, 50f), BoxF(100f, 0f, 150f, 50f), BoxF(150f, 0f, 175f, 50f), BoxF(175f, 0f, 225f, 50f)), row.characters)
        // A column
        assertEquals(BoxF(0f, 50f, 50f, 100f), ScreenTextReader.estimated(ScreenBlock("縦書き", Box(0, 0, 50, 150)), 50f).characters!![1])
    }

    @Test
    fun keepsLinesApartThatDontReadOn() {
        // A paragraph further away than three quarters of a character
        val apart = RawNode("android.view.View", box = Box(0, 100, 240, 260), children = listOf(column("無防備に", 200, 100), column("近づいて", 0, 100)))
        assertEquals(listOf("無防備に", "近づいて"), read(app(page(apart))).blocks.map { it.text })
        // Japanese lines without their characters' positions
        val unknown = RawNode("android.view.View", children = listOf(text("無防備に", Box(200, 100, 240, 260)), text("近づいて", Box(160, 100, 200, 260))))
        assertEquals(listOf("無防備に", "近づいて"), read(app(page(unknown))).blocks.map { it.text })
        // Outside a web page, and with a link among the lines
        val native = RawNode("android.view.ViewGroup", children = listOf(column("無防備に", 200, 100), column("近づいて", 150, 100)))
        assertEquals(2, read(app(native)).blocks.size)
        val link = RawNode("android.view.View", children = listOf(column("無防備に", 200, 100), column("近づいて", 150, 100).copy(clickable = true)))
        assertEquals(2, read(app(page(link))).blocks.size)
    }

    @Test
    fun leavesOutAndroidsAccessibilityButton() {
        val button = RawWindow(
            RawWindow.TYPE_SYSTEM, false, null, "com.android.systemui", Box(980, 1200, 1080, 1300),
            RawNode(box = Box(980, 1200, 1080, 1300), children = listOf(RawNode("android.widget.Button", description = "Hiroi 拾い"), RawNode(description = "拡大"))),
        )
        val statusBar = RawWindow(RawWindow.TYPE_SYSTEM, false, null, "com.android.systemui", Box(0, 0, 1080, 80), text("通知", Box(0, 0, 100, 80)))
        val text = read(button, statusBar, app(text("日本語", Box(0, 100, 300, 160))), label = "Hiroi 拾い")
        assertEquals(listOf("通知", "日本語"), text.blocks.map { it.text })
        // The status bar is left out of OCR, its text is still read
        assertEquals(listOf(Box(980, 1200, 1080, 1300), Box(0, 0, 1080, 80)), text.ignored)
        // Without Hiroi's label to go by, it's a window of the system's, whose descriptions don't count
        val unlabelled = read(button, statusBar, app(text("日本語", Box(0, 100, 300, 160))))
        assertEquals(listOf("通知", "日本語"), unlabelled.blocks.map { it.text })
        assertEquals(listOf(Box(0, 0, 1080, 80)), unlabelled.ignored)
    }

    @Test
    fun leavesOutTextThatAWindowAboveCovers() {
        val dialog = RawWindow(RawWindow.TYPE_APPLICATION, true, null, "com.example", Box(100, 800, 980, 1400), text("保存しますか", Box(150, 850, 900, 950)))
        val statusBar = RawWindow(RawWindow.TYPE_SYSTEM, false, null, "com.android.systemui", Box(0, 0, 1080, 80), text("通知", Box(0, 0, 100, 80)))
        val magnifier = RawWindow(RawWindow.TYPE_MAGNIFICATION_OVERLAY, false, null, "com.android.systemui", screen, RawNode(box = screen))
        val behind = app(
            text("下の本文", Box(150, 900, 900, 1000)),
            // Scrolled under the status bar: only its lower part shows
            text("見出し", Box(0, 40, 600, 140)),
            // Its lower half under the dialog: its characters there can't be tapped
            text("横の本文", Box(100, 700, 260, 860), listOf(BoxF(100f, 700f, 180f, 780f), BoxF(180f, 700f, 260f, 780f), BoxF(100f, 780f, 180f, 860f), BoxF(180f, 780f, 260f, 860f))),
            text("外の本文", Box(0, 1500, 600, 1600)),
            active = false,
        )
        val blocks = read(magnifier, statusBar, dialog, behind).blocks
        assertEquals(listOf("通知", "保存しますか", "見出し", "横の本文", "外の本文"), blocks.map { it.text })
        assertEquals(Box(0, 80, 600, 140), blocks[2].bounds)
        assertEquals(listOf(true, true, false, false), blocks[3].characters!!.map { it != null })
        // A window below covers nothing
        assertEquals(Box(0, 40, 600, 140), read(behind, statusBar).blocks.first { it.text == "見出し" }.bounds)
    }

    @Test
    fun aBoxIsCutDownWhereItsCoveredFromSideToSide() {
        val box = Box(100, 100, 300, 300)
        assertNull(ScreenTextReader.uncovered(box, listOf(Box(0, 0, 400, 400))))
        assertEquals(Box(100, 150, 300, 300), ScreenTextReader.uncovered(box, listOf(Box(0, 0, 400, 150))))
        assertEquals(Box(100, 100, 300, 250), ScreenTextReader.uncovered(box, listOf(Box(0, 250, 400, 400))))
        assertEquals(Box(150, 100, 300, 300), ScreenTextReader.uncovered(box, listOf(Box(0, 0, 150, 400))))
        assertEquals(Box(100, 100, 250, 300), ScreenTextReader.uncovered(box, listOf(Box(250, 0, 400, 400))))
        // A corner, or a band over the middle: what's left isn't a box
        assertEquals(box, ScreenTextReader.uncovered(box, listOf(Box(250, 250, 400, 400))))
        assertEquals(box, ScreenTextReader.uncovered(box, listOf(Box(0, 180, 400, 220))))
        // Two that cover it between them
        assertNull(ScreenTextReader.uncovered(box, listOf(Box(0, 0, 400, 200), Box(0, 200, 400, 400))))
        assertEquals(box, ScreenTextReader.uncovered(box, listOf(Box(300, 0, 400, 400))))
    }

    @Test
    fun leavesOutWhatInstagramSaysToScreenReaders() {
        // Instagram's reel, as a phone 1080 pixels wide captured it
        val status = RawWindow(
            RawWindow.TYPE_SYSTEM, false, null, "com.android.systemui", Box(0, 0, 1080, 120),
            RawNode(
                "android.widget.FrameLayout", box = Box(0, 0, 1080, 120),
                children = listOf(RawNode("android.widget.FrameLayout", description = "電波状態:レベル3", box = Box(882, 32, 942, 92))),
            ),
        )
        val reel = app(
            RawNode(
                "android.view.ViewGroup", description = "shengongfutiさんのリール動画です。ダブルタップで再生または一時停止します。", box = Box(0, 120, 1080, 2184),
                children = listOf(RawNode("android.widget.FrameLayout", description = "shengongfutiのリール動画です。ダブルタップで再生または一時停止します。", box = Box(0, 639, 1080, 1382))),
            ),
            RawNode("android.view.ViewGroup", description = "いいね！", box = Box(924, 880, 1056, 1012), clickable = true),
            RawNode("android.widget.Button", description = "shengongfutiのプロフィール写真", box = Box(48, 1948, 156, 2056), clickable = true),
            // Drawn without text: 表示を増やす is on screen
            RawNode("android.view.ViewGroup", description = "表示を増やす", box = Box(48, 2071, 924, 2142), clickable = true),
        )
        val text = read(reel, status)
        assertEquals(listOf("表示を増やす"), text.blocks.map { it.text })
        assertEquals(listOf(Box(0, 0, 1080, 120)), text.ignored)
    }

    @Test
    fun largestCharacterFitsTheTextInItsBox() {
        // One line, as high as the box
        assertEquals(71.0, ScreenTextReader.largestCharacter("表示を増やす", Box(48, 2071, 924, 2142)), 0.01)
        // Two lines of two
        assertEquals(66.0, ScreenTextReader.largestCharacter("いいね！", Box(924, 880, 1056, 1012)), 0.01)
        // Latin is half as wide, spaces don't count
        assertEquals(50.0, ScreenTextReader.largestCharacter("ab cd", Box(0, 0, 100, 50)), 0.01)
        assertEquals(0.0, ScreenTextReader.largestCharacter(" ", Box(0, 0, 100, 50)), 0.01)
    }

    @Test
    fun takesTextElseADescriptionButNotAnIconsOrAnInvisibleViews() {
        val blocks = read(
            app(
                RawNode("android.widget.TextView", text = "本文", description = "説明", box = Box(0, 0, 100, 50)),
                RawNode("android.widget.Button", description = "検索", box = Box(0, 50, 100, 100)),
                RawNode("android.widget.ImageView", description = "写真", box = Box(0, 100, 100, 200)),
                RawNode("android.widget.TextView", text = "  ", description = "空白", box = Box(0, 200, 100, 250)),
                RawNode("android.widget.FrameLayout", visible = false, children = listOf(text("隠れた", Box(0, 300, 100, 350)))),
            ),
        ).blocks
        assertEquals(listOf("本文", "検索", "空白"), blocks.map { it.text })
    }

    @Test
    fun takesWhereTheTextIsFromFromTheAppInFrontOnly() {
        val bar = RawNode("android.view.ViewGroup", viewId = "com.example:id/toolbar", children = listOf(text("吾輩は猫である", Box(0, 0, 500, 80))))
        val behind = app(RawNode("android.view.ViewGroup", viewId = "com.other:id/toolbar", children = listOf(text("他の本", Box(0, 0, 500, 80)))), active = false)
        assertEquals("吾輩は猫である", read(behind, app(bar)).source.title)
        assertNull(read(behind).source.title)
        // The window's title when the views have none
        assertEquals("Kindle", read(app(text("本文", Box(0, 100, 300, 160)), title = "Kindle")).source.title)
    }

    @Test
    fun boxesAreTrimmedJapaneseOncePerPlaceAndNotTheirContainers() {
        val characters = listOf(BoxF(0f, 0f, 10f, 10f), BoxF(10f, 0f, 20f, 10f))
        val boxes = ScreenTextReader.boxes(
            listOf(
                ScreenBlock("  猫が  ", Box(0, 0, 100, 50)),
                ScreenBlock("Settings", Box(0, 50, 100, 100)),
                ScreenBlock("空", Box(0, 100, 0, 150)),
                // A link's description, then its text with the characters' positions: that one
                ScreenBlock("リンク", Box(0, 200, 100, 250)),
                ScreenBlock("リンク", Box(0, 200, 100, 250), characters),
                // A toolbar around its title
                ScreenBlock("題名", Box(0, 300, 1080, 400)),
                ScreenBlock("題名", Box(20, 320, 200, 380)),
            ),
        )
        assertEquals(listOf("猫が", "リンク", "題名"), boxes.map { it.text })
        assertEquals(2, boxes[0].textOffset)
        assertEquals(characters, boxes[1].characters)
        assertEquals(Box(20, 320, 200, 380), boxes[2].bounds)
    }

    @Test
    fun boxesLeaveOutCharactersThatShowNothing() {
        // Spotify's: a word joiner between every two characters, a zero-width space between words
        val spotify = "お\u2060気\u2060に\u2060入\u2060り\u2060の\u200B曲\u2060を"
        val characters = spotify.indices.map { i -> if (Japanese.isInvisible(spotify[i])) BoxF(i * 10f, 0f, i * 10f, 10f) else BoxF(i * 10f, 0f, i * 10f + 20, 10f) }
        val box = ScreenTextReader.boxes(listOf(ScreenBlock(spotify, Box(0, 0, 300, 10), characters, selection = 2..4, cursor = 3))).single()
        assertEquals("お気に入りの曲を", box.text)
        assertEquals(0, box.textOffset)
        assertEquals(listOf(0, 2, 4, 6, 8, 10, 12, 14).map { characters[it] }, box.characters)
        // From 気 to に, and the cursor before に: where they are in what's left
        assertEquals(1..2, box.selection)
        assertEquals(2, box.cursor)
        // Furigana stays over its characters; a selection of only invisible ones goes, as do trimmed spaces before them
        val ruby = ScreenTextReader.boxes(listOf(ScreenBlock(" \u200B今\u2060日\u2060は", Box(0, 0, 100, 10), rubies = listOf(Ruby(2, 5, "きょう")), selection = 1..1))).single()
        assertEquals("今日は", ruby.text)
        // In its source text, which has the trimmed space
        assertEquals(1, ruby.textOffset)
        assertEquals(listOf(Ruby(1, 3, "きょう")), ruby.rubies)
        assertNull(ruby.selection)
        // Text without any stays as it was
        val plain = ScreenBlock("猫", Box(0, 0, 10, 10), listOf(BoxF(0f, 0f, 10f, 10f)), selection = 0..0)
        assertEquals(plain, ScreenTextReader.boxes(listOf(plain)).single())
    }

    /** A web page's link to [url] with [pieces] of text in it, as Chrome reports one */
    private fun link(url: String, vararg pieces: RawNode) = link(*pieces).copy(extras = mapOf(RawNode.CHROME_ROLE to "link", RawNode.CHROME_URL to url))

    @Test
    fun keepsWhereAWebPagesLinksGo() {
        // <p>江戸時代は<a href="…/江戸幕府">江戸幕府</a>の時代。</p>
        val paragraph = RawNode(
            "android.view.View", children = listOf(row("江戸時代は", 0, 100), link("https://ja.wikipedia.org/wiki/江戸幕府", row("江戸幕府", 350, 100)), row("の時代。", 630, 100)),
        )
        val block = read(app(page(paragraph))).blocks.single()
        assertEquals("江戸時代は江戸幕府の時代。", block.text)
        assertEquals(listOf(PageLink(5, 9, "https://ja.wikipedia.org/wiki/江戸幕府")), block.links)
        // A link of its own: all of it, once
        val alone = ScreenTextReader.boxes(read(app(page(link("https://example.com/next", row("次へ", 0, 300))))).blocks)
        assertEquals(listOf(listOf(PageLink(0, 2, "https://example.com/next"))), alone.map { it.links })
        // Where it was in the source text, without what shows nothing
        val trimmed = ScreenTextReader.boxes(listOf(ScreenBlock(" \u200B次へ", Box(0, 0, 100, 10), links = listOf(PageLink(0, 4, "u"))))).single()
        assertEquals(listOf(PageLink(0, 3, "u")), trimmed.links)
        // An image's address isn't a link's
        val image = row("写真", 0, 500).copy(extras = mapOf(RawNode.CHROME_ROLE to "image", RawNode.CHROME_URL to "https://example.com/photo.png"))
        assertEquals(emptyList<PageLink>(), read(app(page(image))).blocks.single().links)
    }

    @Test
    fun knowsTheSectionOfAWebPageTheTextIsIn() {
        fun heading(text: String, top: Int, id: String?) = row(text, 0, top).copy(viewId = id, extras = mapOf(RawNode.CHROME_ROLE to "heading"))
        fun p(text: String, top: Int) = RawNode("android.view.View", box = Box(0, top, 1080, top + 70), children = listOf(row(text, 0, top)))
        // The id of the heading before: none before the first, and none after one without an id
        val blocks = read(
            app(page(p("前書き", 0), heading("沿革", 100, "沿革"), p("江戸幕府が開かれた。", 200), heading("社会", 300, null), p("身分があった。", 400))),
        ).blocks
        assertEquals(listOf("前書き", "沿革", "江戸幕府が開かれた。", "社会", "身分があった。"), blocks.map { it.text })
        assertEquals(listOf(null, "沿革", "沿革", null, null), blocks.map { it.anchor })
        // <h2><span id="沿革">沿革</span></h2>: the id of an element in it
        val inside = RawNode(
            "android.view.View", box = Box(0, 100, 140, 170), extras = mapOf(RawNode.CHROME_ROLE to "heading"),
            children = listOf(row("沿革", 0, 100).copy(viewId = "沿革")),
        )
        assertEquals("沿革", read(app(page(inside, p("江戸幕府が開かれた。", 300)))).blocks.last().anchor)
        // Scrolled off screen, in an element that doesn't show (as the capture finds it): no box, but its section
        val above = RawNode(
            "android.view.View", box = Box(0, 0, 1080, 1), visible = false,
            children = listOf(heading("沿革", -400, "沿革").copy(visible = false)),
        )
        val scrolled = read(app(page(above, p("続きの文。", 100)))).blocks
        assertEquals(listOf("続きの文。"), scrolled.map { it.text })
        assertEquals("沿革", scrolled.single().anchor)
        // Another page starts over; an app's views have none
        val pages = read(app(page(heading("沿革", 100, "沿革")), page(p("別のページ。", 1000)), text("設定", Box(0, 2000, 100, 2050)).copy(viewId = "com.example:id/title")))
        assertEquals(listOf("沿革", null, null), pages.blocks.map { it.anchor })
    }

    @Test
    fun theAddressBarsHostIsAsThePageSays() {
        val bar = text("aozora.gr.jp/cards/000148/files/789_14547.html", Box(210, 71, 807, 202)).copy(viewId = "com.android.chrome:id/url_bar", editable = true)
        // A gaiji's picture far down the page, off screen
        val gaiji = RawNode(
            "android.widget.Image", text = "※(「火＋（麈－鹿）」、第3水準1-87-40)", box = Box(0, 9000, 40, 9040), visible = false,
            extras = mapOf(RawNode.CHROME_ROLE to "image", RawNode.CHROME_URL to "https://www.aozora.gr.jp/gaiji/1-87/1-87-40.png"),
        )
        val content = RawNode("android.view.View", box = screen, children = listOf(row("吾輩は猫である。", 0, 300), gaiji))
        assertEquals("https://www.aozora.gr.jp/cards/000148/files/789_14547.html", read(app(bar, page(content))).source.url)
        assertEquals("https://aozora.gr.jp/cards/000148/files/789_14547.html", read(app(bar, page(row("吾輩は猫である。", 0, 300)))).source.url)
    }

    @Test
    fun allCharactersInOnePlaceArentPositionsYet() {
        val whole = BoxF(0f, 0f, 100f, 50f)
        assertTrue(ScreenTextReader.placeholder(listOf(whole, whole, whole)))
        assertFalse(ScreenTextReader.placeholder(listOf(whole)))
        assertFalse(ScreenTextReader.placeholder(listOf(whole, BoxF(10f, 0f, 20f, 10f))))
        assertFalse(ScreenTextReader.placeholder(null))
    }

    @Test
    fun boxesWorkAsAndroidsRects() {
        assertTrue(Box(0, 0, 10, 10).contains(Box(0, 0, 10, 10)))
        assertFalse(Box(0, 0, 0, 10).contains(Box(0, 0, 0, 10)))
        assertEquals(Box(0, 0, 20, 30), Box(0, 0, 10, 10).union(Box(10, 20, 20, 30)))
        assertEquals(Box(0, 0, 10, 10), Box(0, 0, 10, 10).union(Box(5, 5, 5, 50)))
        assertFalse(BoxF(0f, 0f, 10f, 10f).intersects(BoxF(10f, 0f, 20f, 10f)))
        assertTrue(BoxF(0f, 0f, 10f, 10f).outset(1f).intersects(BoxF(10f, 0f, 20f, 10f)))
    }
}
