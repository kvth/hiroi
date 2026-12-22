package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.settings.KeyValueStore
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.file.Files
import java.nio.file.StandardCopyOption

/**
 * A settings group kept in a JSON file, as SharedPreferences keeps one on Android: read once,
 * written anew (by way of a file beside it) with each [KeyValueStore.Editor.apply].
 */
class JsonStore(private val file: File) : KeyValueStore {
    private val values: MutableMap<String, Any> = runCatching { read() }.getOrElse { HashMap() }

    private fun read(): MutableMap<String, Any> {
        if (!file.isFile) return HashMap()
        val json = JSONObject(file.readText())
        return json.keySet().associateWithTo(HashMap()) { key ->
            when (val value = json.get(key)) {
                is JSONArray -> List(value.length()) { value.getString(it) }.toSet()
                else -> value
            }
        }
    }

    /** All its values, as SharedPreferences' all gives them */
    val all: Map<String, Any> get() = synchronized(this) { HashMap(values) }

    override fun getString(key: String, default: String?): String? = synchronized(this) { values[key] as? String ?: default }

    override fun getStringSet(key: String, default: Set<String>?): Set<String>? = synchronized(this) {
        @Suppress("UNCHECKED_CAST")
        (values[key] as? Set<String>) ?: default
    }

    override fun getBoolean(key: String, default: Boolean): Boolean = synchronized(this) { values[key] as? Boolean ?: default }

    override fun getInt(key: String, default: Int): Int = synchronized(this) { (values[key] as? Number)?.toInt() ?: default }

    override fun edit(): Editor = Editor()

    /** Takes [changes] in: null removes a key */
    private fun commit(changes: Map<String, Any?>, clear: Boolean): Unit = synchronized(this) {
        if (clear) values.clear()
        for ((key, value) in changes) if (value == null) values.remove(key) else values[key] = value
        val json = JSONObject()
        for ((key, value) in values) json.put(key, if (value is Set<*>) JSONArray(value.sortedBy { it.toString() }) else value)
        file.parentFile.mkdirs()
        val part = File(file.path + ".part")
        part.writeText(json.toString(1))
        Files.move(part.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE)
        Unit
    }

    inner class Editor : KeyValueStore.Editor {
        private val changes = LinkedHashMap<String, Any?>()
        private var clear = false

        override fun putString(key: String, value: String?) = also { changes[key] = value }

        override fun putStringSet(key: String, value: Set<String>?) = also { changes[key] = value?.toSet() }

        override fun putBoolean(key: String, value: Boolean) = also { changes[key] = value }

        override fun putInt(key: String, value: Int) = also { changes[key] = value }

        override fun remove(key: String) = also { changes[key] = null }

        /** Everything it had goes, before the changes are taken in */
        fun clear() = also { clear = true; changes.clear() }

        /** [values] as a settings backup has them: strings, booleans, numbers and sets of strings */
        fun putAll(values: Map<String, Any?>) = also {
            for ((key, value) in values) {
                changes[key] = when (value) {
                    is Set<*> -> value.map { it.toString() }.toSet()
                    is String, is Boolean, is Number -> value
                    else -> continue
                }
            }
        }

        override fun apply() = commit(changes, clear)
    }
}
