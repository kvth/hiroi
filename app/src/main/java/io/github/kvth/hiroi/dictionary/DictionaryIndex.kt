package io.github.kvth.hiroi.dictionary

import org.json.JSONObject
import java.io.File
import java.util.zip.ZipFile

/** What a dictionary zip's index.json says it is */
class DictionaryIndex(val title: String, val revision: String) {
    companion object {
        /** That of [zip]; null if it doesn't say, which its import then complains about */
        fun of(zip: File): DictionaryIndex? = runCatching {
            ZipFile(zip).use { file ->
                val json = file.getInputStream(file.getEntry("index.json")).bufferedReader().use { it.readText() }
                JSONObject(json.removePrefix("﻿")).let { DictionaryIndex(it.getString("title"), it.optString("revision")) }
            }
        }.getOrNull()
    }
}
