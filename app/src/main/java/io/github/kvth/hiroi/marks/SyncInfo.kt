package io.github.kvth.hiroi.marks

import org.json.JSONObject

/** What the last sync of the words from Anki read (the Rust core's known-words file keeps it) */
data class SyncInfo(val notes: Int, val words: Int, val read: Int, val time: Long, val signature: String) {
    fun toJson(): JSONObject = JSONObject().put("notes", notes).put("words", words).put("read", read).put("time", time).put("signature", signature)

    companion object {
        fun fromJson(o: JSONObject) = SyncInfo(o.getInt("notes"), o.getInt("words"), o.optInt("read"), o.getLong("time"), o.getString("signature"))
    }
}
