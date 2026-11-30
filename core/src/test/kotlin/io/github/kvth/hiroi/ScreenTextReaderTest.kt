package io.github.kvth.hiroi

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
        val text = read(app(text("日本語", Box(0, 100, 300, 160))), button, statusBar, label = "Hiroi 拾い")
        assertEquals(listOf("日本語", "通知"), text.blocks.map { it.text })
        // The status bar is left out of OCR, its text is still read
        assertEquals(listOf(Box(980, 1200, 1080, 1300), Box(0, 0, 1080, 80)), text.ignored)
        // Without Hiroi's label to go by, it's a window of the system's, whose descriptions don't count
        val unlabelled = read(app(text("日本語", Box(0, 100, 300, 160))), button, statusBar)
        assertEquals(listOf("日本語", "通知"), unlabelled.blocks.map { it.text })
        assertEquals(listOf(Box(0, 0, 1080, 80)), unlabelled.ignored)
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
