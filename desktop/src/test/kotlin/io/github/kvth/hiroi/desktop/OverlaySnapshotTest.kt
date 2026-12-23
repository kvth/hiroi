package io.github.kvth.hiroi.desktop

import com.sun.net.httpserver.HttpServer
import io.github.kvth.hiroi.ScreenBlock
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.translation.TranslationService
import io.github.kvth.hiroi.translation.TranslationSettings
import javafx.application.Platform
import javafx.embed.swing.SwingFXUtils
import javafx.scene.control.Menu
import javafx.scene.input.KeyCode
import javafx.scene.input.MouseEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.awt.Color
import java.awt.Font
import java.awt.RenderingHints
import java.awt.image.BufferedImage
import java.io.File
import java.net.InetSocketAddress
import java.net.URLDecoder
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import javax.imageio.ImageIO

/**
 * The overlay over a picture of the Help's example sentences, with the example dictionary, driven
 * as a mouse and keys would: a lookup, the arrows on into the next block, Join, the word under
 * the mouse in short, Translate every block (by a translation URL of the test's own), zoom,
 * Share's menu and the profile of the app in front. Pictures of each step in
 * HIROI_OVERLAY_SNAPSHOTS; only with that set (and a display).
 */
class OverlaySnapshotTest {
    private val out = System.getenv("HIROI_OVERLAY_SNAPSHOTS")?.let(::File)
    private val log = StringBuilder()

    private fun <T> onFx(work: () -> T): T {
        var result: Result<T>? = null
        val done = CountDownLatch(1)
        Platform.runLater { result = runCatching(work); done.countDown() }
        assertTrue(done.await(30, TimeUnit.SECONDS))
        return result!!.getOrThrow()
    }

    private fun waitFor(what: String, seconds: Int = 20, test: () -> Boolean) {
        val until = System.currentTimeMillis() + seconds * 1000L
        while (System.currentTimeMillis() < until) {
            if (onFx(test)) return
            Thread.sleep(100)
        }
        throw AssertionError("Waited for $what")
    }

    private fun snap(overlay: Overlay, name: String) {
        Thread.sleep(300)
        val image = onFx { overlay.snapshot() }
        ImageIO.write(SwingFXUtils.fromFXImage(image, null), "png", File(out, "$name.png"))
    }

    private fun note(text: String) {
        log.appendLine(text)
        println(text)
    }

    /** The example sentences: two lines, the second's sentence cut over two bubbles apart, a column on the right, a line at the bottom */
    private fun picture(): BufferedImage {
        val image = BufferedImage(1600, 1000, BufferedImage.TYPE_INT_RGB)
        val g = image.createGraphics()
        g.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON)
        g.color = Color.WHITE
        g.fillRect(0, 0, image.width, image.height)
        g.color = Color(30, 30, 30)
        g.font = Font("Noto Sans CJK JP", Font.PLAIN, 40)
        g.drawString("昨日、友達に新しいアプリを教えてもらいました。", 80, 120)
        g.drawString("早速使ってみたけど、設定を変えなかったので、", 80, 330)
        g.drawString("通知が届かなかった。", 700, 520)
        val column = "毎日、日本語を勉強しています。"
        for ((i, c) in column.withIndex()) g.drawString(c.toString(), 1450, 120 + i * 50)
        g.color = Color.WHITE
        g.fillRect(0, 820, 1300, 180)
        g.color = Color(20, 20, 20)
        g.drawString("子供の頃は野菜を食べさせられた。", 80, 900)
        g.dispose()
        return image
    }

    private fun blockWith(overlay: Overlay, text: String): ScreenBlock =
        onFx { overlay.readBlocks.orEmpty().first { text in it.text } }

    /** Where [block]'s character [i] shows */
    private fun at(overlay: Overlay, block: ScreenBlock, i: Int): Pair<Double, Double> = onFx {
        val c = block.characters!![block.textOffset + i]!!
        overlay.viewOf((c.left + c.right) / 2, (c.top + c.bottom) / 2)
    }

    @Test
    fun theOverlayDrivenAsByAMouse() {
        assumeTrue(out != null)
        out!!.mkdirs()
        runCatching { Platform.startup {} }
        Platform.setImplicitExit(false)
        if (!Desktop.dictionaries.hasDictionaries()) DictionaryImport.import(File(System.getProperty("hiroi.exampleDictionary"))) {}
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/") { exchange ->
                val text = URLDecoder.decode(exchange.requestURI.rawQuery.substringAfter("q=").substringBefore('&'), "UTF-8")
                val english = mapOf(
                    "昨日" to "Yesterday a friend told me about a new app.",
                    "早速" to "I tried it right away, but since I didn't change the settings, the notifications didn't arrive.",
                    "毎日" to "I study Japanese every day.",
                    "子供" to "As a child I was made to eat vegetables.",
                ).entries.firstOrNull { text.startsWith(it.key) }?.value ?: "[$text]"
                Thread.sleep(300)
                val body = """{"translatedText": "$english"}""".toByteArray()
                exchange.sendResponseHeaders(200, body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            start()
        }
        try {
            // A profile for the app in front, which the overlay uses, with its own translation service
            val profiles = Desktop.profiles
            val okular = profiles.list().firstOrNull { it.name == "Okular" } ?: profiles.add("Okular")
            profiles.setApps(okular.id, setOf("org.kde.okular"))
            TranslationSettings(Desktop.preferences("translation", okular.id)).services =
                listOf(TranslationService("custom", "http://127.0.0.1:${server.address.port}/?q={text}&to={target}"))
            val default = profiles.default

            val overlay = onFx { Overlay(picture(), null, "Hiroi test", null, "org.kde.okular") }
            waitFor("OCR", 240) { overlay.readBlocks != null }
            Thread.sleep(1500)
            note("Blocks: " + onFx { overlay.readBlocks!!.map { it.text } })
            assertEquals(okular.id, overlay.profileInUse)
            assertEquals(okular.id, Desktop.activeProfile())
            snap(overlay, "1-read")

            // 友達 clicked
            val first = blockWith(overlay, "友達")
            val (fx, fy) = at(overlay, first, first.text.indexOf("友達"))
            onFx { overlay.click(fx, fy) }
            waitFor("友達's results") { overlay.shownWord != null }
            note("Clicked: ${onFx { overlay.shownWord }}")
            assertEquals("友達", onFx { overlay.shownWord })
            Thread.sleep(1500)
            snap(overlay, "2-lookup")

            // → through the words, on past the block's end
            val words = mutableListOf<String>()
            repeat(12) {
                val before = onFx { overlay.shown }
                onFx { overlay.key(KeyCode.RIGHT) }
                waitFor("the next word") { overlay.shown > before }
                words += onFx { overlay.shownWord ?: "(${overlay.shownText})" }
            }
            note("→: $words; now in ${onFx { overlay.shownText }}")
            // On through the blocks: the second line, the bubble apart
            assertTrue(words.containsAll(listOf("新しい", "早速", "届かなかった")))
            assertTrue("、" !in words && "。" !in words)
            val beforeLeft = onFx { overlay.shown }
            onFx { overlay.key(KeyCode.LEFT) }
            waitFor("the word before") { overlay.shown > beforeLeft }
            note("←: ${onFx { overlay.shownWord }} in ${onFx { overlay.shownText }}")
            snap(overlay, "3-stepped")

            // Join: the second line, then J and the bubble apart
            val second = blockWith(overlay, "早速")
            val third = blockWith(overlay, "通知")
            val (sx, sy) = at(overlay, second, 2)
            onFx { overlay.click(sx, sy) }
            waitFor("早速's results") { overlay.shownText == second.text }
            onFx { overlay.key(KeyCode.J) }
            snap(overlay, "4-joining")
            val (tx, ty) = at(overlay, third, 1)
            onFx { overlay.click(tx, ty) }
            waitFor("the blocks joined") { overlay.shownText == second.text + third.text }
            note("Joined: ${onFx { overlay.shownText }}")
            onFx { overlay.key(KeyCode.ESCAPE) }
            Thread.sleep(1000)
            snap(overlay, "5-joined")

            // The word under the mouse
            val last = blockWith(overlay, "野菜")
            val (hx, hy) = at(overlay, last, last.text.indexOf("食べ"))
            onFx { overlay.mouse(MouseEvent.MOUSE_MOVED, hx, hy) }
            waitFor("the word in short") { overlay.briefShown != null }
            note("Brief: ${onFx { overlay.briefShown }}")
            snap(overlay, "6-brief")

            // Share's menu
            onFx { overlay.openShareMenu() }
            val sections = onFx { overlay.shareMenu!!.items.map { it.text to (it as Menu).items.map { item -> item.text } } }
            note("Share: $sections")
            assertTrue(sections.any { it.first.startsWith("Word: ") && "DeepL" in it.second })
            onFx { overlay.shareMenu!!.hide() }

            // Every block translated over it
            onFx { overlay.mouse(MouseEvent.MOUSE_EXITED, 0.0, 0.0) }
            onFx { overlay.key(KeyCode.T, shift = true) }
            Thread.sleep(3000)
            note("Translation of the joined block: ${onFx { overlay.shownTranslation }}")
            assertNotNull(onFx { overlay.shownTranslation })
            snap(overlay, "7-translated")
            onFx { overlay.key(KeyCode.T, shift = true) }

            // A right click: just that block
            val (rx, ry) = at(overlay, last, 2)
            onFx { overlay.mouse(MouseEvent.MOUSE_RELEASED, rx, ry, javafx.scene.input.MouseButton.SECONDARY) }
            Thread.sleep(1500)
            snap(overlay, "8-one-translated")

            // Zoomed in on the column, then → follows the words
            val column = blockWith(overlay, "勉強")
            val (cx, cy) = at(overlay, column, 0)
            repeat(6) { onFx { overlay.scroll(cx, cy, up = true) } }
            note("Zoom: ${onFx { overlay.zoomedIn }}")
            assertTrue(onFx { overlay.zoomedIn } > 2.0)
            snap(overlay, "9-zoomed")
            // Kept over the window, the column may have moved
            val (zx, zy) = at(overlay, column, 0)
            onFx { overlay.click(zx, zy) }
            waitFor("毎日's results") { overlay.shownText == column.text }
            repeat(4) {
                val before = onFx { overlay.shown }
                onFx { overlay.key(KeyCode.RIGHT) }
                waitFor("the next word") { overlay.shown > before }
            }
            note("Zoomed, stepped to ${onFx { overlay.shownWord }}")
            snap(overlay, "10-zoomed-stepped")

            onFx { overlay.close() }
            assertNotEquals(okular.id, Desktop.activeProfile())
            assertEquals(default, Desktop.activeProfile())
        } finally {
            server.stop(0)
            File(out, "steps.txt").writeText(log.toString())
            onFx { ActiveProfile.current { -1 } }
        }
    }
}
