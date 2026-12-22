package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.LookupText
import org.w3c.dom.Element
import javax.xml.parsers.DocumentBuilderFactory

/**
 * The app's texts (its strings.xml, which the build copies in), so the results say what they say
 * on the phone. A [LookupText] is the string of its name in lower case.
 */
object Texts {
    private val strings: Map<String, String> by lazy {
        val stream = Texts::class.java.getResourceAsStream("strings.xml") ?: return@lazy emptyMap()
        val document = stream.use { DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(it) }
        val nodes = document.getElementsByTagName("string")
        (0 until nodes.length).associate { i ->
            val element = nodes.item(i) as Element
            element.getAttribute("name") to unescape(element.textContent)
        }
    }

    /** As Android reads a string resource: without the quotes around it, with \n, \' and \" as what they stand for */
    internal fun unescape(text: String): String {
        val trimmed = text.trim().let { if (it.length >= 2 && it.startsWith('"') && it.endsWith('"')) it.substring(1, it.length - 1) else it }
        val out = StringBuilder()
        var i = 0
        while (i < trimmed.length) {
            val c = trimmed[i]
            if (c == '\\' && i + 1 < trimmed.length) {
                when (val next = trimmed[i + 1]) {
                    'n' -> out.append('\n')
                    't' -> out.append('\t')
                    else -> out.append(next)
                }
                i += 2
            } else {
                out.append(c)
                i++
            }
        }
        return out.toString()
    }

    fun get(name: String, vararg args: Any): String {
        val text = strings[name] ?: return name
        return if (args.isEmpty()) text else runCatching { String.format(text, *args) }.getOrDefault(text)
    }

    fun get(text: LookupText, vararg args: Any) = get(text.name.lowercase(), *args)
}
