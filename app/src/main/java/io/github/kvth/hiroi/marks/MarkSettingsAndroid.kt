package io.github.kvth.hiroi.marks

import android.content.Context
import io.github.kvth.hiroi.anki.AnkiSettings
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.settings.preferences

fun MarkSettings(context: Context, profile: Int = context.activeProfile()) = MarkSettings(context.preferences("marks", profile), AnkiSettings(context, profile))
