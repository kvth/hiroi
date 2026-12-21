package io.github.kvth.hiroi

import io.github.kvth.hiroi.saved.HiroiWebp
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.File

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
    fun aHandleGoesBetweenTheCharactersNearest() {
        val characters = line("吾輩は猫", 0f, 0f) + line("である", 0f, 10f)
        // Before or after the character it's on, by its middle
        assertEquals(2, CharacterHit.boundaryAt(characters, 22f, 5f, vertical = false))
        assertEquals(3, CharacterHit.boundaryAt(characters, 27f, 5f, vertical = false))
        // Below the second line (a handle hangs under it), its character still
        assertEquals(6, CharacterHit.boundaryAt(characters, 17f, 30f, vertical = false))
        // Past either end of the text, its end
        assertEquals(0, CharacterHit.boundaryAt(characters, -40f, -20f, vertical = false))
        assertEquals(7, CharacterHit.boundaryAt(characters, 90f, 25f, vertical = false))
        // Right of the shorter second line, level with it: its end, not the first line's nearer 猫
        assertEquals(7, CharacterHit.boundaryAt(characters, 45f, 15f, vertical = false))
        assertNull(CharacterHit.boundaryAt(listOf(null, null), 5f, 5f, vertical = false))
    }

    @Test
    fun aHandleInAColumnGoesByItsMiddleDownIt() {
        val column = "吾輩は".indices.map { BoxF(0f, it * 10f, 10f, (it + 1) * 10f) }
        assertEquals(1, CharacterHit.boundaryAt(column, 2f, 13f, vertical = true))
        assertEquals(2, CharacterHit.boundaryAt(column, 2f, 17f, vertical = true))
        assertEquals(3, CharacterHit.boundaryAt(column, 5f, 40f, vertical = true))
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
        val file = File(javaClass.getResource("/captures/2026-12-06_20-32-03_WebView-Shell.hiroi.webp")!!.toURI())
        val tree = String(HiroiWebp.entries(file)!!.getValue("tree.json"))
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
