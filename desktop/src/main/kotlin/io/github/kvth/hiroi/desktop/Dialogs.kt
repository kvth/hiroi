package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.anki.CardEditing
import io.github.kvth.hiroi.anki.CardEdits
import io.github.kvth.hiroi.anki.CardSentence
import javafx.application.Platform
import javafx.geometry.Insets
import javafx.scene.control.Alert
import javafx.scene.control.Button
import javafx.scene.control.ButtonType
import javafx.scene.control.ComboBox
import javafx.scene.control.Dialog
import javafx.scene.control.Label
import javafx.scene.control.ListView
import javafx.scene.control.TextArea
import javafx.scene.control.TextField
import javafx.scene.layout.GridPane
import javafx.scene.layout.HBox
import javafx.scene.layout.Priority
import javafx.scene.layout.VBox
import javafx.stage.Modality
import javafx.stage.Window
import kotlin.math.abs

/** The dialogs the results ask for ([io.github.kvth.hiroi.LookupHost]), over [owner] */
class Dialogs(private val owner: () -> Window?) {
    private fun <T> Dialog<T>.owned() = apply {
        owner()?.let(::initOwner)
        initModality(Modality.WINDOW_MODAL)
    }

    fun message(text: String) {
        Alert(Alert.AlertType.INFORMATION, text, ButtonType.OK).owned().apply { headerText = null; title = "Hiroi" }.show()
    }

    fun choose(title: String, items: List<String>, onChosen: (Int) -> Unit) {
        val list = ListView<String>().apply {
            this.items.addAll(items)
            prefHeight = (items.size * 30.0 + 4).coerceAtMost(400.0)
            selectionModel.select(0)
        }
        val dialog = Dialog<Int>().owned().apply {
            this.title = title
            dialogPane.content = list
            dialogPane.buttonTypes.addAll(ButtonType.OK, ButtonType.CANCEL)
            setResultConverter { if (it == ButtonType.OK) list.selectionModel.selectedIndex else null }
        }
        list.setOnMouseClicked { if (it.clickCount == 2) { dialog.result = list.selectionModel.selectedIndex; dialog.close() } }
        dialog.showAndWait().ifPresent { if (it >= 0) onChosen(it) }
    }

    fun editText(title: String, text: String, hint: String, onDone: (String) -> Unit) {
        val area = TextArea(text).apply { promptText = hint; isWrapText = true; prefRowCount = 5; prefColumnCount = 40 }
        Dialog<String>().owned().apply {
            this.title = title
            dialogPane.content = area
            dialogPane.buttonTypes.addAll(ButtonType.OK, ButtonType.CANCEL)
            setResultConverter { if (it == ButtonType.OK) area.text else null }
            setOnShown { Platform.runLater { area.requestFocus(); area.end() } }
        }.showAndWait().ifPresent(onDone)
    }

    /**
     * What a card gets, as the app's dialog of a long-pressed ＋ Anki, in short: its sentence (the
     * one around the word, to cut shorter or correct), its translation, a hint, tags and the deck.
     */
    fun editCard(editing: CardEditing, onDone: (CardEdits) -> Unit) {
        val original = editing.text.substring(editing.sentence.first, editing.sentence.second)
        val sentence = TextArea(original).apply { isWrapText = true; prefRowCount = 3; prefColumnCount = 40 }
        val translation = TextField().apply { promptText = "Translated when the card is made" }
        val translate = Button("Translate").apply {
            setOnAction {
                isDisable = true
                editing.translate(sentence.text) { result ->
                    isDisable = false
                    result.onSuccess { translation.text = it }.onFailure { message(it.message ?: "Can't translate") }
                }
            }
        }
        val hint = TextField()
        val tags = TextField().apply { promptText = "Besides ${editing.format.tags.joinToString(" ").ifEmpty { "none" }}" }
        val deck = ComboBox<String>().apply {
            items.add(editing.format.deck)
            value = editing.format.deck
            maxWidth = Double.MAX_VALUE
        }
        editing.decks { result -> result.onSuccess { decks -> deck.items.setAll(listOf(editing.format.deck) + (decks - editing.format.deck)); deck.value = editing.format.deck } }
        val grid = GridPane().apply {
            hgap = 8.0
            vgap = 8.0
            padding = Insets(8.0)
            addRow(0, Label("Sentence"), sentence)
            addRow(1, Label("Translation"), HBox(6.0, translation, translate).also { HBox.setHgrow(translation, Priority.ALWAYS) })
            addRow(2, Label("Hint"), hint)
            addRow(3, Label("Tags"), tags)
            addRow(4, Label("Deck"), deck)
        }
        Dialog<CardEdits>().owned().apply {
            title = "Card for ${editing.wordText}"
            dialogPane.content = VBox(grid)
            dialogPane.buttonTypes.addAll(ButtonType("Add", ButtonType.OK.buttonData), ButtonType.CANCEL)
            setResultConverter { button ->
                if (button.buttonData != ButtonType.OK.buttonData) return@setResultConverter null
                val text = sentence.text.trim()
                CardEdits(
                    sentence = if (text == original.trim()) null else CardSentence(text, wordOffset(text, editing.wordText, editing.word.first - editing.sentence.first)),
                    translation = translation.text.trim().ifEmpty { null },
                    hint = hint.text.trim(),
                    tags = tags.text.split(' ', ',').map { it.trim() }.filter { it.isNotEmpty() },
                    deck = deck.value?.takeIf { it.isNotEmpty() && it != editing.format.deck },
                )
            }
        }.showAndWait().ifPresent(onDone)
    }

    /** Where [word] is in [sentence] as corrected: its place nearest [near], where it was; 0 if it's gone */
    private fun wordOffset(sentence: String, word: String, near: Int): Int {
        if (word.isEmpty()) return 0
        return generateSequence(sentence.indexOf(word).takeIf { it >= 0 }) { from -> sentence.indexOf(word, from + 1).takeIf { it >= 0 } }
            .minByOrNull { abs(it - near) } ?: 0
    }
}
