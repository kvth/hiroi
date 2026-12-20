package io.github.kvth.hiroi.translation

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TranslatedBoxesTest {

    @Test
    fun aBoxHeldShowsItsTranslationAndHeldAgainItsText() {
        val boxes = TranslatedBoxes()
        assertFalse(boxes.any())
        boxes.hold("ねえ、起きて！")
        assertTrue(boxes.shows("ねえ、起きて！"))
        assertFalse(boxes.shows("もう！"))
        assertTrue(boxes.any())
        boxes.hold("ねえ、起きて！")
        assertFalse(boxes.shows("ねえ、起きて！"))
        assertFalse(boxes.any())
    }

    @Test
    fun withTranslateOnABoxHeldShowsItsText() {
        val boxes = TranslatedBoxes()
        boxes.toggleAll()
        assertTrue(boxes.shows("もう！"))
        boxes.hold("もう！")
        assertFalse(boxes.shows("もう！"))
        assertTrue(boxes.shows("やった！"))
        assertEquals(setOf("もう！"), boxes.heldTexts)
    }

    @Test
    fun translateOnOrOffLetsGoOfTheBoxesHeld() {
        val boxes = TranslatedBoxes()
        boxes.hold("もう！")
        boxes.toggleAll()
        assertTrue(boxes.heldTexts.isEmpty())
        assertTrue(boxes.shows("もう！"))
        boxes.hold("やった！")
        boxes.toggleAll()
        assertFalse(boxes.shows("もう！"))
        assertFalse(boxes.shows("やった！"))
        boxes.hold("もう！")
        boxes.clear()
        assertFalse(boxes.any())
    }

    @Test
    fun aBoxJoinedOrCorrectedIsTranslatedIfAnyOfItsBoxesWas() {
        val boxes = TranslatedBoxes()
        boxes.hold("わかったよ")
        boxes.madeFrom("わかったよやった！", listOf("わかったよ", "やった！"))
        assertTrue(boxes.shows("わかったよやった！"))
        boxes.madeFrom("時間が", listOf("時鼎"))
        assertFalse(boxes.shows("時間が"))
        // With Translate on, one held back and one not: translated
        boxes.toggleAll()
        boxes.hold("うーん……")
        boxes.madeFrom("うーん……あと五分だけ", listOf("うーん……", "あと五分だけ"))
        assertTrue(boxes.shows("うーん……あと五分だけ"))
        // Both held back: its text
        boxes.hold("ガラッ")
        boxes.madeFrom("うーん……ガラッ", listOf("うーん……", "ガラッ"))
        assertFalse(boxes.shows("うーん……ガラッ"))
    }

    @Test
    fun theBoxesHeldComeBackAfterTheScreenIsReadAgain() {
        val boxes = TranslatedBoxes()
        boxes.restore(listOf("もう！", "やった！"))
        assertTrue(boxes.shows("もう！"))
        assertTrue(boxes.shows("やった！"))
        assertFalse(boxes.all)
    }
}
