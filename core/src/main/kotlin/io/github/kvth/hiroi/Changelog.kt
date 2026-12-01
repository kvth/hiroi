package io.github.kvth.hiroi

/**
 * CHANGELOG.md, which the app shows under What's new. Each `## X.Y.Z` heading starts a version,
 * newest first; what comes before the first one (the title and how versions are numbered) is for
 * whoever reads the file, not the app. app/build.gradle.kts takes Hiroi's version from the first
 * heading in the same way.
 *
 * A version's text is a little Markdown: `### ` headings, paragraphs, `- ` items (with indented
 * lines going on with them), `**bold**`, `*italic*`, `` `code` `` and `[links](https://…)`.
 */
class Changelog(val versions: List<Release>) {
    /** A version number, major.minor.patch */
    data class Version(val major: Int, val minor: Int, val patch: Int) : Comparable<Version> {
        /** Android's version code, which has to grow from one version to the next: 1.2.3 is 1002003 */
        val code: Int get() = major * 1_000_000 + minor * 1_000 + patch

        override fun compareTo(other: Version) = code.compareTo(other.code)

        override fun toString() = "$major.$minor.$patch"

        companion object {
            private val PATTERN = Regex("""(\d+)\.(\d+)\.(\d+)""")

            /** [text] as a version, null if it isn't one or doesn't fit a version code */
            fun parse(text: String): Version? {
                val (major, minor, patch) = PATTERN.matchEntire(text.trim())?.destructured ?: return null
                return Version(major.toIntOrNull() ?: return null, minor.toIntOrNull() ?: return null, patch.toIntOrNull() ?: return null)
                    .takeIf { it.major <= 2_000 && it.minor < 1_000 && it.patch < 1_000 }
            }
        }
    }

    /** A [version] and its Markdown [text] */
    data class Release(val version: Version, val text: String)

    /** The versions after [seen], up to and including [current]: what's new since the version used before */
    fun since(seen: Version, current: Version): List<Release> = versions.filter { it.version > seen && it.version <= current }

    companion object {
        /**
         * The versions in [markdown]. A `## ` heading that isn't a version, or versions out of
         * order, fail: the build checks the same, so the app never sees that.
         */
        fun parse(markdown: String): Changelog {
            val versions = mutableListOf<Release>()
            var version: Version? = null
            val text = StringBuilder()
            fun end() {
                version?.let { versions += Release(it, text.toString().trim('\n')) }
                text.clear()
            }
            for (line in markdown.lines()) {
                if (line.startsWith("## ")) {
                    end()
                    version = requireNotNull(Version.parse(line.removePrefix("## "))) { "Not a version: $line" }
                    require(versions.isEmpty() || version < versions.last().version) { "Versions not newest first at $line" }
                } else if (version != null) {
                    text.append(line).append('\n')
                }
            }
            end()
            return Changelog(versions)
        }

        /** [releases] as HTML for Android's Html.fromHtml: each version's number as a heading, then its text */
        fun html(releases: List<Release>): String = releases.joinToString("") { "<h2>${it.version}</h2>" + textHtml(it.text) }

        /** A version's Markdown text as HTML */
        fun textHtml(markdown: String): String {
            val html = StringBuilder()
            var list = false
            val block = StringBuilder()
            var item = false
            fun endBlock() {
                if (block.isEmpty()) return
                val inline = inlineHtml(block.toString())
                html.append(if (item) "<li>$inline</li>" else "<p>$inline</p>")
                block.clear()
            }
            fun endList() {
                if (list) html.append("</ul>")
                list = false
            }
            for (line in markdown.lines()) {
                when {
                    line.isBlank() -> {
                        endBlock()
                        endList()
                    }
                    line.startsWith("### ") -> {
                        endBlock()
                        endList()
                        html.append("<h3>").append(inlineHtml(line.removePrefix("### ").trim())).append("</h3>")
                    }
                    line.startsWith("- ") -> {
                        endBlock()
                        if (!list) html.append("<ul>")
                        list = true
                        item = true
                        block.append(line.removePrefix("- ").trim())
                    }
                    else -> {
                        // An indented line goes on with the item above; any other starts a paragraph
                        if (block.isEmpty() || (item && !line.startsWith(" "))) {
                            endBlock()
                            endList()
                            item = false
                        }
                        if (block.isNotEmpty()) block.append(' ')
                        block.append(line.trim())
                    }
                }
            }
            endBlock()
            endList()
            return html.toString()
        }

        private val LINK = Regex("""\[([^\]]+)]\(([^)\s]+)\)""")
        private val BOLD = Regex("""\*\*(.+?)\*\*""")
        private val ITALIC = Regex("""\*(.+?)\*""")

        /** Markdown's inline marks in [text] as HTML; code spans are kept as they are */
        private fun inlineHtml(text: String): String = text.split('`').mapIndexed { i, part ->
            val escaped = escape(part)
            if (i % 2 == 1) "<tt>$escaped</tt>"
            else escaped
                .replace(LINK) { "<a href=\"${it.groupValues[2]}\">${it.groupValues[1]}</a>" }
                .replace(BOLD, "<b>$1</b>")
                .replace(ITALIC, "<i>$1</i>")
        }.joinToString("")

        private fun escape(text: String) = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;")
    }
}
