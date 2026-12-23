package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.share.ShareTarget
import org.junit.Assert.assertEquals
import org.junit.Test
import java.nio.file.Files

class ShareTargetsTest {
    private val store = JsonStore(Files.createTempDirectory("hiroi-share").resolve("share.json").toFile())

    @Test
    fun thePhonesDefaultsUntilChanged() {
        assertEquals(ShareTarget.DEFAULTS, ShareTargets.load(store))
    }

    @Test
    fun targetsAreKeptAndThePhonesAppsLeftOutOfTheMenu() {
        val app = ShareTarget("app", "Takoboto", "jp.takoboto/.Main", action = "android.intent.action.SEND")
        val jisho = ShareTarget.PRESETS.first { it.name == "Jisho" }
        ShareTargets.save(listOf(app, jisho), store)
        assertEquals(listOf(app, jisho), ShareTargets.load(store))
        assertEquals(listOf(jisho), ShareTargets.usable(store))
    }
}
