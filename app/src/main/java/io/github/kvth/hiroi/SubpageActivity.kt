package io.github.kvth.hiroi

import android.app.Activity
import android.os.Bundle
import android.view.MenuItem

/**
 * A page of its own beside the settings: ← in its title bar leaves it at once for where it was
 * opened from, where Back may first go back within the page (the search page's searches, a kanji's card).
 */
abstract class SubpageActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        actionBar?.setDisplayHomeAsUpEnabled(true)
    }

    override fun onOptionsItemSelected(item: MenuItem): Boolean {
        if (item.itemId != android.R.id.home) return super.onOptionsItemSelected(item)
        finish()
        return true
    }
}
