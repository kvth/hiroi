package io.github.kvth.hiroi

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class ScreenJsonTest {
    private val characters = listOf(BoxF(10.5f, 20.25f, 30.125f, 40f), null, BoxF(1f / 3, 2f / 3, 1f, 1.1f))

    @Test
    fun aTreeComesBackAsItWas() {
        val screen = RawScreen(
            listOf(
                RawWindow(
                    RawWindow.TYPE_APPLICATION, true, "Chrome", "com.android.chrome", Box(0, 0, 1080, 2400),
                    RawNode(
                        "android.widget.FrameLayout", box = Box(0, 0, 1080, 2400),
                        children = listOf(
                            RawNode("android.widget.EditText", "com.android.chrome:id/url_bar", "", null, null, Box(0, 80, 1080, 200), editable = true, hint = true),
                            RawNode(
                                "android.view.View", text = "無防備に", description = "説明", state = "12:34", box = Box(1, 2, 3, 4), clickable = true, characters = characters,
                                selection = 1..2, extras = mapOf(RawNode.CHROME_ROLE to "ruby", RawNode.CHROME_HINT to "むぼうび"),
                            ),
                            RawNode("android.widget.EditText", text = "寿司を食べ", box = Box(0, 2000, 1080, 2100), editable = true, cursor = 5),
                            RawNode("android.widget.FrameLayout", visible = false),
                        ),
                    ),
                ),
                RawWindow(RawWindow.TYPE_SYSTEM, false, null, null, Box(980, 1200, 1080, 1300), RawNode(description = "Hiroi 拾い")),
            ),
            "Hiroi 拾い",
        )
        val json = ScreenJson.tree(screen).toString()
        assertEquals(screen, ScreenJson.tree(JSONObject(json)))
        // What's as usual is left out
        assertFalse("\"visible\":true" in json)
        assertFalse("\"children\":[]" in json)
    }

    @Test
    fun blocksAndWhereTheyreFromComeBackAsTheyWere() {
        val blocks = listOf(
            ScreenBlock("猫が", Box(0, 0, 100, 50), characters, textOffset = 2),
            ScreenBlock("写真の字", Box(0, 50, 100, 100), ocr = true),
            ScreenBlock("末来の話", Box(0, 50, 100, 100), ocr = true, edited = "未来の話"),
            ScreenBlock("吾輩は猫である", Box(0, 100, 100, 150), selection = 3..3),
            ScreenBlock("寿司を食べ", Box(0, 2000, 1080, 2100), cursor = 5),
            ScreenBlock("今日は漢字", Box(0, 100, 100, 150), rubies = listOf(Ruby(3, 5, "かんじ"))),
            // Read from an area by hand, and corrected; a box marked as not text
            ScreenBlock("時鼎が", Box(10, 200, 60, 400), ocr = true, edited = "時間が", area = Box(0, 190, 80, 420)),
            ScreenBlock("ロ", Box(300, 300, 320, 320), removed = true),
        )
        assertEquals(blocks, ScreenJson.blocks(JSONArray(ScreenJson.blocks(blocks).toString())))
        val source = ScreenSource("吾輩は猫である", "https://example.com", listOf(Box(0, 0, 10, 10)), "1:02:03")
        val ignored = listOf(Box(980, 1200, 1080, 1300))
        assertEquals(source to ignored, ScreenJson.source(JSONObject(ScreenJson.source(source, ignored).toString())))
        assertEquals(ScreenSource() to emptyList<Box>(), ScreenJson.source(JSONObject(ScreenJson.source(ScreenSource(), emptyList()).toString())))
    }

    @Test
    fun readsBlocksAsTheFirstSavedScreensWroteThem() {
        // Characters as doubles, a null among them
        val json = """[{"text":"猫","bounds":[0,0,10,10],"characters":[[10.5,20.25,30.125,40.0],null],"textOffset":0,"ocr":false}]"""
        assertEquals(
            listOf(ScreenBlock("猫", Box(0, 0, 10, 10), listOf(BoxF(10.5f, 20.25f, 30.125f, 40f), null))),
            ScreenJson.blocks(JSONArray(json)),
        )
    }
}
