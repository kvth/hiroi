package io.github.kvth.hiroi.marks

import io.github.kvth.hiroi.anki.AnkiBackend
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.settings.KeyValueStore
import org.json.JSONArray
import org.json.JSONObject

/**
 * A rule: an Anki search plus a colour. A word gets the colour of the first enabled rule (top to
 * bottom) that one of its notes matches. [color] is "#rrggbb".
 */
data class MarkRule(val id: String, val name: String, val query: String, val color: String, val enabled: Boolean = true) {
    fun toJson(): JSONObject = JSONObject().put("id", id).put("name", name).put("query", query).put("color", color).put("enabled", enabled)

    val argb get() = parseColor(color)

    companion object {
        fun newId() = "r" + (1..6).map { "abcdefghijklmnopqrstuvwxyz0123456789".random() }.joinToString("")

        fun isColor(c: String) = Regex("^#[0-9a-fA-F]{6}$").matches(c)

        fun parseColor(c: String): Int = if (isColor(c)) (0xFF000000 or c.drop(1).toLong(16)).toInt() else 0xFF888888.toInt()
    }
}

/**
 * Marking the words you have in Anki, like AnkiMark (github: ankimark) does on web pages, with
 * the same options. The AnkiConnect address and API key are [AnkiSettings]'.
 */
class MarkSettings(private val prefs: KeyValueStore, private val anki: AnkiSettings) {

    var enabled: Boolean
        get() = prefs.getBoolean("enabled", true)
        set(value) = prefs.edit().putBoolean("enabled", value).apply()

    /** Package names of the apps marking is off for. */
    var excludedApps: Set<String>
        get() = prefs.getStringSet("excluded_apps", null)?.toSet().orEmpty()
        set(value) = prefs.edit().putStringSet("excluded_apps", value).apply()

    /** Usually the deck; until it's set, the deck chosen for lookups. */
    var baseQuery: String
        get() = prefs.getString("base_query", null) ?: anki.deck.takeIf { it.isNotEmpty() }?.let(AnkiBackend::deckQuery).orEmpty()
        set(value) = prefs.edit().putString("base_query", value).apply()

    var rules: List<MarkRule>
        get() = prefs.getString("rules", null)?.let { runCatching { rulesFromJson(JSONArray(it)) }.getOrNull() } ?: DEFAULT_RULES
        set(value) = prefs.edit().putString("rules", JSONArray(value.map { it.toJson() }).toString()).apply()

    /** Fields holding the word; none means each note's first field. Until set, the lookup's word field. */
    var fields: List<String>
        get() = prefs.getString("fields", null)?.let { JSONArray(it).strings() } ?: listOfNotNull(anki.field.takeIf { it.isNotEmpty() })
        set(value) = prefs.edit().putString("fields", JSONArray(value).toString()).apply()

    /** JavaScript function body: note -> extra words (see FieldScript); [FORMS_SCRIPT] until set, "" for none. */
    var fieldScript: String
        get() = prefs.getString("field_script", null) ?: FORMS_SCRIPT
        set(value) = prefs.edit().putString("field_script", value).apply()

    /**
     * Furigana over the screen's text and the panel's: [FURIGANA_UNKNOWN] (the words you don't
     * have in Anki, all of them if marking can't tell), [FURIGANA_ALL] or [FURIGANA_OFF]
     */
    var furigana: String
        get() = prefs.getString("furigana", null)?.takeIf { it in FURIGANA_MODES } ?: FURIGANA_UNKNOWN
        set(value) = prefs.edit().putString("furigana", value).apply()

    /** Each word of the screen's text and the panel's with a bracket of its own under it, so where words start and end shows */
    var splitWords: Boolean
        get() = prefs.getBoolean("split_words", false)
        set(value) = prefs.edit().putBoolean("split_words", value).apply()

    /**
     * Which boxes over the screen show their marks: [ON_SCREEN_ALL], [ON_SCREEN_NOT_OCR] (not the
     * boxes OCR read, so its text drawn over the picture shows as it is) or [ON_SCREEN_TAPPED];
     * either way the box tapped shows its own, and the panel always does.
     */
    var onScreen: String
        get() = prefs.getString("on_screen", null)?.takeIf { it in ON_SCREEN_MODES } ?: ON_SCREEN_ALL
        set(value) = prefs.edit().putString("on_screen", value).apply()

    var style: String
        get() = prefs.getString("style", null)?.takeIf { it in STYLES } ?: "background"
        set(value) = prefs.edit().putString("style", value).apply()

    /** Background strength in percent */
    var opacity: Int
        get() = prefs.getInt("opacity", 35)
        set(value) = prefs.edit().putInt("opacity", value.coerceIn(10, 80)).apply()

    var conjugations: Boolean
        get() = prefs.getBoolean("conjugations", true)
        set(value) = prefs.edit().putBoolean("conjugations", value).apply()

    /** ゴミ also matches ごみ and vice versa */
    var kanaVariants: Boolean
        get() = prefs.getBoolean("kana_variants", true)
        set(value) = prefs.edit().putBoolean("kana_variants", value).apply()

    var kanaMinLen: Int
        get() = prefs.getInt("kana_min_len", 2)
        set(value) = prefs.edit().putInt("kana_min_len", value.coerceIn(1, 10)).apply()

    /** The overlay syncs when it opens and the last sync is older than this; 0 = only on demand. */
    var syncMinutes: Int
        get() = prefs.getInt("sync_minutes", 5)
        set(value) = prefs.edit().putInt("sync_minutes", value).apply()

    /**
     * Words looked up at least [lookedUpMin] times ([io.github.kvth.hiroi.stats.LookupHistory])
     * that aren't in Anki are marked too, in [lookedUpColor]: words you keep meeting, worth a card. Off by default.
     */
    var lookedUp: Boolean
        get() = prefs.getBoolean("looked_up", false)
        set(value) = prefs.edit().putBoolean("looked_up", value).apply()

    var lookedUpMin: Int
        get() = prefs.getInt("looked_up_min", 3)
        set(value) = prefs.edit().putInt("looked_up_min", value.coerceIn(LOOKED_UP_MIN)).apply()

    var lookedUpColor: String
        get() = prefs.getString("looked_up_color", null)?.takeIf(MarkRule::isColor) ?: LOOKED_UP_COLOR
        set(value) = prefs.edit().putString("looked_up_color", value).apply()

    /** The colour of each enabled rule and of the looked-up mark, by rule id */
    val markColors: Map<String, Int>
        get() = rules.filter { it.enabled }.associate { it.id to it.argb } + (LOOKED_UP to MarkRule.parseColor(lookedUpColor))

    /**
     * The results' Anki tag shows how well a word is known: its note's level by FSRS stability
     * (by interval without FSRS), and tapped, more ([NoteMemory]). The sync searches it.
     */
    var memoryLevels: Boolean
        get() = prefs.getBoolean("memory_levels", true)
        set(value) = prefs.edit().putBoolean("memory_levels", value).apply()

    /** Notes per notesInfo request */
    var notesBatch: Int
        get() = prefs.getInt("notes_batch", 100)
        set(value) = prefs.edit().putInt("notes_batch", value.coerceIn(10, 1000)).apply()

    val matcherOptions get() = WordMatcher.Options(kanaMinLen, conjugations, kanaVariants)

    fun isOffFor(app: String?) = !enabled || (app != null && app in excludedApps)

    fun setOffFor(app: String, off: Boolean) {
        excludedApps = if (off) excludedApps + app else excludedApps - app
    }

    /** What a sync depends on; when this changes, the word list is stale. */
    fun syncSignature(): String = syncSignature(baseQuery, rules, fields, fieldScript, memoryLevels)

    /** The settings as a file AnkiMark can import too (it ignores excludedApps). The address and key stay out. */
    fun export(version: String): JSONObject = JSONObject()
        .put("hiroi", version)
        .put("baseQuery", baseQuery)
        .put("rules", JSONArray(rules.map { it.toJson() }))
        .put("fields", JSONArray(fields))
        .put("fieldScript", fieldScript)
        .put("style", style)
        .put("opacity", opacity)
        .put("conjugations", conjugations)
        .put("kanaVariants", kanaVariants)
        .put("kanaMinLen", kanaMinLen)
        .put("enabled", enabled)
        .put("excludedApps", JSONArray(excludedApps.sorted()))
        .put("syncMinutes", syncMinutes)
        .put("lookedUp", lookedUp)
        .put("lookedUpMin", lookedUpMin)
        .put("lookedUpColor", lookedUpColor)
        .put("memoryLevels", memoryLevels)

    /** Applies [parsed] (from [parseImport]): replaces the settings found in the file, leaves the rest. */
    fun apply(parsed: Imported) {
        parsed.baseQuery?.let { baseQuery = it }
        parsed.rules?.let { rules = it }
        parsed.fields?.let { fields = it }
        parsed.fieldScript?.let { fieldScript = it }
        parsed.style?.let { style = it }
        parsed.opacity?.let { opacity = it }
        parsed.conjugations?.let { conjugations = it }
        parsed.kanaVariants?.let { kanaVariants = it }
        parsed.kanaMinLen?.let { kanaMinLen = it }
        parsed.enabled?.let { enabled = it }
        parsed.excludedApps?.let { excludedApps = it }
        parsed.syncMinutes?.let { syncMinutes = it }
        parsed.lookedUp?.let { lookedUp = it }
        parsed.lookedUpMin?.let { lookedUpMin = it }
        parsed.lookedUpColor?.let { lookedUpColor = it }
        parsed.memoryLevels?.let { memoryLevels = it }
    }

    data class Imported(
        val baseQuery: String? = null,
        val rules: List<MarkRule>? = null,
        val fields: List<String>? = null,
        val fieldScript: String? = null,
        val style: String? = null,
        val opacity: Int? = null,
        val conjugations: Boolean? = null,
        val kanaVariants: Boolean? = null,
        val kanaMinLen: Int? = null,
        val enabled: Boolean? = null,
        val excludedApps: Set<String>? = null,
        val syncMinutes: Int? = null,
        val lookedUp: Boolean? = null,
        val lookedUpMin: Int? = null,
        val lookedUpColor: String? = null,
        val memoryLevels: Boolean? = null,
    )

    companion object {
        const val FURIGANA_OFF = "off"
        const val FURIGANA_UNKNOWN = "unknown"
        const val FURIGANA_ALL = "all"
        val FURIGANA_MODES = listOf(FURIGANA_OFF, FURIGANA_UNKNOWN, FURIGANA_ALL)

        const val ON_SCREEN_ALL = "all"
        const val ON_SCREEN_NOT_OCR = "not_ocr"
        const val ON_SCREEN_TAPPED = "tapped"
        val ON_SCREEN_MODES = listOf(ON_SCREEN_ALL, ON_SCREEN_NOT_OCR, ON_SCREEN_TAPPED)

        val STYLES = listOf("background", "underline")
        val SYNC_MINUTES = listOf(1, 5, 15, 60, 0)

        /** The rule id of the looked-up mark ([lookedUp]), which no Anki rule can have (theirs have no spaces) */
        const val LOOKED_UP = "looked up"
        const val LOOKED_UP_COLOR = "#e93d82"
        val LOOKED_UP_MIN = 2..20

        val DEFAULT_RULES = listOf(
            MarkRule("leech", "Leech", "prop:lapses>=8", "#e5484d", enabled = false),
            MarkRule("mature", "Mature", "prop:ivl>=21", "#28c85a"),
            MarkRule("learning", "Learning", "-is:new", "#ffa600"),
            MarkRule("new", "New", "is:new", "#408cff"),
        )

        // Yomitan puts every dictionary's entry into one Glossary field; some list the word's
        // other spellings as "forms". (AnkiMark's example.) The default field script.
        const val FORMS_SCRIPT = """// Yomitan's Glossary field: add the spellings the dictionaries list as "forms".
const html = note.fields.Glossary;
if (!html) return [];
const doc = new DOMParser().parseFromString(html, "text/html");
const forms = [];
// Jitendex: <li data-sc-content="forms"> holding a list (or a table) of spellings
for (const el of doc.querySelectorAll('[data-sc-content="forms"] li, [data-sc-content="forms"] th')) {
  forms.push(el.textContent);
}
// JMdict: <li><i>(forms)</i> 刺（★） | 棘（★） | トゲ</li>
// (the cleaning drops the parentheses and splits at "|")
for (const label of doc.querySelectorAll("li > i")) {
  if (label.textContent === "(forms)") forms.push(label.parentElement.textContent);
}
return forms;
"""

        /** One-tap rules for the settings screen, as in AnkiMark. */
        val EXAMPLES = listOf(
            MarkRule("", "Leech", "prop:lapses>=8", "#e5484d"),
            MarkRule("", "Due today", "is:due", "#b45cff"),
            MarkRule("", "Forgot this week", "rated:7:1", "#ff6b3d"),
            MarkRule("", "Suspended", "is:suspended", "#9a9aa3"),
            MarkRule("", "Low recall (FSRS)", "prop:r<0.8", "#e5484d"),
            MarkRule("", "Solid (FSRS)", "prop:s>=60", "#138a5e"),
            MarkRule("", "Long-term (FSRS)", "prop:s>=365", "#0b6e8a"),
            MarkRule("", "Tagged", "tag:important", "#00b3b3"),
            MarkRule("", "Everything else", "", "#9a9aa3"),
        )

        /** Full Anki search for one rule: base filter AND rule search; null if both are empty. */
        fun ruleQuery(base: String, query: String): String? {
            val parts = listOf(base, query).map { it.trim() }.filter { it.isNotEmpty() }
            return if (parts.isEmpty()) null else parts.joinToString(" ") { "($it)" }
        }

        /** Search matching every note any rule can match. */
        fun unionQuery(base: String, rules: List<MarkRule>): String? {
            val queries = rules.mapNotNull { ruleQuery(base, it.query) }
            return if (queries.isEmpty()) null else queries.joinToString(" OR ") { "($it)" }
        }

        /** [memory] only when on: turned off, the words synced before it are as good as ever */
        fun syncSignature(base: String, rules: List<MarkRule>, fields: List<String>, fieldScript: String, memory: Boolean = false): String {
            val out = JSONArray()
                .put(base.trim())
                .put(JSONArray(rules.map { JSONArray().put(it.id).put(it.query.trim()) }))
                .put(JSONArray(fields.sorted()))
            if (fieldScript.isNotBlank()) out.put(fieldScript.trim())
            if (memory) out.put("memory")
            return out.toString()
        }

        private fun rulesFromJson(array: JSONArray) = List(array.length()) { i ->
            val r = array.getJSONObject(i)
            MarkRule(r.getString("id"), r.optString("name"), r.optString("query"), r.optString("color", "#888888"), r.optBoolean("enabled", true))
        }

        /**
         * Checks a settings file (Hiroi's or AnkiMark's export) and returns only valid settings;
         * throws if it doesn't look like one at all.
         */
        fun parseImport(text: String): Imported {
            val data = runCatching { JSONObject(text) }.getOrElse { throw IllegalArgumentException("Not a settings file (no JSON object).") }
            fun str(key: String) = data.opt(key) as? String
            fun strList(key: String) = (data.opt(key) as? JSONArray)?.takeIf { a -> (0 until a.length()).all { a.opt(it) is String } }?.strings()
            fun bool(key: String) = data.opt(key) as? Boolean
            fun int(key: String, range: IntRange) = (data.opt(key) as? Number)?.toDouble()?.takeIf { it.isFinite() }?.let { Math.round(it).toInt().coerceIn(range) }

            val rules = data.opt("rules")?.let { value ->
                require(value is JSONArray) { "\"rules\" must be a list." }
                val ids = HashSet<String>()
                List(value.length()) { i ->
                    val r = value.opt(i) as? JSONObject
                    val query = r?.opt("query") as? String ?: throw IllegalArgumentException("Rule ${i + 1} needs a \"query\" text.")
                    val id = (r.opt("id") as? String)?.takeIf { Regex("^[\\w-]+$").matches(it) && it !in ids } ?: MarkRule.newId()
                    ids += id
                    val color = r.opt("color") as? String
                    MarkRule(
                        id = id,
                        name = (r.opt("name") as? String)?.takeIf { it.isNotBlank() } ?: "Rule ${i + 1}",
                        query = query,
                        color = if (color != null && MarkRule.isColor(color)) color.lowercase() else "#888888",
                        enabled = r.opt("enabled") != false,
                    )
                }
            }
            val out = Imported(
                baseQuery = str("baseQuery"),
                rules = rules,
                fields = strList("fields"),
                fieldScript = str("fieldScript"),
                style = str("style")?.takeIf { it in STYLES },
                opacity = int("opacity", 10..80),
                conjugations = bool("conjugations"),
                kanaVariants = bool("kanaVariants"),
                kanaMinLen = int("kanaMinLen", 1..10),
                enabled = bool("enabled"),
                excludedApps = strList("excludedApps")?.map { it.trim() }?.filter { it.isNotEmpty() }?.toSet(),
                syncMinutes = (data.opt("syncMinutes") as? Number)?.toInt()?.takeIf { it in SYNC_MINUTES },
                lookedUp = bool("lookedUp"),
                lookedUpMin = int("lookedUpMin", LOOKED_UP_MIN),
                lookedUpColor = str("lookedUpColor")?.takeIf(MarkRule::isColor)?.lowercase(),
                memoryLevels = bool("memoryLevels"),
            )
            require(out != Imported()) { "No settings found in this file." }
            return out
        }

        private fun JSONArray.strings() = List(length()) { getString(it) }
    }
}
