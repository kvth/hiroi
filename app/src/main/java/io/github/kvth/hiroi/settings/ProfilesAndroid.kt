package io.github.kvth.hiroi.settings

import android.content.Context
import io.github.kvth.hiroi.dictionary.DictionaryDb
import io.github.kvth.hiroi.dictionary.get
import io.github.kvth.hiroi.marks.KnownWords

/** Adds a profile called [name] with a copy of profile [from]'s settings, dictionaries' order and switches, and words from Anki. */
fun Profiles.Companion.copy(context: Context, from: Int, name: String): Profile {
    val profile = Profiles(context).add(name)
    for (file in SettingsBackup.FILES) {
        context.profilePreferences(file, profile.id).edit().clear().putAll(context.profilePreferences(file, from).all).commit()
    }
    DictionaryDb.get(context).copyProfile(from, profile.id)
    KnownWords.copy(context, from, profile.id)
    return profile
}

/** Removes profile [id] and its settings, unless it's the only one; returns whether it did. */
fun Profiles.Companion.remove(context: Context, id: Int): Boolean {
    if (!Profiles(context).remove(id)) return false
    clear(context, id)
    return true
}

/** Deletes profile [id]'s settings files, dictionaries' order and switches, and words from Anki. */
fun Profiles.Companion.clear(context: Context, id: Int) {
    for (name in SettingsBackup.FILES) context.deleteSharedPreferences(file(name, id))
    DictionaryDb.get(context).removeProfile(id)
    KnownWords.remove(context, id)
}
