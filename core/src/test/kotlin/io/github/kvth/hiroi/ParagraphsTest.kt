package io.github.kvth.hiroi

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class ParagraphsTest {
    /**
     * [text] as a TextView at [top] lays it out: a row per line, a character [size] square each,
     * a line break where the whole view is, as Chrome has it; [shown] says which rows are on
     * screen, the others without positions, as a TextView leaves those scrolled out of sight.
     */
    private fun view(text: String, top: Int = 100, size: Int = 40, shown: (Int) -> Boolean = { true }): ScreenBlock {
        val box = Box(0, top, 1080, top + (text.count { it == '\n' } + 1) * size)
        var row = 0
        var column = 0
        val characters = text.map { c ->
            if (c == '\n') {
                row++
                column = 0
                box.toBoxF()
            } else {
                val x = (column++ * size).toFloat()
                val y = (top + row * size).toFloat()
                BoxF(x, y, x + size, y + size).takeIf { shown(row) }
            }
        }
        return ScreenBlock(text, box, characters)
    }

    private fun texts(block: ScreenBlock) = ScreenTextReader.boxes(listOf(block)).map { it.text }

    @Test
    fun splitsAtAnEmptyLine() {
        val boxes = ScreenTextReader.boxes(listOf(view("今日は晴れ。\n明日も晴れ。\n\n　\n来週は雨だ。")))
        assertEquals(listOf("今日は晴れ。\n明日も晴れ。", "来週は雨だ。"), boxes.map { it.text })
        // Each around its own characters, which it knows from its first
        assertEquals(Box(0, 100, 240, 180), boxes[0].bounds)
        assertEquals(Box(0, 260, 240, 300), boxes[1].bounds)
        assertEquals(BoxF(0f, 260f, 40f, 300f), boxes[1].characters!![0])
        assertEquals(0, boxes[1].textOffset)
        assertEquals(6, boxes[1].characters!!.size)
    }

    @Test
    fun splitsAtALineIndentedWithAFullWidthSpace() {
        val novel = "　朝が来た。\n　彼は窓を開けて、\n外を見た。\n　雨だった。"
        assertEquals(listOf("朝が来た。", "彼は窓を開けて、\n外を見た。", "雨だった。"), texts(view(novel)))
    }

    @Test
    fun splitsAtDialogueOnALineOfItsOwnInALongText() {
        val novel = "彼は振り向いた。\n「行こう」\n「うん」\n二人は歩き出した。"
        assertEquals(listOf("彼は振り向いた。", "「行こう」", "「うん」", "二人は歩き出した。"), texts(view(novel)))
        // Only after a sentence's end: 言った runs on into its quote
        assertEquals(listOf("彼は振り向いて言った\n「行こう」", "「うん」"), texts(view("彼は振り向いて言った\n「行こう」\n「うん」")))
    }

    @Test
    fun keepsASubtitlesLinesTogether() {
        assertEquals(listOf("「行くぞ」\n「うん」"), texts(view("「行くぞ」\n「うん」")))
        assertEquals(listOf("ログインして\nください"), texts(view("ログインして\nください")))
        assertEquals(listOf("今日は晴れ。\n明日も晴れ。\n来週は雨だ。"), texts(view("今日は晴れ。\n明日も晴れ。\n来週は雨だ。")))
    }

    @Test
    fun splitsAListIntoItsItems() {
        val notice = "注意事項：\n・遅刻しないこと\n・弁当を持参\nすること\n・雨天中止"
        assertEquals(listOf("注意事項：", "・遅刻しないこと", "・弁当を持参\nすること", "・雨天中止"), texts(view(notice)))
        assertEquals(listOf("手順", "1. 開く", "2）閉じる", "(3) 戻る"), texts(view("手順\n1. 開く\n2）閉じる\n(3) 戻る")))
        assertEquals(listOf("①開く", "②閉じる"), texts(view("①開く\n②閉じる")))
        // One item isn't a list, and 1.5倍 is a number
        assertEquals(listOf("料金は\n※税込み"), texts(view("料金は\n※税込み")))
        assertEquals(listOf("速さが\n1.5倍に\n2.5倍に"), texts(view("速さが\n1.5倍に\n2.5倍に")))
    }

    @Test
    fun leavesOutAParagraphNotOnScreen() {
        // The first two rows scrolled out of sight
        val scrolled = view("昨日は雨。\n\n今日は晴れ。\n\n明日も晴れ。", shown = { it >= 2 })
        assertEquals(listOf("今日は晴れ。", "明日も晴れ。"), texts(scrolled))
    }

    @Test
    fun leavesOutAParagraphWithoutJapanese() {
        assertEquals(listOf("今日は晴れ。"), texts(view("今日は晴れ。\n\nIt's sunny today.")))
    }

    @Test
    fun keepsWhatCantBeSplit() {
        val text = "今日は晴れ。\n\n来週は雨だ。"
        // Without character positions
        assertEquals(listOf(text), texts(ScreenBlock(text, Box(0, 0, 500, 200))))
        // The field being typed in, and a box OCR read
        assertEquals(listOf(text), texts(view(text).copy(cursor = 2)))
        assertEquals(listOf(text), texts(view(text).copy(ocr = true)))
    }

    @Test
    fun takesTheSelectionFuriganaAndLinksAlong() {
        val text = " 今日は晴れ。\n\n来週は雨だ。"
        val block = view(text).copy(
            selection = 9..10,
            rubies = listOf(Ruby(1, 3, "きょう"), Ruby(9, 11, "らいしゅう")),
            links = listOf(PageLink(4, 12, "https://example.com")),
        )
        val (first, second) = ScreenTextReader.boxes(listOf(block))
        assertNull(first.selection)
        assertEquals(0..1, second.selection)
        assertEquals(listOf(Ruby(0, 2, "きょう")), first.rubies)
        assertEquals(listOf(Ruby(0, 2, "らいしゅう")), second.rubies)
        // A link over the break is in both, each its part
        assertEquals(listOf(PageLink(3, 6, "https://example.com")), first.links)
        assertEquals(listOf(PageLink(0, 3, "https://example.com")), second.links)
    }

    @Test
    fun aContainerRepeatingTheTextIsStillLeftOut() {
        val text = "今日は晴れ。\n\n来週は雨だ。"
        val container = ScreenBlock(text, Box(0, 0, 1080, 400))
        assertEquals(listOf("今日は晴れ。", "来週は雨だ。"), ScreenTextReader.boxes(listOf(container, view(text))).map { it.text })
    }
}
