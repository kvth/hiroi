package io.github.kvth.hiroi.settings

import android.content.Context
import io.github.kvth.hiroi.LookupActivity

fun KeepOpenSettings(context: Context, profile: Int = context.activeProfile()) = KeepOpenSettings(context.preferences(LookupActivity.PREFS, profile))
