package io.github.kvth.hiroi.dictionary

import android.content.Context
import io.github.kvth.hiroi.settings.activeProfile
import io.github.kvth.hiroi.settings.preferences

fun DictionarySettings(context: Context, profile: Int = context.activeProfile()) = DictionarySettings(context.preferences("dictionaries", profile))

fun FoundUpdates(context: Context) = FoundUpdates(context.preferences("dictionary_updates"))
