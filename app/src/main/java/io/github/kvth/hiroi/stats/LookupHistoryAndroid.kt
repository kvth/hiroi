package io.github.kvth.hiroi.stats

import android.content.Context
import java.io.File

@Volatile
private var instance: LookupHistory? = null

/** The words looked up and the cards added on the phone, in files/lookups.tsv; all profiles share it. */
fun LookupHistory.Companion.get(context: Context): LookupHistory = instance ?: synchronized(LookupHistory) {
    instance ?: LookupHistory(File(context.applicationContext.filesDir, "lookups.tsv")).also { instance = it }
}
