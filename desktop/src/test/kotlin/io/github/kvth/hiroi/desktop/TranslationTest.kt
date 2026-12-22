package io.github.kvth.hiroi.desktop

import com.sun.net.httpserver.HttpServer
import io.github.kvth.hiroi.translation.TranslationException
import io.github.kvth.hiroi.translation.TranslationService
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetSocketAddress
import java.net.URLDecoder

/** A block translated by the online services in the settings, here a URL of one's own (the tests' own XDG folders) */
class TranslationTest {
    @Test
    fun theFirstServiceThatAnswersTranslates() {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
            createContext("/") { exchange ->
                val text = URLDecoder.decode(exchange.requestURI.rawQuery.substringAfter("q=").substringBefore('&'), "UTF-8")
                val body = """{"translatedText": "[$text]"}""".toByteArray()
                exchange.sendResponseHeaders(200, body.size.toLong())
                exchange.responseBody.use { it.write(body) }
            }
            start()
        }
        try {
            val url = "http://127.0.0.1:${server.address.port}/?q={text}&to={target}"
            // The phone's own services stay in the settings but don't count here
            Desktop.translation().services = listOf(TranslationService("firefox"), TranslationService("custom", url))
            assertEquals("[猫です]", ResultsView.translateOnline("猫です"))

            Desktop.translation().services = listOf(TranslationService("firefox"))
            val error = assertThrows(TranslationException::class.java) { ResultsView.translateOnline("猫です") }
            assertTrue(error.message, "only on the phone" in error.message!!)
        } finally {
            server.stop(0)
        }
    }
}
