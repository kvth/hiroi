package io.github.kvth.hiroi

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import io.github.kvth.hiroi.settings.KanjiPageSettings

/**
 * Write a kanji, as the launcher icon's shortcut (and shortcuts pinned before) opens it: the
 * kanji page ([KanjiActivity]) on its Write tab.
 */
class KanjiWritingActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        startActivity(KanjiActivity.intent(this, KanjiPageSettings.WRITE))
        finish()
    }

    companion object {
        fun intent(context: Context): Intent = Intent(context, KanjiWritingActivity::class.java)
    }
}
