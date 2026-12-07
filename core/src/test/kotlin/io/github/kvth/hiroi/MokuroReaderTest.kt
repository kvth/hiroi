package io.github.kvth.hiroi

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File
import java.util.zip.ZipFile

/**
 * The page of manga drawn for the tests (scripts/make-test-manga.py), read by mokuro
 * (mokuro/snow.mokuro), in mokuro's reader (reader.mokuro.app) with *Always show OCR* on, saved
 * with Hiroi (captures/): each of mokuro's blocks is one box, its lines joined in order, even the
 * bubble whose columns are a character apart.
 */
class MokuroReaderTest {

    @Test
    fun eachOfMokurosBlocksIsOneBox() {
        val mokuro = JSONObject(javaClass.getResource("/mokuro/snow.mokuro")!!.readText())
        val blocks = mokuro.getJSONArray("pages").getJSONObject(0).getJSONArray("blocks")
        val expected = (0 until blocks.length()).map { i ->
            val lines = blocks.getJSONObject(i).getJSONArray("lines")
            letters((0 until lines.length()).joinToString("") { lines.getString(it) })
        }
        val zip = File(javaClass.getResource("/captures/$PAGE.hiroi.zip")!!.toURI())
        val tree = ZipFile(zip).use { z -> z.getInputStream(z.getEntry("tree.json")).use { String(it.readBytes()) } }
        val boxes = ScreenTextReader.boxes(ScreenTextReader.read(ScreenJson.tree(JSONObject(tree))).blocks).map { letters(it.text) }
        assertEquals(expected.sorted(), boxes.sorted())
    }

    /** Without punctuation, which the reader writes its own way (．．． as …) */
    private fun letters(text: String) = text.filter { it.isLetterOrDigit() }

    private companion object {
        const val PAGE = "2026-12-07_21-30-04_WebView-Shell"
    }
}
