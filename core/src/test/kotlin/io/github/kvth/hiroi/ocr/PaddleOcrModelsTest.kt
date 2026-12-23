package io.github.kvth.hiroi.ocr

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtLoggingLevel
import ai.onnxruntime.OrtSession
import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.OcrBlocks
import io.github.kvth.hiroi.ScreenBlock
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.nio.FloatBuffer
import java.text.Normalizer
import kotlin.math.abs
import javax.imageio.ImageIO

/**
 * PaddleOcr with the real models (the build downloads them: the root build.gradle.kts) on the pages
 * in test resources' ocr/ and the saved screens' screenshots in captures/: how many of the
 * Japanese characters ocr/truth.json says each has it reads. The pages are ocr/p1.html to
 * p9.html as Android's WebView shows them: small text and rare kanji, vertical
 * text with furigana, lone kanji, subtitles on busy backgrounds, speech bubbles, vertical text
 * with ー, small kana and ……, a big lone kanji as a reel's title, short words as on signs,
 * vertical text whose glyphs are partly pale.
 */
class PaddleOcrModelsTest {
    private val models = System.getProperty("hiroi.ocrModels")?.let(::File)?.takeIf { File(it, "rec.onnx").isFile }

    @Test
    fun readsThePagesAndSavedScreens() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val ocr = ocr(models!!)
        val truth = JSONObject(javaClass.getResource("/ocr/truth.json")!!.readText())
        var found = 0
        var total = 0
        val report = StringBuilder()
        for (name in truth.keys().asSequence().sorted()) {
            val picture = picture(name) ?: continue
            val started = System.nanoTime()
            val lines = ocr.read(picture)
            val ms = (System.nanoTime() - started) / 1_000_000
            val expected = truth.getJSONArray(name).let { list -> (0 until list.length()).flatMap { japanese(list.getString(it)) } }
            val read = lines.flatMap { japanese(it.text) }.groupingBy { it }.eachCount().toMutableMap()
            val hits = expected.count { c -> (read[c] ?: 0).let { if (it > 0) { read[c] = it - 1; true } else false } }
            found += hits
            total += expected.size
            report.appendLine("$name: $hits/${expected.size} in $ms ms: ${lines.joinToString(" | ") { it.text }}")
            assertTrue("$name: $hits of ${expected.size}\n$report", hits >= expected.size * 0.85)
        }
        println(report)
        println("PaddleOcr read $found of $total")
        assertTrue("$found of $total\n$report", found >= total * 0.96)
    }

    @Test
    fun readsALoneKanji() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val ocr = ocr(models!!)
        // 犇 on its own, big as a reel's title, which ML Kit doesn't find at all; and on cards
        val title = ocr.read(picture("p7")!!)
        assertTrue(title.joinToString { it.text }, title.any { it.text == "犇" && it.bounds.height > 200 })
        val cards = ocr.read(picture("p3")!!).map { it.text }
        for (kanji in listOf("犇", "轟", "猫", "龍", "雪", "薔薇")) assertTrue("$kanji: $cards", kanji in cards)
    }

    @Test
    fun columnsWhoseGlyphsArePartlyPaleAreReadWhole() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        // Without their pale parts 会 or 雨 read as 云 or 币, 34 of 209 characters of such columns
        val lines = ocr(models!!).read(picture("p9")!!)
        val expected = truth("p9")
        val hits = found(expected, lines)
        assertTrue("$hits of ${expected.size}: ${lines.joinToString(" | ") { it.text }}", hits >= expected.size * 0.95)
    }

    @Test
    fun eachCharacterKnowsWhatElseItMayBe() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val ocr = ocr(models!!)
        var found: List<Box>? = null
        val lines = listOf("p1", "p6").flatMap { name -> ocr.read(picture(name)!!) { found = it } }
        // Where the lines are, told before they're read
        assertTrue(found.orEmpty().isNotEmpty())
        val looks = lines.filter { it.look != null }
        assertTrue(looks.isNotEmpty())
        for (line in looks) {
            val alternatives = line.look!!.alternatives
            assertEquals(line.text, line.text.length, alternatives.size)
            line.text.forEachIndexed { i, c -> assertTrue("$c: ${alternatives[i]}", c.toString() !in alternatives[i] && alternatives[i].size <= 3) }
        }
        // Some characters were close calls
        val close = looks.flatMap { line -> line.text.indices.filter { line.look!!.alternatives[it].isNotEmpty() }.map { "${line.text[it]}→${line.look!!.alternatives[it]}" } }
        println("Alternatives: $close")
        assertTrue(close.isNotEmpty())
    }

    @Test
    fun verticalTextKeepsItsSmallKanaAndPunctuation() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        // The page's own lines, not the browser's buttons around it
        val lines = ocr(models!!).read(picture("p6")!!).filter { japanese(it.text).isNotEmpty() }
        val texts = lines.map { it.text }
        assertTrue(texts.toString(), lines.all { it.vertical })
        // The detector may cut a column at a wide gap (after 、), so in pieces
        for (expected in listOf("シャワーを浴びた。", "やっぱり、", "ゆっくりしていってね", "ちょっと待ってよ！")) {
            assertTrue("$expected: $texts", texts.any { expected in it })
        }
        // Each character has its glyph's box, one under the other
        val line = lines.first { "やっぱり" in it.text }
        val boxes = line.characters.filterNotNull()
        assertTrue(boxes.zipWithNext().all { (a, b) -> b.top >= a.top })
    }

    @Test
    fun aLineKnowsItsColoursAndItsCharactersInk() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        // p4's banners: #fbb on #c33, #ddd on #222
        val lines = ocr(models!!).read(picture("p4")!!)
        fun near(expected: Int, actual: Int) = (0..2).all { abs(((expected shr (8 * it)) and 0xff) - ((actual shr (8 * it)) and 0xff)) <= 24 }
        fun hex(c: Int) = "#%06x".format(c and 0xffffff)
        for ((text, ink, background) in listOf(Triple("期間限定", 0xffbbbb, 0xcc3333), Triple("再生回数", 0xdddddd, 0x222222))) {
            val look = lines.first { text in it.text }.look!!
            assertTrue("$text: ink ${hex(look.ink)}", near(ink, look.ink))
            assertTrue("$text: background ${hex(look.background)}", near(background, look.background))
            assertEquals("$text: outline", null, look.outline)
        }
        // Its subtitles: white and yellow, outlined in black, about 6 pixels wide
        for ((text, ink) in listOf("こんな所で" to 0xffffff, "おすすめ" to 0xffff00)) {
            val look = lines.first { text in it.text }.look!!
            assertTrue("$text: ink ${hex(look.ink)}", near(ink, look.ink))
            assertTrue("$text: outline ${look.outline?.let(::hex)}", look.outline != null && near(0x000000, look.outline!!))
            assertTrue("$text: outline ${look.outlineWidth} wide", look.outlineWidth in 3f..9f)
        }
        // Rows and columns: almost every character's ink, inside where the character is, and a row's glyphs as tall as each other
        val columns = ocr(models!!).read(picture("p6")!!).filter { japanese(it.text).isNotEmpty() }
        for (line in lines.filter { japanese(it.text).isNotEmpty() } + columns) {
            val look = line.look!!
            val pairs = line.characters.zip(look.glyphs).filter { (cell, _) -> cell != null }
            assertTrue("${line.text}: ${look.glyphs}", pairs.count { it.second != null } >= pairs.size * 0.9)
            for ((cell, glyph) in pairs) if (glyph != null) {
                assertTrue("${line.text}: $glyph outside $cell", glyph.left >= cell!!.left - 1 && glyph.right <= cell.right + 1 && glyph.top >= cell.top && glyph.bottom <= cell.bottom)
            }
        }
        val row = lines.first { "再生回数" in it.text }
        val heights = row.look!!.glyphs.take(4).map { it!!.height }
        assertTrue("$heights of ${row.bounds.height}", heights.all { it in row.bounds.height * 0.4f..row.bounds.height * 0.95f })
    }

    @Test
    fun aRowAtASlantIsReadTurnedUpright() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        // p1's paragraphs as a photo of them would have them, turned 8° clockwise
        val page = picture("p1")!!
        val turned = turned(page, 8.0)
        val expected = truth("p1")
        val lines = ocr(models!!).read(turned).filter { japanese(it.text).size >= 5 }
        val read = lines.flatMap { japanese(it.text) }.groupingBy { it }.eachCount().toMutableMap()
        val hits = expected.count { c -> (read[c] ?: 0).let { if (it > 0) { read[c] = it - 1; true } else false } }
        assertTrue("$hits of ${expected.size}: ${lines.map { it.text }}", hits >= expected.size * 0.9)
        for (line in lines) assertEquals("${line.text}: turned", 8f, line.look!!.angle, 1.5f)
        // Each glyph where its character is: upright boxes centred inside the turned characters' boxes
        for (line in lines) for ((cell, glyph) in line.characters.zip(line.look!!.glyphs)) {
            if (cell == null || glyph == null) continue
            assertTrue("${line.text}: $glyph outside $cell", glyph.centerX in cell.left..cell.right && glyph.centerY in cell.top..cell.bottom)
        }
        // A long row strays across itself even at 1.5°: read turned upright too
        val slight = ocr(models!!).read(turnedWhole(page, 1.5)).filter { japanese(it.text).size >= 15 }
        assertTrue(slight.map { it.text }.toString(), slight.isNotEmpty())
        for (line in slight) assertEquals("${line.text}: turned", 1.5f, line.look!!.angle, 0.75f)
    }

    @Test
    fun aColumnAtASlantIsReadTurnedUpright() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val ocr = ocr(models!!)
        // p6's columns turned 8° clockwise, p5's speech bubbles 12° the other way: read as
        // columns cut at the gaps between their glyphs, which a slant hides
        for ((name, degrees) in listOf("p6" to 8.0, "p5" to -12.0)) {
            val expected = truth(name)
            val lines = ocr.read(turnedWhole(picture(name)!!, degrees)).filter { japanese(it.text).size >= 3 }
            val hits = found(expected, lines)
            assertTrue("$name: $hits of ${expected.size}: ${lines.map { it.text }}", hits >= expected.size * 0.9)
            for (line in lines) assertTrue("${line.text}: a column", line.vertical)
            // Turned as the page is; a short column whose …… and 、 make its ink look as sharp
            // upright (p6's ……やっぱり、) may be read upright, which it reads as well
            val upright = lines.filter { it.look!!.angle == 0f }
            assertTrue("$name: ${upright.map { it.text }} upright", upright.size <= 1)
            for (line in lines - upright.toSet()) {
                assertEquals("${line.text}: turned", degrees.toFloat(), line.look!!.angle, 1.5f)
                // Each glyph where its character is, its characters one after the other down the column
                for ((cell, glyph) in line.characters.zip(line.look!!.glyphs)) {
                    if (cell == null || glyph == null) continue
                    assertTrue("${line.text}: $glyph outside $cell", glyph.centerX in cell.left..cell.right && glyph.centerY in cell.top..cell.bottom)
                }
                val boxes = line.characters.filterNotNull()
                assertTrue("${line.text}: $boxes", boxes.zipWithNext().all { (a, b) -> b.centerY >= a.centerY })
            }
        }
        // A photo of p6 at 8° opened on a phone's screen (1080 × 2400, black above and below):
        // smaller, so the detector finds each column whole, and what's left of its slant once
        // turned upright mustn't join い to the dot of the う under it (そうり?こと)
        val photo = turnedWhole(picture("p6")!!, 8.0).let { it.scaled(1080, it.height * 1080 / it.width) }
        val top = (2400 - photo.height) / 2
        val screen = Picture(1080, 2400, IntArray(1080 * 2400) { i ->
            val y = i / 1080 - top
            if (y in 0 until photo.height) photo[i % 1080, y] else 0xff000000.toInt()
        })
        val onScreen = ocr.read(screen).map { it.text }
        for (expected in listOf("そういうことだったのか", "シャワーを浴びた", "ちょっと待ってよ")) assertTrue("$expected: $onScreen", onScreen.any { expected in it })
        // Upright, a column whose ……, 、 or narrow kana make its patch lean is read upright
        for (line in ocr.read(picture("p6")!!).filter { japanese(it.text).isNotEmpty() }) assertEquals(line.text, 0f, line.look!!.angle)
    }

    @Test
    fun shortWordsAtASlantAreReadTurnedAsTheLinesNearThem() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val ocr = ocr(models!!)
        // p8's signs and stickers: words of one to five characters, too short for their own
        // patch to say how far they're turned, read turned as the lines near them are
        val words = JSONObject(javaClass.getResource("/ocr/truth.json")!!.readText()).getJSONArray("p8").let { list ->
            (0 until list.length()).map { Normalizer.normalize(list.getString(it), Normalizer.Form.NFKC).filter { c -> japanese(c.toString()).isNotEmpty() } }
        }
        for (degrees in listOf(15.0, -22.0)) {
            val lines = ocr.read(turnedWhole(picture("p8")!!, degrees)).filter { japanese(it.text).isNotEmpty() }
            val texts = lines.map { it.text }
            for (word in words) assertTrue("$degrees°, $word: $texts", texts.any { word in Normalizer.normalize(it, Normalizer.Form.NFKC) })
            // Turned as the page is, so they're drawn so too (入口 and 準備中 as columns)
            val turned = lines.filter { abs(it.look!!.angle - degrees.toFloat()) <= 2f }
            assertTrue("$degrees°: ${lines.map { "${it.text} ${it.look!!.angle}" }}", turned.size >= lines.size - 1)
            for (column in listOf("入口", "準備中")) assertTrue("$degrees°, $column: $texts", lines.single { column in it.text }.vertical)
            // Read past the edges of its sign, white on green: not green ink on white, which would
            // draw over the sign as if it were the text
            fun near(expected: Int, actual: Int) = (0..2).all { abs(((expected shr (8 * it)) and 0xff) - ((actual shr (8 * it)) and 0xff)) <= 40 }
            for ((word, ink, background) in listOf(Triple("出口", 0xffffff, 0x1a7f3c), Triple("営業中", 0xffffff, 0x1e4fa3), Triple("入口", 0xffffff, 0x7b3f00))) {
                val look = lines.first { word in it.text }.look!!
                assertTrue("$degrees°, $word: ink %06x, background %06x".format(look.ink and 0xffffff, look.background and 0xffffff), near(ink, look.ink) && near(background, look.background))
            }
            // 禁煙's glyphs as big as 営業中's (about the same size of text), not taking in its sign's frame
            fun height(word: String) = lines.first { word in it.text }.look!!.glyphs.filterNotNull().maxOf { it.height }
            assertTrue("$degrees°: 禁煙 ${height("禁煙")}, 営業中 ${height("営業中")}", height("禁煙") <= height("営業中") * 1.4f)
        }
        // Upright, none turned: not a lone glyph read surer at a slant (p3's 猫), nor a drawing's window
        for (name in listOf("p8", "p3", MANGA_PAGE)) {
            for (line in ocr.read(picture(name)!!).filter { japanese(it.text).isNotEmpty() }) assertEquals("$name: ${line.text}", 0f, line.look?.angle ?: 0f)
        }
    }

    /**
     * Not a check: how many of each page's characters are read with the page turned by each of
     * [SWEEP_ANGLES], as a photo of it might be: rows (p1, p4: long lines of small text and
     * subtitles), short words (p3's cards, p8's signs and stickers) and columns (p2, p5, p6). Run with HIROI_OCR_SWEEP=1 in the environment.
     */
    @Test
    fun sweepOfAngles() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        assumeTrue("only with HIROI_OCR_SWEEP=1", System.getenv("HIROI_OCR_SWEEP") == "1")
        val ocr = ocr(models!!)
        val report = StringBuilder("page " + SWEEP_ANGLES.joinToString("") { "%7s".format("${it}°") } + "\n")
        var all = IntArray(SWEEP_ANGLES.size)
        var total = 0
        var ms = 0L
        for (name in listOf("p1", "p4", "p3", "p8", "p2", "p5", "p6")) {
            val page = picture(name)!!
            val expected = truth(name)
            val hits = SWEEP_ANGLES.map { angle ->
                val started = System.nanoTime()
                val lines = ocr.read(turnedWhole(page, angle))
                ms += (System.nanoTime() - started) / 1_000_000
                found(expected, lines)
            }
            all = IntArray(all.size) { all[it] + hits[it] }
            total += expected.size
            report.appendLine("%-4s".format(name) + hits.joinToString("") { "%7s".format("%.0f%%".format(100.0 * it / expected.size)) })
        }
        report.appendLine("all " + all.joinToString("") { "%7s".format("%.0f%%".format(100.0 * it / total)) })
        report.appendLine("${SWEEP_ANGLES.size * 7} pages read in $ms ms")
        println(report)
    }

    @Test
    fun aSpeechBubbleIsOneBox() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val blocks = blocks("p5")
        // Each bubble's columns, right to left; the sound effect on its own
        assertEquals(blocks.toString(), 4, blocks.size)
        for (columns in listOf(listOf("本気で", "行くつもりか"), listOf("当たり前だろ", "約束したんだ"), listOf("待って", "私も一緒に", "連れて行って"))) {
            val block = blocks.single { columns[0] in it }
            assertTrue(block, columns.zipWithNext().all { (a, b) -> block.indexOf(a) in 0 until block.indexOf(b) })
        }
        assertTrue(blocks.toString(), blocks.any { it.startsWith("ドン") && it.length <= 3 })
    }

    @Test
    fun aParagraphIsOneBoxAndParagraphsStayApart() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        // Rows, each paragraph a box of its own (the heading too)
        val rows = blocks("p1")
        val truth = JSONObject(javaClass.getResource("/ocr/truth.json")!!.readText()).getJSONArray("p1")
        assertEquals(rows.toString(), truth.length(), rows.size)
        for (i in 0 until truth.length()) {
            val paragraph = japanese(truth.getString(i))
            assertTrue("${truth.getString(i)}: $rows", rows.any { japanese(it).count { c -> c in paragraph } >= paragraph.size * 0.9 })
        }
        // Columns: each a paragraph of its own, in pieces where the detector cut one (……やっぱり、 | そういうことだったのか)
        val columns = blocks("p6")
        assertEquals(columns.toString(), 5, columns.size)
        assertTrue(columns.toString(), columns.any { "やっぱり" in it && "そういうこと" in it })
        // Furigana stays beside its column, which stays apart from the next
        val ruby = blocks("p2")
        assertTrue(ruby.toString(), ruby.none { "夜更け" in it && "祖母" in it })
        assertTrue(ruby.toString(), "とどろ" in ruby)
    }

    @Test
    fun aMangaPagesBubblesAreOneBoxEach() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        // The page drawn for the tests (scripts/make-test-manga.py) in mokuro's reader, its text
        // hidden: a box for each bubble, the narration, the sound effect and the sign, as truth.json
        // has them (the sign's two rows in one box)
        val blocks = blocks(MANGA_PAGE)
        val truth = JSONObject(javaClass.getResource("/ocr/truth.json")!!.readText()).getJSONArray(MANGA_PAGE)
        val texts = (0 until truth.length()).map { truth.getString(it) }
        assertEquals(blocks.toString(), texts.size - 1, blocks.size)
        for (text in texts) {
            val expected = japanese(text)
            assertTrue("$text: $blocks", blocks.any { japanese(it).count { c -> c in expected } >= expected.size * 0.8 })
        }
        // Each box a bubble's whole text, not two bubbles': no box has more than one's
        for (block in blocks) assertTrue("$block: $blocks", japanese(block).size <= texts.maxOf { japanese(it).size } + 2)
    }

    @Test
    fun anAreaReadByHandFindsSmallTextTheWholeScreenDoesnt() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val ocr = ocr(models!!)
        // The test manga page at 40% on a phone's screen (1080 × 2400), so small: the detector
        // looks for text on the whole screen shrunk to 960 pixels long, and finds little of it
        val image = ImageIO.read(javaClass.getResource("/mokuro/snow/001.png"))
        val page = Picture(image.width, image.height, image.getRGB(0, 0, image.width, image.height, null, 0, image.width))
        val small = page.scaled(page.width * 2 / 5, page.height * 2 / 5)
        val screen = Picture(1080, 2400, IntArray(1080 * 2400) { i -> if (i % 1080 < small.width && i / 1080 < small.height) small[i % 1080, i / 1080] else -1 })
        val whole = ocr.read(screen)
        // Its bubbles and the narration, as mokuro has their boxes (on the page)
        val areas = mapOf(
            Box(346, 653, 525, 922) to "早くしないと雪だるまを作る時間がなくなっちゃう",
            Box(961, 621, 1093, 894) to "うーんあと五分だけ寝かせてくれ",
            Box(1074, 83, 1156, 383) to "その日の朝町は一面の雪だった",
            Box(429, 95, 527, 400) to "ねえ起きて外が真っ白だよ",
            Box(659, 1167, 758, 1428) to "わかったよ行けばいいんだろ",
        )
        var byArea = 0
        var byScreen = 0
        var total = 0
        for ((box, text) in areas) {
            // Drawn a little bigger than the text, as a finger would
            val area = Box(box.left * 2 / 5 - 8, box.top * 2 / 5 - 8, box.right * 2 / 5 + 8, box.bottom * 2 / 5 + 8)
            val lines = ocr.readArea(screen, area)
            for (line in lines) assertTrue("${line.text} at ${line.bounds}, outside $area", area.contains((line.bounds.left + line.bounds.right) / 2, (line.bounds.top + line.bounds.bottom) / 2))
            val inside = whole.filter { area.contains((it.bounds.left + it.bounds.right) / 2, (it.bounds.top + it.bounds.bottom) / 2) }
            byArea += found(japanese(text), lines)
            byScreen += found(japanese(text), inside)
            total += japanese(text).size
        }
        println("Areas read by hand: $byArea of $total characters; the whole screen read: $byScreen")
        assertTrue("$byArea of $total", byArea >= total * 0.9)
        assertTrue("$byArea, the whole screen $byScreen", byArea > byScreen + total / 4)
    }

    @Test
    fun anAreaReadByHandHasItsLinesWhereTheyAre() {
        assumeTrue("no OCR models (the build's ocrModels task)", models != null)
        val image = ImageIO.read(javaClass.getResource("/mokuro/snow/001.png"))
        val page = Picture(image.width, image.height, image.getRGB(0, 0, image.width, image.height, null, 0, image.width))
        // The bubble 早くしないと…, its columns where mokuro found them on the page
        val lines = ocr(models!!).readArea(page, Box(330, 630, 545, 940))
        val first = lines.single { it.text.startsWith("早く") }
        assertTrue(first.bounds.toString(), abs(first.bounds.left - 480) <= 12 && abs(first.bounds.right - 525) <= 12 && abs(first.bounds.top - 655) <= 15)
        assertTrue(first.vertical)
        // Its characters one under the other, inside the column
        val boxes = first.characters.filterNotNull()
        assertTrue(boxes.toString(), boxes.zipWithNext().all { (a, b) -> b.centerY > a.centerY })
        assertTrue(boxes.toString(), boxes.all { it.centerX in first.bounds.left.toFloat()..first.bounds.right.toFloat() })
    }

    /** How many of [expected]'s characters [lines] have, each once */
    private fun found(expected: List<Char>, lines: List<OcrLine>): Int {
        val read = lines.flatMap { japanese(it.text) }.groupingBy { it }.eachCount().toMutableMap()
        return expected.count { c -> (read[c] ?: 0).let { if (it > 0) { read[c] = it - 1; true } else false } }
    }

    /** OCR's Japanese lines of a page, as [OcrBlocks] puts them together */
    private fun blocks(name: String): List<String> = OcrBlocks.group(
        ocr(models!!).read(picture(name)!!).filter { japanese(it.text).isNotEmpty() }.map { ScreenBlock(it.text, it.bounds, it.characters, ocr = true) },
    ).map { it.text }

    private fun ocr(dir: File): PaddleOcr {
        val env = OrtEnvironment.getEnvironment()
        fun model(file: String): OcrModel {
            // Not its warnings about the models' unused values
            val options = OrtSession.SessionOptions().apply { setSessionLogLevel(OrtLoggingLevel.ORT_LOGGING_LEVEL_ERROR) }
            val session = env.createSession(File(dir, file).path, options)
            return OcrModel { input, shape ->
                OnnxTensor.createTensor(env, FloatBuffer.wrap(input), shape).use { tensor ->
                    session.run(mapOf(session.inputNames.first() to tensor)).use { result ->
                        val out = result[0] as OnnxTensor
                        // A copy already (the recognizer's is megabytes a line): its array, not another copy
                        val buffer = out.floatBuffer
                        val values = if (buffer.hasArray() && buffer.arrayOffset() == 0 && buffer.array().size == buffer.remaining()) buffer.array()
                        else FloatArray(buffer.remaining()).also { buffer.get(it) }
                        Tensor(values, out.info.shape)
                    }
                }
            }
        }
        return PaddleOcr(model("det.onnx"), model("rec.onnx"), File(dir, "characters.txt").readText())
    }

    /** The Japanese characters ocr/truth.json says [name] has */
    private fun truth(name: String) = JSONObject(javaClass.getResource("/ocr/truth.json")!!.readText()).getJSONArray(name).let { list ->
        (0 until list.length()).flatMap { japanese(list.getString(it)) }
    }

    /** [picture] turned [degrees] clockwise about its middle, white where it has nothing */
    private fun turned(picture: Picture, degrees: Double): Picture {
        val r = Math.toRadians(degrees)
        val c = kotlin.math.cos(r).toFloat()
        val s = kotlin.math.sin(r).toFloat()
        val cx = picture.width / 2f
        val cy = picture.height / 2f
        val out = IntArray(picture.pixels.size) { i ->
            val dx = i % picture.width + 0.5f - cx
            val dy = i / picture.width + 0.5f - cy
            val x = dx * c + dy * s + cx
            val y = -dx * s + dy * c + cy
            if (x < 0 || y < 0 || x >= picture.width || y >= picture.height) 0xffffffff.toInt() else picture.at(x, y)
        }
        return Picture(picture.width, picture.height, out)
    }

    /** [picture] turned [degrees] clockwise, on a canvas big enough for all of it, white around it */
    private fun turnedWhole(picture: Picture, degrees: Double): Picture {
        if (degrees == 0.0) return picture
        val r = Math.toRadians(degrees)
        val c = kotlin.math.cos(r).toFloat()
        val s = kotlin.math.sin(r).toFloat()
        val w = kotlin.math.ceil(picture.width * abs(c) + picture.height * abs(s)).toInt()
        val h = kotlin.math.ceil(picture.width * abs(s) + picture.height * abs(c)).toInt()
        val cx = picture.width / 2f
        val cy = picture.height / 2f
        val out = IntArray(w * h) { i ->
            val dx = i % w + 0.5f - w / 2f
            val dy = i / w + 0.5f - h / 2f
            val x = dx * c + dy * s + cx
            val y = -dx * s + dy * c + cy
            if (x < 0 || y < 0 || x >= picture.width || y >= picture.height) 0xffffffff.toInt() else picture.at(x, y)
        }
        return Picture(w, h, out)
    }

    /** A page in ocr/, or a saved screen's screenshot in captures/ */
    private fun picture(name: String): Picture? {
        val image = javaClass.getResource("/ocr/$name.png")?.let { ImageIO.read(it) }
            ?: javaClass.getResource("/captures/$name.hiroi.webp")?.let { ImageIO.read(it) }
            ?: return null
        return Picture(image.width, image.height, image.getRGB(0, 0, image.width, image.height, null, 0, image.width))
    }

    private companion object {
        /** The test manga page in mokuro's reader with its text hidden, saved with Hiroi */
        const val MANGA_PAGE = "2026-12-07_21-28-39_WebView-Shell"

        val SWEEP_ANGLES = listOf(0.0, 1.0, 2.0, 3.5, 6.0, 10.0, 15.0, 22.0, 30.0, 38.0, -8.0)
    }

    private fun japanese(text: String) = Normalizer.normalize(text, Normalizer.Form.NFKC).filter { c ->
        c in '぀'..'ヿ' || c in '一'..'鿿' || c in '㐀'..'䶿' || c in "ー々〆"
    }.toList()
}
