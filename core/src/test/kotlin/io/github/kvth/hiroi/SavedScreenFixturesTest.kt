package io.github.kvth.hiroi

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.File
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream

/**
 * Saved screens exported from the app (Saved screens → Export), in test resources' captures/:
 * Hiroi still reads each one's tree as it did when it was saved. A change to reading screens that
 * changes what one shows fails here; if the change is meant, save that screen again.
 */
class SavedScreenFixturesTest {

    @Test
    fun readsTheSavedScreensAsWhenTheyWereSaved() {
        val fixtures = File(javaClass.getResource("/captures")?.toURI() ?: return).listFiles { file -> file.name.endsWith(".hiroi.zip") }.orEmpty()
        for (fixture in fixtures.sortedBy { it.name }) check(fixture)
    }

    @Test
    fun aSavedScreenIsCheckedAgainstItsTree() {
        val tree = RawScreen(
            listOf(
                RawWindow(
                    RawWindow.TYPE_APPLICATION, true, "Kindle", "com.amazon.kindle", Box(0, 0, 1080, 2400),
                    RawNode(
                        "android.widget.FrameLayout", box = Box(0, 0, 1080, 2400),
                        children = listOf(
                            RawNode("android.widget.TextView", text = " 吾輩は猫である。", box = Box(0, 100, 1080, 200)),
                            RawNode("android.widget.TextView", text = "Menu", box = Box(0, 200, 1080, 300)),
                        ),
                    ),
                ),
            ),
        )
        val text = ScreenTextReader.read(tree)
        val blocks = ScreenTextReader.boxes(text.blocks) + ScreenBlock("写真の字", Box(0, 500, 300, 600), ocr = true)
        val dir = File(System.getProperty("java.io.tmpdir"), "hiroi-fixtures-${System.nanoTime()}").apply { mkdirs() }
        try {
            check(zip(File(dir, "kindle.hiroi.zip"), tree, blocks, text.source, text.ignored))
            val changed = blocks.map { if (it.ocr) it else it.copy(text = "我輩は猫である。") }
            assertThrows(AssertionError::class.java) { check(zip(File(dir, "changed.hiroi.zip"), tree, changed, text.source, text.ignored)) }
            val elsewhere = text.source.copy(title = "Other")
            assertThrows(AssertionError::class.java) { check(zip(File(dir, "elsewhere.hiroi.zip"), tree, blocks, elsewhere, text.ignored)) }
        } finally {
            dir.deleteRecursively()
        }
    }

    /** A saved screen with just the files [check] reads */
    private fun zip(file: File, tree: RawScreen, blocks: List<ScreenBlock>, source: ScreenSource, ignored: List<Box>): File {
        ZipOutputStream(file.outputStream()).use { zip ->
            for ((name, json) in listOf("tree.json" to ScreenJson.tree(tree), "blocks.json" to ScreenJson.blocks(blocks), "source.json" to ScreenJson.source(source, ignored))) {
                zip.putNextEntry(ZipEntry(name))
                zip.write(json.toString().toByteArray())
                zip.closeEntry()
            }
        }
        return file
    }

    /**
     * The app's boxes (OCR's aside), where the text is from and the areas left out, as [file]'s
     * tree reads now, are what it saved; those OCR checked, as it may have.
     */
    private fun check(file: File) = ZipFile(file).use { zip ->
        fun json(name: String) = zip.getInputStream(zip.getEntry(name) ?: throw AssertionError("${file.name} has no $name")).use { String(it.readBytes()) }
        val text = ScreenTextReader.read(ScreenJson.tree(JSONObject(json("tree.json"))))
        val all = ScreenJson.blocks(JSONArray(json("blocks.json"))).filterNot { it.ocr }
        val read = ScreenTextReader.boxes(text.blocks)
        // The app's boxes that don't say where their characters are were checked by OCR when the
        // screen was saved (OcrCheck): kept where it read them, as the part of them it read, or not at all
        val checked = read.filter { it.characters == null && it !in all }
        val saved = all.filterNot { box -> box !in read && checked.any { box.text in it.text && box.bounds.intersects(it.bounds) } }
        val now = read - checked.toSet()
        // The texts first, which say more when they differ than whole boxes do
        assertEquals("${file.name}: the boxes' texts", saved.map { it.text }, now.map { it.text })
        assertEquals("${file.name}: the boxes", saved, now)
        val (source, ignored) = ScreenJson.source(JSONObject(json("source.json")))
        assertEquals("${file.name}: where the text is from", source, text.source)
        assertEquals("${file.name}: the areas left out", ignored, text.ignored)
    }
}
