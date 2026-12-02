package io.github.kvth.hiroi.anki

import io.github.kvth.hiroi.anki.MarkedGlossary.Mark
import io.github.kvth.hiroi.dictionary.TermEntry
import io.github.kvth.hiroi.dictionary.TermGroup
import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MarkedGlossaryTest {
    /** As Jitendex has 掛ける: one glossary item, its senses in a list after the part-of-speech tags, then its forms */
    private val jitendex = """[{"type":"structured-content","content":[
        {"tag":"ul","data":{"content":"sense-groups"},"content":[
          {"tag":"li","data":{"content":"sense-group"},"content":[
            {"tag":"span","data":{"class":"tag","content":"part-of-speech-info"},"content":"1-dan"},
            {"tag":"ol","content":[
              {"tag":"li","style":{"listStyleType":"\"①\""},"data":{"content":"sense"},"content":[
                {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"to hang up"},{"tag":"li","content":"to let hang"}]}]},
              {"tag":"li","style":{"listStyleType":"\"②\""},"data":{"content":"sense"},"content":[
                {"tag":"ul","data":{"content":"glossary"},"content":[{"tag":"li","content":"to put on"},{"tag":"li","content":"to cover"}]}]}
            ]}
          ]},
          {"tag":"li","data":{"content":"sense-group"},"content":[
            {"tag":"span","data":{"class":"tag","content":"part-of-speech-info"},"content":"suffix"},
            {"tag":"ol","content":[{"tag":"li","data":{"content":"sense"},"content":"to be partway doing"}]}
          ]}
        ]},
        {"tag":"div","data":{"content":"forms"},"content":"掛ける・懸ける"}
    ]}]"""

    private fun entry(glossary: String, dictionary: String = "Jitendex") = TermEntry("掛ける", "かける", "", "v1", 1, glossary, 1, "", dictionary)

    private val term = TermGroup(
        "掛ける", "かける", "掛ける", emptyList(),
        listOf(entry(jitendex), entry("""["to hang","to put on"]""", "JMdict")),
        emptyList(),
        more = listOf(entry("""["to multiply"]""", "Other")),
    )

    private fun glossary(marks: List<Mark>, definition: Int = 0) = MarkedGlossary.term(term, marks)!!.entries[definition].glossary

    /** The text of [glossary], its lists' items each on a line of their own */
    private fun text(glossary: String): String = buildString {
        fun walk(node: Any?) {
            when (node) {
                is String -> append(node)
                is JSONArray -> for (i in 0 until node.length()) walk(node.get(i))
                is org.json.JSONObject -> {
                    if (node.optString("tag") == "li") append('\n')
                    walk(node.opt("content"))
                }
            }
        }
        walk(JSONArray(glossary))
    }.trim()

    @Test
    fun nothingMarkedIsNothing() {
        assertNull(MarkedGlossary.term(term, emptyList()))
        assertNull(MarkedGlossary.term(term, listOf(Mark(9))))
    }

    @Test
    fun aWholeDefinitionIsKeptAsItIs() {
        val marked = MarkedGlossary.term(term, listOf(Mark(1)))!!
        assertEquals(listOf("JMdict"), marked.entries.map { it.dictionary })
        assertEquals("""["to hang","to put on"]""", marked.entries.single().glossary)
    }

    @Test
    fun aGlossaryItemIsKeptAlone() {
        assertEquals("""["to put on"]""", MarkedGlossary.term(term, listOf(Mark(1, item = 1)))!!.entries.single().glossary)
    }

    @Test
    fun aSenseKeepsItsTagsButNotTheOtherSensesNorTheForms() {
        // The list items counted in order: sense-group 0, ① 1, its glosses 2 and 3, ② 4…
        assertEquals("1-dan\n\nto put on\nto cover", text(glossary(listOf(Mark(0, item = 0, listItem = 4)))))
        // The sense keeps its own number
        val glossary = glossary(listOf(Mark(0, item = 0, listItem = 4)))
        assertTrue(glossary, "②" in glossary && "①" !in glossary)
    }

    @Test
    fun sensesOfSeveralGroupsAreKeptInOrder() {
        // ① and the suffix group's only sense (sense-group 7, its sense 8)
        assertEquals("1-dan\n\nto hang up\nto let hang\nsuffix\nto be partway doing", text(glossary(listOf(Mark(0, 0, 8), Mark(0, 0, 1)))))
    }

    @Test
    fun definitionsComeInTheResultsOrderTheFullEntrysLast() {
        val marked = MarkedGlossary.term(term, listOf(Mark(2), Mark(0, 0, 4), Mark(1)))!!
        assertEquals(listOf("Jitendex", "JMdict", "Other"), marked.entries.map { it.dictionary })
        assertEquals(emptyList<TermEntry>(), marked.more)
    }

    @Test
    fun readsTheMarksThePageSends() {
        val json = JSONArray("""[{"definition":0},{"definition":1,"item":2},{"definition":0,"item":0,"li":4},{"item":1}]""")
        assertEquals(listOf(Mark(0), Mark(1, 2), Mark(0, 0, 4)), Mark.list(json))
    }
}
