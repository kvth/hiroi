package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.AnkiException
import javafx.application.Platform
import javafx.concurrent.Worker
import javafx.scene.web.WebView
import netscape.javascript.JSObject
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/**
 * Yomitan's Anki note building (the app's assets/yomitan/anki.js), run as the app runs it: in a
 * web view of its own that's never shown, on the JavaFX thread. [call] blocks, so call it off
 * that thread.
 */
object AnkiTemplates {
    private const val TIMEOUT_S = 30L
    private var started = false
    private val ready = CountDownLatch(1)
    private val calls = ConcurrentHashMap<Int, (String) -> Unit>()
    private val ids = AtomicInteger()

    /** Kept, as the page holds the bridge only weakly */
    private var web: WebView? = null
    private val bridge = Bridge()

    /** Calls [method] of hiroi-anki.js with [args] and returns its result. */
    fun call(method: String, args: JSONObject): Any? {
        check(!Platform.isFxApplicationThread()) { "AnkiTemplates.call blocks; call it off the JavaFX thread" }
        start()
        if (!ready.await(TIMEOUT_S, TimeUnit.SECONDS)) throw AnkiException("Yomitan's templates didn't load")
        val id = ids.incrementAndGet()
        var answer: String? = null
        val done = CountDownLatch(1)
        calls[id] = { answer = it; done.countDown() }
        val script = "hiroiAnki.call($id, ${JSONObject.quote(method)}, $args)"
        Platform.runLater { web?.engine?.executeScript(script) }
        if (!done.await(TIMEOUT_S, TimeUnit.SECONDS)) {
            calls.remove(id)
            throw AnkiException("Yomitan's templates didn't answer")
        }
        val reply = JSONObject(answer!!)
        if (reply.has("error")) throw AnkiException(reply.getString("error"))
        return reply.opt("result")
    }

    @Synchronized
    private fun start() {
        if (started) return
        started = true
        val bundle = AnkiTemplates::class.java.classLoader.getResourceAsStream("yomitan/anki.js")!!.use { it.readBytes().decodeToString() }
        Platform.runLater {
            val view = WebView()
            web = view
            view.engine.loadWorker.stateProperty().addListener { _, _, state ->
                if (state == Worker.State.SUCCEEDED) {
                    (view.engine.executeScript("window") as JSObject).setMember("HiroiAnkiBridge", bridge)
                    view.engine.executeScript(bundle)
                }
            }
            view.engine.loadContent("<!doctype html><meta charset=utf-8><body></body>")
        }
    }

    /** What hiroi-anki.js calls back: once loaded, and with each answer */
    class Bridge {
        fun ready() {
            ready.countDown()
        }

        fun done(id: Any?, json: String) {
            calls.remove((id as Number).toInt())?.invoke(json)
        }
    }
}
