package io.github.kvth.hiroi.desktop

import javafx.geometry.Insets
import javafx.geometry.Pos
import javafx.scene.Node
import javafx.scene.control.CheckBox
import javafx.scene.control.ChoiceBox
import javafx.scene.control.Label
import javafx.scene.control.Spinner
import javafx.scene.control.TextArea
import javafx.scene.control.TextField
import javafx.scene.layout.ColumnConstraints
import javafx.scene.layout.GridPane
import javafx.scene.layout.Priority
import javafx.scene.layout.VBox
import javafx.util.StringConverter

/**
 * A settings form: a label and a control a row, each control saving its setting as it changes,
 * as the phone's settings pages do.
 */
class Form {
    val grid = GridPane().apply {
        hgap = 10.0
        vgap = 8.0
        columnConstraints.addAll(ColumnConstraints().apply { minWidth = 150.0 }, ColumnConstraints().apply { hgrow = Priority.ALWAYS })
    }
    private var row = 0

    fun row(label: String, node: Node, help: String? = null): Node {
        val cell = if (help == null) node else VBox(3.0, node, Label(help).apply { isWrapText = true; styleClass += "note" })
        grid.add(Label(label).apply { alignment = Pos.TOP_LEFT; isWrapText = true; padding = Insets(4.0, 0.0, 0.0, 0.0) }, 0, row)
        grid.add(cell, 1, row)
        row++
        return node
    }

    /** A control across both columns */
    fun wide(node: Node) {
        grid.add(node, 0, row, 2, 1)
        row++
    }

    fun check(label: String, get: () -> Boolean, help: String? = null, set: (Boolean) -> Unit) = row(label, CheckBox().apply {
        isSelected = get()
        selectedProperty().addListener { _, _, on -> set(on) }
    }, help) as CheckBox

    /** A choice among [items] (value to label) */
    fun <T> choice(label: String, items: List<Pair<T, String>>, get: () -> T, help: String? = null, set: (T) -> Unit) = row(label, ChoiceBox<T>().apply {
        this.items.setAll(items.map { it.first })
        val labels = items.toMap()
        converter = object : StringConverter<T>() {
            override fun toString(value: T?) = value?.let { labels[it] ?: it.toString() }.orEmpty()
            override fun fromString(text: String?) = null
        }
        value = get()
        valueProperty().addListener { _, _, chosen -> if (chosen != null) set(chosen) }
    }, help)

    fun number(label: String, range: IntRange, get: () -> Int, help: String? = null, set: (Int) -> Unit) = row(label, Spinner<Int>(range.first, range.last, get().coerceIn(range)).apply {
        isEditable = true
        prefWidth = 110.0
        valueProperty().addListener { _, _, n -> if (n != null) set(n) }
    }, help)

    /** A line of text, saved when it's left or Enter is pressed */
    fun text(label: String, get: () -> String, prompt: String = "", help: String? = null, set: (String) -> Unit) = row(label, TextField(get()).apply {
        promptText = prompt
        maxWidth = Double.MAX_VALUE
        setOnAction { set(text) }
        focusedProperty().addListener { _, _, focused -> if (!focused) set(text) }
    }, help) as TextField

    /** Several lines, saved when it's left */
    fun area(label: String, get: () -> String, rows: Int = 6, help: String? = null, set: (String) -> Unit) = row(label, TextArea(get()).apply {
        prefRowCount = rows
        isWrapText = true
        style = "-fx-font-family: monospace;"
        focusedProperty().addListener { _, _, focused -> if (!focused) set(text) }
    }, help) as TextArea
}
