package io.github.kvth.hiroi.audio

import android.content.Context
import io.github.kvth.hiroi.settings.preferences

fun AudioSettings(context: Context) = AudioSettings(context.preferences("audio"))
