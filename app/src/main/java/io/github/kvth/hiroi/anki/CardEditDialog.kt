package io.github.kvth.hiroi.anki

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.graphics.Typeface
import android.text.Editable
import android.text.InputType
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextWatcher
import android.text.style.StyleSpan
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.RadioButton
import android.widget.RadioGroup
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import android.widget.ToggleButton
import io.github.kvth.hiroi.R
import kotlin.math.max

/**
 * The dialog of a long-pressed ＋ Anki ([editing]): the card's sentence, with the word in bold, to
 * cut shorter, correct, take the whole text for, or leave off; and under More what the card format offers
 * ([CardFormat.edits]): the sentence's translation (translated as it opens, to correct), a hint,
 * the picture, tag buttons, another deck and fields. First, the word's notes in Anki: with a
 * [CardFormat.context] the note's context and those they have, and what to do about the ones the
 * card would duplicate ([notesSection]). Calls [onDone] with what was chosen.
 */
class CardEditDialog(
    private val activity: Activity,
    private val anki: AnkiSettings,
    private val editing: CardEditing,
    private val onDone: (CardEdits) -> Unit,
    /** Called when it's closed without a card */
    private val onCancelled: () -> Unit = {},
) {
    /** Whether [onDone] was called, so closing isn't cancelling */
    private var finished = false

    private val format = editing.format
    private val density = activity.resources.displayMetrics.density
    private fun dp(value: Int) = (value * density).toInt()

    /** The sentence, the word in bold: the span follows it as the text around it is changed, and is gone if it's deleted */
    private val bold = StyleSpan(Typeface.BOLD)
    private val input = EditText(activity).apply {
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE
        minLines = 2
        maxLines = 10
    }
    private var whole = false

    /** What More has, each adding its part to the card's edits */
    private val more = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
    private val parts = mutableListOf<(CardEdits) -> CardEdits>()

    /** The translation's box: what it was translated from, whether the user wrote in it, and the sentence being translated */
    private var translation: EditText? = null
    private var translatedFrom: String? = null
    private var translationWritten = false
    private var translating: String? = null
    private var dialog: AlertDialog? = null

    fun show() {
        showSentence()
        val toggle = Button(activity, null, android.R.attr.borderlessButtonStyle).apply { isAllCaps = false }
        // A dialog has only three buttons, so the card without a sentence is one under the text
        val noSentence = Button(activity, null, android.R.attr.borderlessButtonStyle).apply {
            setText(R.string.card_sentence_none)
            isAllCaps = false
        }
        val offered = buildMore()
        fun showMore(open: Boolean) {
            more.visibility = if (open) View.VISIBLE else View.GONE
            toggle.setText(if (open) R.string.card_edit_less else R.string.card_edit_more)
            if (open) translate()
        }
        toggle.visibility = if (offered) View.VISIBLE else View.GONE
        toggle.setOnClickListener {
            anki.cardEditsOpen = more.visibility != View.VISIBLE
            showMore(anki.cardEditsOpen)
        }
        val content = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(20), 0, dp(20), 0)
            notesSection()?.let(::addView)
            addView(input)
            addView(
                LinearLayout(activity).apply {
                    gravity = Gravity.CENTER_VERTICAL
                    addView(toggle)
                    addView(View(activity), LinearLayout.LayoutParams(0, 0, 1f))
                    addView(noSentence)
                },
            )
            addView(more)
        }
        val builder = AlertDialog.Builder(activity)
            .setTitle(activity.getString(R.string.card_sentence_title, editing.wordText))
            .setView(ScrollView(activity).apply { addView(content) })
            .setPositiveButton(R.string.card_sentence_add, null)
            .setNegativeButton(android.R.string.cancel, null)
        // The whole text the sentence was cut out of, and back, unless it's all of it
        val (from, to) = editing.sentence
        if (from > 0 || to < editing.text.length) builder.setNeutralButton(R.string.card_sentence_whole_text, null)
        val dialog = builder.create().also { this.dialog = it }
        dialog.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_HIDDEN or WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE)
        dialog.setOnShowListener {
            // Neither button closes the dialog by itself: the one switches the text, the other first checks the word is still there
            dialog.getButton(AlertDialog.BUTTON_NEUTRAL)?.setOnClickListener { button ->
                whole = !whole
                (button as Button).setText(if (whole) R.string.card_sentence_around_word else R.string.card_sentence_whole_text)
                showSentence()
            }
            noSentence.setOnClickListener { if (canAdd()) done(CardSentence("", 0)) }
            dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener {
                if (!canAdd()) return@setOnClickListener
                val edited = input.text
                val start = edited.getSpanStart(bold)
                val end = edited.getSpanEnd(bold)
                if (start < 0 || edited.substring(start, end) != editing.wordText) {
                    Toast.makeText(activity, activity.getString(R.string.card_sentence_needs_word, editing.wordText), Toast.LENGTH_SHORT).show()
                    return@setOnClickListener
                }
                val leading = edited.length - edited.trimStart().length
                done(CardSentence(edited.toString().trim(), start - leading))
            }
        }
        // The sentence changed: translated again, once it's been still for a moment
        val retranslate = Runnable { translate() }
        input.addTextChangedListener(afterChange {
            input.removeCallbacks(retranslate)
            if (more.visibility == View.VISIBLE) input.postDelayed(retranslate, RETRANSLATE_MS)
        })
        dialog.setOnDismissListener {
            input.removeCallbacks(retranslate)
            if (!finished) onCancelled()
        }
        showMore(offered && anki.cardEditsOpen)
        dialog.show()
    }

    private fun showSentence() {
        val (from, to) = if (whole) 0 to editing.text.length else editing.sentence
        val (wordStart, wordEnd) = editing.word
        input.setText(SpannableStringBuilder(editing.text.substring(from, to)).apply {
            setSpan(bold, wordStart - from, wordEnd - from, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        })
    }

    private fun done(sentence: CardSentence) {
        finished = true
        dialog?.dismiss()
        // The translation as it is in its box, if it's of this sentence or was written by hand; else the card translates it (none without a sentence)
        val translated = translation?.text?.toString()?.trim()
            ?.takeIf { it.isNotEmpty() && sentence.text.isNotBlank() && (translationWritten || translatedFrom == sentence.text.trim()) }
        onDone(parts.fold(CardEdits(sentence = sentence, translation = translated)) { edits, part -> part(edits) })
    }

    /**
     * The word's notes in Anki, once Anki says: with the format's context field, the context's
     * box (a context of its own makes the card a note of its own) and the contexts they have;
     * and, if the card would duplicate some of them, what to do about those: [Replace] (greyed
     * out once one is studied), [Add another] or [Overwrite], starting from what the format says.
     */
    private fun notesSection(): View? {
        val field = format.context
        if (field == null && !format.checkForDuplicates) return null
        val section = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
        if (field != null) {
            section.addView(TextView(activity).apply {
                setText(R.string.card_context_label)
                textSize = 12f
                alpha = 0.7f
            })
            contextInput = EditText(activity).apply {
                inputType = InputType.TYPE_CLASS_TEXT
                isSingleLine = true
                hint = activity.getString(R.string.card_context_hint)
                textSize = 15f
            }.also { box ->
                section.addView(box)
                box.addTextChangedListener(afterChange { showNotes() })
            }
        }
        section.addView(notesStatus)
        section.addView(duplicateRow)
        for (choice in CardEdits.Duplicate.entries) {
            duplicateRow.addView(RadioButton(activity).apply {
                id = View.generateViewId()
                tag = choice
                text = activity.getString(DUPLICATE_LABELS.getValue(choice))
                setOnClickListener { picked = choice }
            })
        }
        editing.notes { result ->
            if (dialog?.isShowing != true) return@notes
            wordNotes = result.getOrNull()
            showNotes()
        }
        parts += { edits ->
            edits.copy(context = contextInput?.text?.toString()?.let(::contextKey).orEmpty(), duplicate = picked.takeIf { duplicates().isNotEmpty() })
        }
        return section
    }

    private var contextInput: EditText? = null

    private val notesStatus = TextView(activity).apply {
        textSize = 12f
        alpha = 0.7f
        visibility = View.GONE
    }
    private val duplicateRow = RadioGroup(activity).apply {
        orientation = LinearLayout.HORIZONTAL
        visibility = View.GONE
    }

    /** The word's notes in Anki, null until Anki says (or if it couldn't) */
    private var wordNotes: List<WordNote>? = null

    /** What to do about the duplicates, as chosen in [duplicateRow] (null: not chosen) */
    private var picked: CardEdits.Duplicate? = null

    /** Those of the word's notes the card would duplicate, with the context typed */
    private fun duplicates(): List<WordNote> =
        if (!format.checkForDuplicates) emptyList() else duplicatesOf(wordNotes.orEmpty(), contextInput?.text?.toString().orEmpty())

    /** The notes' contexts and the row for the duplicates, as they are with the context typed */
    private fun showNotes() {
        val notes = wordNotes.orEmpty()
        val duplicates = duplicates()
        val typed = contextKey(contextInput?.text?.toString().orEmpty())
        notesStatus.text = when {
            notes.isEmpty() -> ""
            format.context != null -> {
                val names = notes.map { it.context }.distinct()
                    .joinToString(", ") { if (it.isEmpty()) activity.getString(R.string.card_context_none) else "“$it”" }
                activity.getString(if (notes.any { it.context == typed }) R.string.card_context_same else R.string.card_context_own, names)
            }
            else -> activity.resources.getQuantityString(R.plurals.card_duplicate_in_anki, notes.size, notes.size)
        }
        notesStatus.visibility = if (notesStatus.text.isEmpty()) View.GONE else View.VISIBLE
        duplicateRow.visibility = if (duplicates.isEmpty()) View.GONE else View.VISIBLE
        if (duplicates.isEmpty()) return
        // Replaced only while none of them is studied, as the format replaces them
        val studied = duplicates.any { it.studied }
        if (studied && picked == CardEdits.Duplicate.REPLACE) picked = null
        val shown = picked ?: format.duplicateChoice { studied }
        for (i in 0 until duplicateRow.childCount) {
            val button = duplicateRow.getChildAt(i) as RadioButton
            button.isEnabled = !(studied && button.tag == CardEdits.Duplicate.REPLACE)
        }
        val button = (0 until duplicateRow.childCount).map { duplicateRow.getChildAt(it) }.firstOrNull { it.tag == shown }
        if (button != null) duplicateRow.check(button.id) else duplicateRow.clearCheck()
    }

    /**
     * Whether the card can be made as the dialog is: not while it would duplicate a note the
     * format doesn't add another of and nothing's chosen instead (it says so).
     */
    private fun canAdd(): Boolean {
        val duplicates = duplicates()
        if (duplicates.isEmpty() || picked != null || format.duplicateChoice { duplicates.any { it.studied } } != null) return true
        Toast.makeText(activity, R.string.card_duplicate_choose, Toast.LENGTH_SHORT).show()
        return false
    }

    /** Translates the sentence into the translation's box, unless it's been translated already or written by hand */
    private fun translate() {
        val box = translation ?: return
        val sentence = input.text.toString().trim()
        if (translationWritten || sentence.isEmpty() || sentence == translatedFrom || sentence == translating) return
        translating = sentence
        box.hint = activity.getString(R.string.card_edit_translating)
        editing.translate(sentence) { result ->
            if (dialog?.isShowing != true || translating != sentence || translationWritten) return@translate
            translating = null
            result.onSuccess { text ->
                settingTranslation = true
                box.setText(text)
                settingTranslation = false
                translatedFrom = sentence
            }.onFailure { error ->
                box.hint = activity.getString(R.string.card_edit_translation_failed, error.message ?: error.javaClass.simpleName)
            }
        }
    }
    private var settingTranslation = false

    /** Fills More with what the format offers; false if it offers nothing */
    private fun buildMore(): Boolean {
        for (edit in format.edits()) {
            when (edit) {
                CardFormat.EDIT_TRANSLATION -> if (format.uses(AnkiMarkers.SENTENCE_TRANSLATION)) translationBox()
                CardFormat.EDIT_HINT -> if (format.uses(CardFormat.HINT)) hintBox()
                CardFormat.EDIT_PICTURE -> pictureChoice()
                CardFormat.EDIT_TAGS -> tagButtons()
                CardFormat.EDIT_DECK -> deckChoice()
                else -> format.fields[edit.removePrefix(CardFormat.FIELD_EDIT)]?.let { template -> fieldBox(edit.removePrefix(CardFormat.FIELD_EDIT), template) }
            }
        }
        return more.childCount > 0
    }

    private fun label(text: String) = more.addView(TextView(activity).apply {
        this.text = text
        textSize = 12f
        alpha = 0.7f
        setPadding(0, dp(8), 0, 0)
    })

    private fun textBox(hint: String) = EditText(activity).apply {
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
        maxLines = 6
        this.hint = hint
        textSize = 15f
    }.also { more.addView(it) }

    private fun translationBox() {
        label(activity.getString(R.string.card_edit_translation))
        translation = textBox("").apply {
            addTextChangedListener(afterChange { if (!settingTranslation) translationWritten = text.isNotBlank() })
        }
    }

    private fun hintBox() {
        label(activity.getString(R.string.card_edit_hint))
        val box = textBox(activity.getString(R.string.card_edit_hint_hint))
        parts += { it.copy(hint = box.text.toString().trim()) }
    }

    private fun pictureChoice() {
        label(activity.getString(R.string.card_edit_picture))
        val choices = CardEdits.Picture.entries
        val labels = activity.resources.getStringArray(R.array.card_edit_pictures)
        val spinner = Spinner(activity).apply {
            adapter = ArrayAdapter(activity, android.R.layout.simple_spinner_item, labels).apply {
                setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item)
            }
        }
        more.addView(spinner)
        parts += { it.copy(picture = choices[spinner.selectedItemPosition.coerceIn(choices.indices)]) }
    }

    private fun tagButtons() {
        label(activity.getString(R.string.card_edit_tags))
        val buttons = WrapLayout(activity).apply { spacing = dp(4) }
        // A tag that's on says so with a ✓, plainer to see than the button's line
        fun tag(name: String, on: Boolean) = ToggleButton(activity).apply {
            tag = name
            textOn = "✓ $name"
            textOff = name
            isAllCaps = false
            isChecked = on
            // Setting the texts doesn't show one, and checking it unchanged doesn't either
            text = if (on) textOn else textOff
            minWidth = 0
            minimumWidth = 0
            setPadding(dp(12), paddingTop, dp(12), paddingBottom)
        }.also { buttons.addView(it, buttons.childCount - 1) }
        buttons.addView(Button(activity).apply {
            text = "+"
            minWidth = 0
            minimumWidth = 0
            contentDescription = activity.getString(R.string.card_edit_tags_add)
            setOnClickListener {
                val box = EditText(activity).apply {
                    hint = activity.getString(R.string.card_edit_tags_add_hint)
                    inputType = InputType.TYPE_CLASS_TEXT
                    isSingleLine = true
                }
                val added = AlertDialog.Builder(activity)
                    .setTitle(R.string.card_edit_tags_add)
                    .setView(FrameLayout(activity).apply {
                        setPadding(dp(20), 0, dp(20), 0)
                        addView(box)
                    })
                    .setPositiveButton(android.R.string.ok) { _, _ ->
                        for (name in box.text.split(Regex("\\s+")).filter { it.isNotEmpty() }) {
                            buttons.tags().firstOrNull { it.tag == name }?.let { it.isChecked = true } ?: tag(name, true)
                        }
                    }
                    .setNegativeButton(android.R.string.cancel, null)
                    .create()
                added.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
                added.show()
                box.requestFocus()
            }
        })
        for (name in format.tagChoices) tag(name, false)
        more.addView(buttons)
        parts += { edits -> edits.copy(tags = buttons.tags().filter { it.isChecked }.map { it.tag as String }) }
    }

    private fun WrapLayout.tags() = (0 until childCount).mapNotNull { getChildAt(it) as? ToggleButton }

    private fun deckChoice() {
        var deck: String? = null
        val button = Button(activity, null, android.R.attr.borderlessButtonStyle).apply {
            isAllCaps = false
            gravity = Gravity.START or Gravity.CENTER_VERTICAL
            text = activity.getString(R.string.card_edit_deck, format.deck)
        }
        button.setOnClickListener {
            editing.decks { result ->
                if (dialog?.isShowing != true) return@decks
                result.onSuccess { decks ->
                    AlertDialog.Builder(activity)
                        .setTitle(R.string.anki_choose_deck)
                        .setItems(decks.toTypedArray()) { _, which ->
                            deck = decks[which].takeIf { it != format.deck }
                            button.text = activity.getString(R.string.card_edit_deck, decks[which])
                        }
                        .show()
                }.onFailure { error ->
                    Toast.makeText(activity, activity.getString(R.string.card_edit_decks_failed, error.message ?: error.javaClass.simpleName), Toast.LENGTH_LONG).show()
                }
            }
        }
        more.addView(button)
        parts += { it.copy(deck = deck) }
    }

    /** A field's own text in place of the format's: a checkbox for a field that's on or off (any text), a box for the rest */
    private fun fieldBox(name: String, template: String) {
        if (CardFormat.isFlagField(name)) {
            val on = template.isNotBlank()
            val box = CheckBox(activity).apply {
                text = name
                isChecked = on
            }
            more.addView(box)
            parts += { edits -> if (box.isChecked == on) edits else edits.copy(fields = edits.fields + (name to if (box.isChecked) "x" else "")) }
            return
        }
        label(name)
        val box = textBox(template.ifBlank { activity.getString(R.string.card_edit_field_empty) })
        parts += { edits -> box.text.toString().trim().takeIf { it.isNotEmpty() }?.let { edits.copy(fields = edits.fields + (name to it)) } ?: edits }
    }

    private fun afterChange(changed: () -> Unit) = object : TextWatcher {
        override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {}
        override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {}
        override fun afterTextChanged(s: Editable?) = changed()
    }

    private companion object {
        /** How long the sentence has to stay as it is before it's translated again */
        const val RETRANSLATE_MS = 800L

        val DUPLICATE_LABELS = mapOf(
            CardEdits.Duplicate.REPLACE to R.string.card_duplicate_replace,
            CardEdits.Duplicate.NEW to R.string.card_duplicate_new,
            CardEdits.Duplicate.OVERWRITE to R.string.card_duplicate_overwrite,
        )
    }
}

/** Lays its children out in rows, as many to a row as fit, [spacing] apart */
class WrapLayout(context: Context) : ViewGroup(context) {
    var spacing = 0

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val width = MeasureSpec.getSize(widthMeasureSpec) - paddingLeft - paddingRight
        var x = 0
        var y = 0
        var row = 0
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            if (child.visibility == GONE) continue
            measureChild(child, MeasureSpec.makeMeasureSpec(width, MeasureSpec.AT_MOST), MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED))
            if (x > 0 && x + child.measuredWidth > width) {
                y += row + spacing
                x = 0
                row = 0
            }
            x += child.measuredWidth + spacing
            row = max(row, child.measuredHeight)
        }
        setMeasuredDimension(MeasureSpec.getSize(widthMeasureSpec), resolveSize(y + row + paddingTop + paddingBottom, heightMeasureSpec))
    }

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        val width = r - l - paddingLeft - paddingRight
        var x = 0
        var y = 0
        var row = 0
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            if (child.visibility == GONE) continue
            if (x > 0 && x + child.measuredWidth > width) {
                y += row + spacing
                x = 0
                row = 0
            }
            child.layout(paddingLeft + x, paddingTop + y, paddingLeft + x + child.measuredWidth, paddingTop + y + child.measuredHeight)
            x += child.measuredWidth + spacing
            row = max(row, child.measuredHeight)
        }
    }
}
