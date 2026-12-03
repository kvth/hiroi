package io.github.kvth.hiroi.stats

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class WordCommentsTest {
    @get:Rule
    val temp = TemporaryFolder()

    private val file by lazy { File(temp.root, "comments.json") }

    @Test
    fun keepsAWordsCommentInTheFileByItsReading() {
        val comments = WordComments(file)
        assertNull(comments.get("生", "なま"))
        comments.set("生", "なま", "  raw, as in 生ビール\nnot せい  ")
        comments.set("生", "せい", "life")
        val again = WordComments(file)
        assertEquals("raw, as in 生ビール\nnot せい", again.get("生", "なま"))
        assertEquals("life", again.get("生", "せい"))
        assertNull(again.get("生", "いき"))
        assertFalse(File(file.path + ".new").exists())
    }

    @Test
    fun aBlankCommentTakesItAway() {
        val comments = WordComments(file)
        comments.set("猫", "ねこ", "cat")
        comments.set("猫", "ねこ", " \n ")
        assertNull(comments.get("猫", "ねこ"))
        assertNull(WordComments(file).get("猫", "ねこ"))
    }

    @Test
    fun anUnreadableFileIsNoComments() {
        file.writeText("not json")
        val comments = WordComments(file)
        assertNull(comments.get("猫", "ねこ"))
        comments.set("猫", "ねこ", "cat")
        assertEquals("cat", WordComments(file).get("猫", "ねこ"))
    }
}
