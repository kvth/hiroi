package io.github.kvth.hiroi.marks

import android.annotation.SuppressLint
import android.content.Context
import android.os.Handler
import android.os.Looper
import android.webkit.WebView
import android.webkit.WebViewClient
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * Runs the user's field script (the body of a JavaScript function taking `note` and returning
 * words) like AnkiMark's sandbox does: in a WebView of its own, with no network or file access
 * and no bridge to the app, so DOMParser works. Call [evaluate] off the main thread; the WebView lives
 * on the main thread until [close].
 */
class FieldScript(context: Context) : AutoCloseable {
    private val context = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    private var web: WebView? = null

    /**
     * What [script] (the Rust core's field_script_runner makes it, the user's code run on the
     * notes) gives, as the WebView answers: JSON, "null" if nothing. Blocks until it has.
     */
    fun evaluate(script: String): String? {
        check(Looper.myLooper() != Looper.getMainLooper()) { "FieldScript.evaluate blocks; call it off the main thread" }
        val answer = AtomicReference<String?>()
        val done = CountDownLatch(1)
        main.post {
            webView { view ->
                view.evaluateJavascript(script) { value ->
                    answer.set(value)
                    done.countDown()
                }
            }
        }
        if (!done.await(TIMEOUT_S, TimeUnit.SECONDS)) throw IllegalStateException("The field script didn't finish within $TIMEOUT_S s.")
        return answer.get()
    }

    /** Calls [then] with a WebView that has loaded its empty page. */
    @SuppressLint("SetJavaScriptEnabled")
    private fun webView(then: (WebView) -> Unit) {
        web?.let { return then(it) }
        val view = WebView(context)
        view.settings.apply {
            javaScriptEnabled = true
            blockNetworkLoads = true
            allowFileAccess = false
            allowContentAccess = false
        }
        view.webViewClient = object : WebViewClient() {
            private var loaded = false
            override fun onPageFinished(v: WebView, url: String?) {
                if (loaded) return
                loaded = true
                web = view
                then(view)
            }
        }
        view.loadDataWithBaseURL(null, "<!doctype html><meta charset=utf-8>", "text/html", "utf-8", null)
    }

    override fun close() {
        main.post {
            web?.destroy()
            web = null
        }
    }

    private companion object {
        const val TIMEOUT_S = 60L
    }
}
