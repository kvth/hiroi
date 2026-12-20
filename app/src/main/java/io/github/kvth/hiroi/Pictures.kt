package io.github.kvth.hiroi

import android.app.Activity
import android.content.Context
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.graphics.RectF
import android.net.Uri
import android.provider.OpenableColumns
import android.util.Log
import android.widget.Toast
import io.github.kvth.hiroi.ocr.ScreenOcr
import io.github.kvth.hiroi.saved.Snapshot
import java.util.concurrent.Executor
import kotlin.math.roundToInt

/** [bitmap], the picture bigger than fitted to the screen, drawn over [area] (in screen coordinates) */
class PictureDetail(val bitmap: Bitmap, val area: RectF)

/**
 * Pictures opened in the overlay as a screen is shown: picked, shared or photographed. Each is
 * fitted to the screen as a saved screen is ([Snapshot.fitted]): OCR reads that, and the overlay
 * shows it, with a bigger copy ([PictureDetail]) drawn while it's zoomed in.
 */
object Pictures {
    private const val TAG = "HiroiPictures"

    /** The copy for zooming in is at most this many times as big as the picture fitted to the screen */
    private const val DETAIL = 2f

    /** Nor longer than this, which any phone's GPU takes as one texture */
    private const val MAX_SIDE = 4096

    /** A copy less than this many times as big as the fitted picture isn't worth keeping */
    private const val MIN_DETAIL = 1.25f

    /**
     * [source]'s picture in the overlay, with Translate on if [translate]; [label] is what it's
     * called among the saved screens. Read on [worker], then [onOpened]; if it can't be, [activity]
     * says so, then [onFailed].
     */
    fun open(
        activity: Activity, source: ImageDecoder.Source, label: String?, translate: Boolean, worker: Executor,
        onOpened: () -> Unit = {}, onFailed: () -> Unit = {},
    ) {
        val screen = activity.windowManager.currentWindowMetrics.bounds
        Toast.makeText(activity, R.string.translate_picture_opening, Toast.LENGTH_SHORT).show()
        worker.execute {
            val loaded = runCatching { load(source, screen.width(), screen.height()) }
            activity.runOnUiThread {
                if (activity.isDestroyed) return@runOnUiThread
                loaded.fold(
                    { (snapshot, detail) ->
                        CaptureStore.showPicture(snapshot, label, detail)
                        LookupActivity.showPicture(activity, translate)
                        onOpened()
                    },
                    { error ->
                        Log.w(TAG, "Couldn't open the picture", error)
                        Toast.makeText(activity, activity.getString(R.string.translate_picture_unreadable, error.message ?: error.javaClass.simpleName), Toast.LENGTH_LONG).show()
                        onFailed()
                    },
                )
            }
        }
    }

    /** [uri]'s picture in the overlay, called by its file's name, else Picture */
    fun open(activity: Activity, uri: Uri, translate: Boolean, worker: Executor, onOpened: () -> Unit = {}, onFailed: () -> Unit = {}) {
        val label = nameOf(activity, uri) ?: activity.getString(R.string.picture_short)
        open(activity, ImageDecoder.createSource(activity.contentResolver, uri), label, translate, worker, onOpened, onFailed)
    }

    /**
     * [source]'s picture as a saved screen of it holds it, without opening the overlay: fitted to a
     * screen of [screenWidth] × [screenHeight] and read with OCR, called [label]. Takes a while.
     */
    fun readWithOcr(context: Context, source: ImageDecoder.Source, label: String?, screenWidth: Int, screenHeight: Int): Snapshot {
        val fitted = load(source, screenWidth, screenHeight).first
        val scan = ScreenOcr.scan(context, fitted.screenshot!!, emptyList(), emptyList(), check = false)
        return fitted.copy(blocks = scan.newLines, appLabel = label, ocrDone = true, lossy = true)
    }

    /** The picture fitted to a screen of [screenWidth] × [screenHeight], and a bigger copy of it if it's much bigger */
    private fun load(source: ImageDecoder.Source, screenWidth: Int, screenHeight: Int): Pair<Snapshot, PictureDetail?> {
        val picture = ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
            // Pixels OCR can read
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            val width = info.size.width
            val height = info.size.height
            val fit = minOf(screenWidth.toFloat() / width, screenHeight.toFloat() / height)
            val scale = minOf(fit * DETAIL, MAX_SIDE.toFloat() / maxOf(width, height), 1f)
            if (scale < 1f) decoder.setTargetSize((width * scale).roundToInt().coerceAtLeast(1), (height * scale).roundToInt().coerceAtLeast(1))
        }
        val pixels = if (picture.config == Bitmap.Config.ARGB_8888) picture else picture.copy(Bitmap.Config.ARGB_8888, false)
        val fitted = Snapshot(
            blocks = emptyList(), screenshot = pixels, width = pixels.width, height = pixels.height,
            source = ScreenSource(), ignored = emptyList(), sourcePackage = null, appLabel = null, assistUrl = null,
            via = CaptureStore.VIA_ACCESSIBILITY, ocrDone = false,
        ).fitted(screenWidth, screenHeight)
        // Where Snapshot.fitted put it
        val scale = minOf(screenWidth.toFloat() / pixels.width, screenHeight.toFloat() / pixels.height)
        val detail = if (scale * MIN_DETAIL > 1f) null else {
            val left = (screenWidth - pixels.width * scale) / 2
            val top = (screenHeight - pixels.height * scale) / 2
            PictureDetail(pixels, RectF(left, top, left + pixels.width * scale, top + pixels.height * scale))
        }
        return fitted to detail
    }

    /** [uri]'s file name without its extension, if its app says; not the number Android's photo picker gives instead */
    fun nameOf(context: Context, uri: Uri): String? = fileName(context, uri)?.substringBeforeLast('.')?.takeIf { name -> name.isNotBlank() && !name.all(Char::isDigit) }

    /** [uri]'s file name, if its app says */
    fun fileName(context: Context, uri: Uri): String? = runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) cursor.getString(0) else null
        }
    }.getOrNull()
}
