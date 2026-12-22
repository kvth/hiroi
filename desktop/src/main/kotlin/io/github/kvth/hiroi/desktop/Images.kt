package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.Box
import io.github.kvth.hiroi.anki.Screenshot
import io.github.kvth.hiroi.ocr.Picture
import javafx.embed.swing.SwingFXUtils
import javafx.scene.image.Image
import java.awt.image.BufferedImage
import java.io.ByteArrayOutputStream
import java.io.File
import javax.imageio.IIOImage
import javax.imageio.ImageIO
import javax.imageio.ImageWriteParam

/** Pictures between AWT (ImageIO, screenshots), JavaFX (what's shown) and core ([Picture], what OCR reads) */
object Images {
    fun read(file: File): BufferedImage = ImageIO.read(file) ?: error("${file.name} isn't a picture Hiroi can read")

    /** [image] as an RGB picture, so its pixels can be read as ints */
    fun rgb(image: BufferedImage): BufferedImage {
        if (image.type == BufferedImage.TYPE_INT_RGB || image.type == BufferedImage.TYPE_INT_ARGB) return image
        val copy = BufferedImage(image.width, image.height, BufferedImage.TYPE_INT_RGB)
        copy.createGraphics().apply { drawImage(image, 0, 0, null); dispose() }
        return copy
    }

    fun picture(image: BufferedImage): Picture {
        val rgb = rgb(image)
        return Picture(rgb.width, rgb.height, rgb.getRGB(0, 0, rgb.width, rgb.height, null, 0, rgb.width))
    }

    fun fx(image: BufferedImage): Image = SwingFXUtils.toFXImage(image, null)

    fun crop(image: BufferedImage, box: Box): BufferedImage {
        val left = box.left.coerceIn(0, image.width - 1)
        val top = box.top.coerceIn(0, image.height - 1)
        val right = box.right.coerceIn(left + 1, image.width)
        val bottom = box.bottom.coerceIn(top + 1, image.height)
        return image.getSubimage(left, top, right - left, bottom - top)
    }

    /**
     * [image] for a card ([Screenshot]): PNG, or JPEG at the quality asked. Java can't write WebP,
     * so a WebP asked for is a JPEG (lossy) or a PNG (lossless), which Anki shows the same.
     */
    fun screenshot(image: BufferedImage) = Screenshot { format, quality ->
        val out = ByteArrayOutputStream()
        if (format == "jpeg" || format == "webp") {
            val writer = ImageIO.getImageWritersByFormatName("jpeg").next()
            val params = writer.defaultWriteParam.apply {
                compressionMode = ImageWriteParam.MODE_EXPLICIT
                compressionQuality = quality.coerceIn(1, 100) / 100f
            }
            ImageIO.createImageOutputStream(out).use { stream ->
                writer.output = stream
                writer.write(null, IIOImage(withoutAlpha(image), null, null), params)
            }
            writer.dispose()
        } else {
            ImageIO.write(image, "png", out)
        }
        out.toByteArray()
    }

    /** The format a card's screenshot really is in ([screenshot]): what Anki's file is named with */
    fun screenshotFormat(format: String) = when (format) {
        "webp" -> "jpeg"
        "webp-lossless" -> "png"
        else -> format
    }

    private fun withoutAlpha(image: BufferedImage): BufferedImage =
        if (image.colorModel.hasAlpha()) BufferedImage(image.width, image.height, BufferedImage.TYPE_INT_RGB).also {
            it.createGraphics().apply { drawImage(image, 0, 0, java.awt.Color.WHITE, null); dispose() }
        } else image
}
