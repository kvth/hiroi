package io.github.kvth.hiroi.audio

import org.junit.Assert.assertEquals
import org.junit.Test

class LocalAudioTest {
    @Test
    fun namesSourcesAsTheAddOnDoes() {
        assertEquals("Forvo", LocalAudio.sourceName("forvo"))
        assertEquals("NHK16", LocalAudio.sourceName("nhk16"))
        assertEquals("JPod101", LocalAudio.sourceName("jpod"))
        assertEquals("mine", LocalAudio.sourceName("mine"))
    }

    @Test
    fun sortsRecordingsInTheSourcesOrder() {
        assertEquals(listOf("nhk16", "jpod", "forvo"), LocalAudio.sorted(
            listOf(LocalRecording("forvo", null, null, ""), LocalRecording("jpod", null, null, ""), LocalRecording("nhk16", null, null, "")),
            listOf("nhk16", "jpod"),
        ).map { it.source })
    }
}
