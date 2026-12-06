package io.github.kvth.hiroi.japanese

/**
 * A form the scanned text may be an inflection of. [conditions] are [LanguageTransformer] flags
 * (0: the text as written, fits any entry); [inflections] are the names of the applied
 * transforms, starting at the dictionary form: 食べさせられた -> 食べる with
 * [causative, potential or passive, -た].
 */
data class Deinflection(val text: String, val conditions: Int, val inflections: List<String>)

/**
 * Yomitan's Japanese deinflection rules, loaded from japanese-transforms.json, and archaic verbs'
 * forms as JL takes them back: classical す verbs (死す, JMdict's "vs-c") and yodan verbs in る
 * (おじゃる, "v4r").
 */
object Deinflector {
    val transformer: LanguageTransformer by lazy {
        val json = Deinflector::class.java.getResourceAsStream("japanese-transforms.json")!!
            .bufferedReader().use { it.readText() }
        LanguageTransformer(json)
    }

    private val names by lazy { transformer.transforms.associate { it.id to it.name } }
    private val descriptions by lazy { transformer.transforms.associate { it.name to it.description } }

    /** What an inflection (by its name, as in [Deinflection.inflections]) does, as Yomitan describes it; Hiroi's own for する. */
    fun description(name: String): String? = if (name == "する") SURU_DESCRIPTION else descriptions[name]?.takeIf { it.isNotEmpty() }

    private const val SURU_DESCRIPTION = "A noun used as a verb with する (勉強 → 勉強する).\nDictionaries list these verbs under the noun."
    private val suru by lazy { transformer.conditionFlagsFromConditionType("vs") }
    private val godan by lazy { transformer.conditionFlagsFromConditionType("v5") }

    /**
     * Hiroi's own condition, beyond [LanguageTransformer]'s flags: a classical す verb's form, which
     * only an entry written with す and the rules of a する verb (Jitendex's for "vs-c") or the
     * tag vs-c takes ([accepts]).
     */
    const val CLASSICAL_SU = 1 shl 30

    /**
     * The archaic yodan verbs in る (JMdict's "v4r"), "written\treading" (written twice if in kana):
     * yodan-verbs.txt, made by scripts/make-yodan-verbs.py from Jitendex (JMdict, CC BY-SA 4.0).
     */
    private val yodanVerbs: Set<String> by lazy {
        Deinflector::class.java.getResourceAsStream("yodan-verbs.txt")!!.bufferedReader().useLines { lines ->
            lines.filter { it.isNotEmpty() && !it.startsWith("#") }.map { it.split('\t') }.map { f -> "${f[0]}\t${f.getOrElse(1) { f[0] }}" }.toSet()
        }
    }

    /** [text] itself (first) and every form it could be an inflection of, fewest steps first. */
    fun deinflect(text: String): List<Deinflection> {
        val out = mutableListOf<Deinflection>()
        for (result in transformer.transform(text)) {
            val inflections = result.trace.map { names[it.transform] ?: it.transform }
            out += Deinflection(result.text, result.conditions, inflections)
            // Not in Yomitan: dictionaries list する verbs under the noun (勉強, rules "vs"), so 勉強した
            // also gives 勉強. Single-kanji ones (愛する, 察する) have their own entries.
            val couldBeSuru = result.conditions == 0 || (result.conditions and suru) != 0
            if (couldBeSuru && result.text.endsWith("する") && result.text.length >= 4) {
                out += Deinflection(result.text.dropLast(2), suru, listOf("する") + inflections)
            }
            // Not in Yomitan, as JL: classical す verbs go as する does in what Yomitan's rules take
            // back (死せず, 死すれば, 死せよ, 死した -> 死する -> 死す). Only inflected forms: 死する as
            // written is the modern verb.
            if (inflections.isNotEmpty() && (result.conditions and suru) != 0 && result.text.endsWith("する") && result.text.length >= 3) {
                out += Deinflection(result.text.dropLast(1), CLASSICAL_SU, inflections)
            }
        }
        return out
    }

    /** Can a dictionary entry with these space-separated part-of-speech [rules] be the word [conditions] describe? */
    fun accepts(conditions: Int, rules: String): Boolean =
        LanguageTransformer.conditionsMatch(conditions, transformer.conditionFlagsFromPartsOfSpeech(rules.split(' ')))

    /**
     * [accepts], and also for archaic verbs, which Yomitan's rules leave out: a classical す verb
     * ([CLASSICAL_SU]) and a yodan verb in る, which goes as a godan verb (おじゃらぬ, おじゃった).
     * Jitendex gives the latter no rules, so they're the words of [yodanVerbs] or [tags] (an entry's
     * term and definition tags, as JMdict for Yomitan has its parts of speech) with "v4r".
     */
    fun accepts(conditions: Int, rules: String, expression: String, reading: String, tags: String): Boolean {
        if (accepts(conditions, rules)) return true
        val tagged = tags.split(' ')
        if (conditions and CLASSICAL_SU != 0) {
            return expression.endsWith("す") && ("vs" in rules.split(' ') || "vs-c" in tagged)
        }
        return conditions and godan != 0 && expression.endsWith("る") &&
            ("v4r" in tagged || "$expression\t${reading.ifEmpty { expression }}" in yodanVerbs)
    }
}
