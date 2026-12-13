package io.github.kvth.hiroi

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.File
import java.util.zip.ZipFile

class CharacterHitTest {
    /** One line's characters, [size] each, from ([x], [y]) */
    private fun line(text: String, x: Float, y: Float, size: Float = 10f) = text.indices.map { BoxF(x + it * size, y, x + (it + 1) * size, y + size) }

    @Test
    fun aTapFindsTheCharacterUnderIt() {
        val characters = line("吾輩は猫", 0f, 0f)
        assertEquals(2, CharacterHit.at(characters, 25f, 5f))
        // Between lines, the nearest within half a line; further off, none
        assertEquals(2, CharacterHit.at(characters, 25f, 14f))
        assertNull(CharacterHit.at(characters, 25f, 30f))
    }

    @Test
    fun aCharacterInTheWholeBoxIsntWhereTheTapIs() {
        // 吾輩は<br>猫である: Chrome can't place the line break, and gives the paragraph's box
        val characters = line("吾輩は", 0f, 0f) + BoxF(0f, 0f, 50f, 20f) + line("猫である", 0f, 10f)
        assertEquals(4, CharacterHit.at(characters, 5f, 15f))
        assertEquals(6, CharacterHit.at(characters, 25f, 15f))
        assertEquals(null, CharacterHit.placed(characters)[3])
        // Characters in one place are kept: none holds another's
        val whole = BoxF(0f, 0f, 50f, 20f)
        assertEquals(listOf(whole, whole), CharacterHit.placed(listOf(whole, whole)))
        // A character with a zero-width one at its edge (Spotify's word joiners) keeps its place
        val joined = listOf(BoxF(0f, 0f, 10f, 10f), BoxF(10f, 0f, 10f, 10f), BoxF(10f, 0f, 20f, 10f))
        assertEquals(joined, CharacterHit.placed(joined))
    }

    /**
     * A WebView's paragraph in two lines (captures/), where Chrome gave the space where the line
     * wraps the whole paragraph's box: a tap on これ in the second line found that space before.
     */
    @Test
    fun aTapOnAWrappedParagraphsSecondLine() {
        val zip = File(javaClass.getResource("/captures/2026-12-06_20-32-03_WebView-Shell.hiroi.zip")!!.toURI())
        val tree = ZipFile(zip).use { z -> z.getInputStream(z.getEntry("tree.json")).use { String(it.readBytes()) } }
        val blocks = ScreenTextReader.boxes(ScreenTextReader.read(ScreenJson.tree(JSONObject(tree))).blocks)
        val block = blocks.first { "書く。 b) これより前" in it.text }
        val characters = block.characters!!
        val kore = block.textOffset + block.text.indexOf("これより前")
        val tap = characters[kore]!!
        assertEquals(kore, CharacterHit.at(characters, tap.centerX, tap.centerY))
        val mae = kore + "これより".length
        assertEquals(mae, CharacterHit.at(characters, characters[mae]!!.centerX, characters[mae]!!.centerY))
    }
}
