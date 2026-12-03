package io.github.kvth.hiroi

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import io.github.kvth.hiroi.handwriting.HandwritingPad
import io.github.kvth.hiroi.settings.ActiveProfile
import io.github.kvth.hiroi.settings.activeProfile

/**
 * Finds a kanji you can't read by writing it: a [HandwritingPad], and under it the card of the
 * kanji (or radical) tapped among those it may be, from the kanji dictionaries, as 漢字 shows it
 * in the results. Only the kanji's card, no words written with it: those are the search's.
 */
class KanjiWritingActivity : Activity() {

    private lateinit var lookup: DictionaryLookup
    private lateinit var handwriting: HandwritingPad
    private lateinit var message: TextView

    /** The profile in use when the page was opened, for as long as it's open */
    private lateinit var profile: ActiveProfile.Use

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        profile = ActiveProfile.use(activeProfile())
        lookup = DictionaryLookup(this, { "" }, { null })
        val dp = resources.displayMetrics.density
        val pad = (16 * dp).toInt()

        handwriting = HandwritingPad(this, onCandidate = ::lookUp)
        message = TextView(this).apply {
            textSize = 16f
            setPadding(0, (8 * dp).toInt(), 0, 0)
            setText(R.string.kanji_writing_intro)
        }
        val content = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad / 2, pad, 0)
            addView(handwriting.view, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(message, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(lookup.web, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
        // The insets become the frame's padding, so the content keeps its own.
        setContentView(FrameLayout(this).apply {
            fitsSystemWindows = true
            addView(content, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
        })
        lookup.web.visibility = View.INVISIBLE
        handwriting.start()
    }

    /** Back from a kanji opened on the card (a part of it, one built with it) to the card, else as usual */
    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (!(::lookup.isInitialized && lookup.back())) @Suppress("DEPRECATION") super.onBackPressed()
    }

    override fun onResume() {
        super.onResume()
        profile.resume()
    }

    override fun onStop() {
        // Hidden: settings read meanwhile aren't this screen's
        profile.release()
        super.onStop()
    }

    override fun onDestroy() {
        lookup.close()
        profile.release()
        handwriting.close()
        super.onDestroy()
    }

    /** [character]'s card, written in the pad and tapped */
    private fun lookUp(character: String) {
        showMessage(getString(R.string.looking_up))
        lookup.lookUpKanji(character) { outcome ->
            when (outcome) {
                is Lookup.Message -> showMessage(outcome.text)
                is Lookup.Found -> {
                    message.visibility = View.GONE
                    lookup.web.visibility = View.VISIBLE
                    lookup.show(outcome)
                }
            }
        }
    }

    private fun showMessage(text: String) {
        message.text = text
        message.visibility = View.VISIBLE
        lookup.web.visibility = View.INVISIBLE
    }

    companion object {
        fun intent(context: Context): Intent = Intent(context, KanjiWritingActivity::class.java)
    }
}
