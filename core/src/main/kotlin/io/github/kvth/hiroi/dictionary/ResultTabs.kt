package io.github.kvth.hiroi.dictionary

import java.util.Locale

/**
 * The tabs results can be shown in: each term dictionary is in one, by the language of its
 * definitions unless it was put in another ([DictionarySettings.tabs]), and 漢字 shows the
 * words' kanji. A tab shows the same results in the same order, with only its definitions.
 */
object ResultTabs {
    const val KANJI = "漢字"

    /** Japanese definitions: a Japanese–Japanese dictionary (国語辞典) */
    const val JAPANESE = "国語"

    /**
     * The tab of a dictionary with definitions in [language] (its index.json's targetLanguage):
     * 国語 for Japanese, else the language's code (EN, DE). Without one, the language its [title]
     * names ([TITLE_LANGUAGES]: Wadoku's 和独大辞典, JMdict (German)), else [latin] tells:
     * definitions in Latin letters count as English, others as Japanese.
     */
    fun forLanguage(language: String?, latin: Boolean, title: String = ""): String {
        val code = language?.trim()?.lowercase()?.substringBefore('-')?.takeIf { it.isNotEmpty() }
            ?: title.lowercase().let { t -> TITLE_LANGUAGES.firstOrNull { (_, words) -> words.any { it in t } }?.first }
            ?: if (latin) "en" else "ja"
        return if (code == "ja") JAPANESE else code.uppercase()
    }

    /**
     * Languages a dictionary's title names, for dictionaries whose index.json doesn't say (neither
     * Wadoku's does, nor JMdict's in other languages than English): 和独 as 和英 is for English, or
     * the language's name, in English or itself
     */
    private val TITLE_LANGUAGES = listOf(
        "de" to listOf("和独", "独和", "german", "deutsch"),
        "fr" to listOf("和仏", "仏和", "french", "français"),
        "es" to listOf("和西", "西和", "spanish", "español"),
        "it" to listOf("和伊", "伊和", "italian", "italiano"),
        "pt" to listOf("和葡", "葡和", "portuguese", "português"),
        "ru" to listOf("和露", "露和", "russian", "русский"),
        "nl" to listOf("和蘭", "dutch", "nederlands"),
        "sv" to listOf("swedish", "svenska"),
        "hu" to listOf("hungarian", "magyar"),
        "sl" to listOf("slovenian", "slovene"),
    )

    /** The country whose flag stands for a language's tab: English's is the US's, Japanese's Japan's */
    private val flagCountries = mapOf(
        "ja" to "JP", "en" to "US", "de" to "DE", "fr" to "FR", "es" to "ES", "it" to "IT", "pt" to "PT", "nl" to "NL",
        "ru" to "RU", "uk" to "UA", "pl" to "PL", "cs" to "CZ", "sv" to "SE", "no" to "NO", "nb" to "NO", "da" to "DK",
        "fi" to "FI", "hu" to "HU", "el" to "GR", "tr" to "TR", "zh" to "CN", "ko" to "KR", "vi" to "VN", "th" to "TH",
        "id" to "ID", "ar" to "SA", "he" to "IL", "hi" to "IN",
    )

    /**
     * How [tab] shows: a language's tab ([forLanguage]) as a flag (🇺🇸 for EN, 🇯🇵 for 国語) with
     * the language's name for screen readers; other tabs, and languages without a flag here, as
     * their name. Null for a name.
     */
    fun flag(tab: String): Flag? {
        val language = if (tab == JAPANESE) "ja" else tab.lowercase().takeIf { tab.all { it in 'A'..'Z' } } ?: return null
        val country = flagCountries[language] ?: return null
        val emoji = country.map { String(Character.toChars(0x1F1E6 + (it - 'A'))) }.joinToString("")
        return Flag(emoji, Locale.forLanguageTag(language).getDisplayLanguage(Locale.ENGLISH))
    }

    data class Flag(val emoji: String, val language: String)

    /** [name] as a tab's name: without spaces, since a result lists its tabs separated by them; null if nothing's left */
    fun clean(name: String?): String? = name?.filterNot { it.isWhitespace() }?.takeIf { it.isNotEmpty() && it != KANJI }
}
