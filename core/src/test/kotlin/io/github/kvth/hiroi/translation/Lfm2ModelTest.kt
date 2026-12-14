package io.github.kvth.hiroi.translation

import io.github.kvth.hiroi.translation.Lfm2Model.Step
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class Lfm2ModelTest {
    @Test
    fun betweenJapaneseAndEnglishItselfOtherLanguagesWithFirefox() {
        assertEquals(listOf(Step(true, "ja", "en")), Lfm2Model.steps("ja", "en"))
        assertEquals(listOf(Step(true, "en", "ja")), Lfm2Model.steps("en", "ja"))
        assertEquals(listOf(Step(true, "ja", "en"), Step(false, "en", "de")), Lfm2Model.steps("ja", "de"))
        // The Translate page, into Japanese
        assertEquals(listOf(Step(false, "fr", "en"), Step(true, "en", "ja")), Lfm2Model.steps("fr", "ja"))
        assertNull(Lfm2Model.steps("fr", "de"))
        assertNull(Lfm2Model.steps("ja", "ja"))
    }

    @Test
    fun toldWhichWayAndAnsweredWithoutSubtitleDashes() {
        assertEquals("Translate to English.", Lfm2Model.systemPrompt("en"))
        assertEquals("Translate to Japanese.", Lfm2Model.systemPrompt("ja"))
        assertEquals("You got a big chest.", Lfm2Model.clean("- You got a big chest.\n"))
        assertEquals("I'm fine - really.", Lfm2Model.clean("I'm fine - really."))
    }
}
