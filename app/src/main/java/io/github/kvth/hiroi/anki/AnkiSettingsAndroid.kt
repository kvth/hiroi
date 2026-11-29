package io.github.kvth.hiroi.anki

import android.content.Context
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.settings.preferences

/** The Anki settings of [profile] on the phone, where Hiroi can also reach AnkiDroid directly */
fun AnkiSettings(context: Context, profile: Int = context.activeProfile()): AnkiSettings {
    val app = context.applicationContext
    return AnkiSettings(app.preferences("anki", profile)) { AnkiDroidApi(app) }
}
