package io.github.kvth.hiroi.stats

import android.content.Context
import java.io.File

@Volatile
private var instance: WordComments? = null

/** The comments written on words, in files/comments.json; all profiles share them. */
fun WordComments.Companion.get(context: Context): WordComments = instance ?: synchronized(WordComments) {
    instance ?: WordComments(File(context.applicationContext.filesDir, "comments.json")).also { instance = it }
}
