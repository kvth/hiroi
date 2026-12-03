package io.github.kvth.hiroi.japanese

/**
 * Intransitive and transitive verbs that go together (上がる and 上げる, 開く and 開ける): verb-pairs.txt
 * (a resource next to this class), made by scripts/make-verb-pairs.py from Jitendex (JMdict, CC BY-SA 4.0).
 */
object VerbPairs {
    /** A verb another goes with: [transitive] says which of the two it is; [common]: both are common words */
    data class Partner(val written: String, val reading: String, val transitive: Boolean, val common: Boolean)

    private val partners: Map<String, List<Partner>> by lazy {
        val text = VerbPairs::class.java.getResourceAsStream("verb-pairs.txt")!!.bufferedReader().use { it.readText() }
        val map = HashMap<String, MutableList<Partner>>()
        for (line in text.lineSequence()) {
            if (line.isEmpty() || line.startsWith("#")) continue
            val f = line.split('\t')
            if (f.size < 4) continue
            val common = f.getOrNull(4) == "common"
            map.getOrPut(key(f[0], f[1])) { ArrayList() } += Partner(f[2], f[3], transitive = true, common)
            map.getOrPut(key(f[2], f[3])) { ArrayList() } += Partner(f[0], f[1], transitive = false, common)
        }
        map
    }

    private fun key(written: String, reading: String) = "$written\t$reading"

    /** The verbs [written] (read [reading]) goes with, the common pairs first; none if it has no pair */
    fun of(written: String, reading: String): List<Partner> =
        partners[key(written, reading.ifEmpty { written })].orEmpty().sortedByDescending { it.common }
}
