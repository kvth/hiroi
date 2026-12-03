package io.github.kvth.hiroi.stats

import org.json.JSONObject
import java.io.File

/**
 * Comments written on words in the results, each word (its dictionary form and reading) with
 * one, shown on every lookup of it and put in a card's {comment}. Kept in a JSON file of
 * "word\treading" to the comment, written whole on each change. Read the first time it's
 * asked; safe to use from any thread.
 */
class WordComments(private val file: File) {

    private var loaded = false
    private val comments = HashMap<String, String>()

    /** [word]'s comment (read as [reading]), null if it has none */
    @Synchronized
    fun get(word: String, reading: String): String? {
        load()
        return comments[key(word, reading)]
    }

    /** Gives [word] (read as [reading]) [comment], or takes its comment away if it's blank */
    @Synchronized
    fun set(word: String, reading: String, comment: String) {
        load()
        val key = key(word, reading)
        val text = comment.trim()
        if (text.isEmpty()) comments.remove(key) else comments[key] = text
        save()
    }

    private fun key(word: String, reading: String) = "$word\t$reading"

    private fun load() {
        if (loaded) return
        loaded = true
        if (!file.exists()) return
        runCatching {
            val json = JSONObject(file.readText())
            for (key in json.keys()) json.optString(key).takeIf { it.isNotEmpty() }?.let { comments[key] = it }
        }
    }

    /** The file written next to it first, then put in its place, so a crash midway doesn't lose the others */
    private fun save() {
        runCatching {
            file.parentFile?.mkdirs()
            val temp = File(file.path + ".new")
            temp.writeText(JSONObject(comments as Map<*, *>).toString())
            if (!temp.renameTo(file)) {
                file.delete()
                temp.renameTo(file)
            }
        }
    }

    companion object
}
