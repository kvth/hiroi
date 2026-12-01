package io.github.kvth.hiroi

import io.github.kvth.hiroi.Changelog.Version
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class ChangelogTest {
    private val markdown = """
        # Changelog

        How versions are numbered, for whoever reads the file.

        ## 1.2.0

        ### Added
        - A new thing, with **bold** and *italic*
          on two lines.
        - `{marker}` & <b>

        ## 1.1.3

        Only a fix: see [the README](https://example.org/a?b=1&c=2).

        ## 1.0.0

        - First
    """.trimIndent()

    @Test
    fun versionsNewestFirstWithoutWhatComesBefore() {
        val changelog = Changelog.parse(markdown)
        assertEquals(listOf(Version(1, 2, 0), Version(1, 1, 3), Version(1, 0, 0)), changelog.versions.map { it.version })
        assertEquals("- First", changelog.versions.last().text)
    }

    @Test
    fun versionCodesGrow() {
        assertEquals(1_002_003, Version(1, 2, 3).code)
        assertTrue(Version(1, 10, 0) > Version(1, 9, 99))
        assertTrue(Version(2, 0, 0) > Version(1, 999, 999))
        assertNull(Version.parse("1.1000.0"))
        assertNull(Version.parse("1.0"))
        assertNull(Version.parse("Unreleased"))
    }

    @Test
    fun wrongHeadingsFail() {
        assertThrows(IllegalArgumentException::class.java) { Changelog.parse("## Unreleased\n\n## 1.0.0\n") }
        assertThrows(IllegalArgumentException::class.java) { Changelog.parse("## 1.0.0\n\n## 1.1.0\n") }
    }

    @Test
    fun sinceTheVersionUsedBefore() {
        val changelog = Changelog.parse(markdown)
        assertEquals(listOf(Version(1, 2, 0), Version(1, 1, 3)), changelog.since(Version(1, 0, 0), Version(1, 2, 0)).map { it.version })
        // A build of an older version than the changelog's newest shows nothing past its own
        assertEquals(listOf(Version(1, 1, 3)), changelog.since(Version(1, 0, 0), Version(1, 1, 3)).map { it.version })
        assertEquals(emptyList<Changelog.Release>(), changelog.since(Version(1, 2, 0), Version(1, 2, 0)))
    }

    @Test
    fun html() {
        val versions = Changelog.parse(markdown).versions
        assertEquals(
            "<h3>Added</h3><ul><li>A new thing, with <b>bold</b> and <i>italic</i> on two lines.</li><li><tt>{marker}</tt> &amp; &lt;b&gt;</li></ul>",
            Changelog.textHtml(versions[0].text),
        )
        assertEquals(
            "<h2>1.1.3</h2><p>Only a fix: see <a href=\"https://example.org/a?b=1&amp;c=2\">the README</a>.</p>",
            Changelog.html(listOf(versions[1])),
        )
        assertEquals("<ul><li>a</li></ul><p>b c</p>", Changelog.textHtml("- a\nb\nc"))
    }

    /** The repository's CHANGELOG.md, which the build takes the version from and the app shows */
    @Test
    fun theRepositorysChangelog() {
        val changelog = Changelog.parse(File("../CHANGELOG.md").readText())
        assertTrue(changelog.versions.isNotEmpty())
        assertTrue(changelog.versions.all { it.text.isNotBlank() })
    }
}
