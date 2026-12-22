package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Box
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** The desktop's OCR, with the models from the jar's resources, on core's test pages */
class OcrTest {
    private val page = Images.picture(Images.read(File(System.getProperty("hiroi.ocrPages"), "p1.png")))

    @Test
    fun aPageIsReadInBlocks() {
        val texts = Ocr.read(page).map { it.text }
        assertTrue(texts.toString(), "駅前の喫茶店で" in texts)
        // A paragraph's rows are one block, as on the phone
        assertTrue(texts.toString(), texts.any { it.startsWith("朝の駅前は通勤客で") && it.endsWith("評判がいい。") })
    }

    @Test
    fun anAreaIsReadByItself() {
        val title = Ocr.read(page).first { it.text == "駅前の喫茶店で" }.bounds
        val area = Box(title.left - 20, title.top - 20, title.right + 20, title.bottom + 20)
        val read = Ocr.readArea(page, area)
        assertEquals(listOf("駅前の喫茶店で"), read.map { it.text })
        assertEquals(area, read.single().area)
    }
}
