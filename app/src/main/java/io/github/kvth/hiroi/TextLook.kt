package io.github.kvth.hiroi

/**
 * How text OCR read looks in the screenshot, so what was read can be drawn over it looking
 * alike: the colour of its [ink] (the strokes' fill) and of the [background] around it (ARGB),
 * and where each character's ink is ([glyphs], indexed as the block's characters are; null where
 * it has none), its outline included. [stroke]: how thick the fill's strokes are, in pixels
 * (bold text's are thicker). [outline]: the colour of the outline around the strokes, if they
 * have one (a subtitle's), [outlineWidth] pixels wide; [shadow] the colour of a soft shadow
 * around them instead, if they have one (a subtitle's on a video). [angle]: how far the text's rows or columns are
 * turned, in degrees clockwise (a sign photographed at a slant); each glyph's box is then as it
 * is upright, centred where its ink is. [alternatives]: what else each character may be, the
 * recognizer's next likeliest readings of it, likeliest first (indexed as [glyphs]), for
 * correcting a character it read wrong (未 for 末).
 */
data class TextLook(
    val ink: Int,
    val background: Int,
    val glyphs: List<BoxF?>,
    val stroke: Float = 0f,
    val outline: Int? = null,
    val outlineWidth: Float = 0f,
    val angle: Float = 0f,
    val shadow: Int? = null,
    val alternatives: List<List<String>> = emptyList(),
)
