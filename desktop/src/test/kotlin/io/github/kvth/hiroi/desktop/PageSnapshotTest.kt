package io.github.kvth.hiroi.desktop

import javafx.application.Platform
import javafx.embed.swing.SwingFXUtils
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import javax.imageio.ImageIO

/** The window's pages as PNGs in HIROI_SNAPSHOTS, to look at; only with that set (and a display) */
class PageSnapshotTest {
    @Test
    fun pages() {
        val out = System.getenv("HIROI_SNAPSHOTS")?.let(::File)
        assumeTrue(out != null)
        out!!.mkdirs()
        runCatching { Platform.startup {} }
        Platform.setImplicitExit(false)
        val done = CountDownLatch(1)
        Platform.runLater {
            try {
                val window = MainWindow(HiroiApp())
                window.show()
                for ((name, image) in window.snapshots()) ImageIO.write(SwingFXUtils.fromFXImage(image, null), "png", File(out, "$name.png"))
            } finally {
                done.countDown()
            }
        }
        done.await(60, TimeUnit.SECONDS)
        // The pages that load in a web view, given time to
        for (name in listOf("Kanji")) {
            lateinit var window: MainWindow
            val shown = CountDownLatch(1)
            Platform.runLater { window = MainWindow(HiroiApp()).apply { show(); selectTab(name) }; shown.countDown() }
            shown.await()
            Thread.sleep(5000)
            val taken = CountDownLatch(1)
            Platform.runLater { ImageIO.write(SwingFXUtils.fromFXImage(window.snapshot(), null), "png", File(out, "$name-loaded.png")); taken.countDown() }
            taken.await(30, TimeUnit.SECONDS)
            if (name == "Kanji") {
                // A kanji tapped in the grid, by the message its page sends: its card beside the grid
                Platform.runLater { window.kanjiPane().runInGrid("hiroi({type: 'kanji', kanji: '前'})") }
                Thread.sleep(4000)
                val card = CountDownLatch(1)
                Platform.runLater { ImageIO.write(SwingFXUtils.fromFXImage(window.snapshot(), null), "png", File(out, "Kanji-card.png")); card.countDown() }
                card.await(30, TimeUnit.SECONDS)
            }
        }
    }
}
