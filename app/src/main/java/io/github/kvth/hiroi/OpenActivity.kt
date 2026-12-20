package io.github.kvth.hiroi

import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import io.github.kvth.hiroi.saved.HiroiWebp
import io.github.kvth.hiroi.saved.SavedScreensActivity
import java.util.concurrent.Executors

/**
 * Pictures opened with Hiroi or shared to it, without a screen of its own: a saved screen
 * (.hiroi.webp) is added to Saved screens and opened in the overlay; any other picture opens in
 * the overlay, read with OCR (and is saved once it's read, if that's on). Several are all added
 * to Saved screens, the others read with OCR.
 */
class OpenActivity : Activity() {

    private val worker = Executors.newSingleThreadExecutor()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val uris = urisOf(intent)
        when {
            uris.isEmpty() -> finish()
            uris.size > 1 -> {
                importSaved(this, uris)
                finish()
            }
            else -> worker.execute {
                val saved = isSavedScreen(this, uris.single())
                runOnUiThread {
                    if (saved) {
                        importSaved(this, uris)
                        finish()
                    } else {
                        Pictures.open(this, uris.single(), translate = false, worker, onOpened = ::finish, onFailed = ::finish)
                    }
                }
            }
        }
    }

    override fun onDestroy() {
        worker.shutdown()
        super.onDestroy()
    }

    companion object {
        /** The files [intent] opens (VIEW) or shares (SEND, SEND_MULTIPLE) */
        fun urisOf(intent: Intent): List<Uri> = when (intent.action) {
            Intent.ACTION_VIEW -> listOfNotNull(intent.data)
            Intent.ACTION_SEND -> listOfNotNull(
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
                else @Suppress("DEPRECATION") intent.getParcelableExtra(Intent.EXTRA_STREAM),
            )
            Intent.ACTION_SEND_MULTIPLE -> (
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java)
                else @Suppress("DEPRECATION") intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM)
            ).orEmpty()
            else -> emptyList()
        }

        /** Whether [uri] is a saved screen: a WebP with Hiroi's data in it. Reads its chunks' headers, so not on the main thread. */
        fun isSavedScreen(context: Context, uri: Uri): Boolean = runCatching {
            context.contentResolver.openInputStream(uri)!!.buffered().use(HiroiWebp::hasData)
        }.getOrDefault(false)

        /** [uris] imported into Saved screens, which opens to show them (the overlay on one saved screen) */
        fun importSaved(activity: Activity, uris: List<Uri>) {
            val intent = Intent(activity, SavedScreensActivity::class.java)
                .putParcelableArrayListExtra(SavedScreensActivity.EXTRA_IMPORT, ArrayList(uris))
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            // Reading them goes on in Saved screens: the access to them goes with the clip
            intent.clipData = ClipData.newRawUri(null, uris.first()).apply { uris.drop(1).forEach { addItem(ClipData.Item(it)) } }
            activity.startActivity(intent)
        }
    }
}
