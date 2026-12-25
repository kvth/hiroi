package io.github.kvth.hiroi

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.ImageDecoder
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.util.Log
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageCapture
import androidx.camera.core.ImageCaptureException
import androidx.camera.view.CameraController
import androidx.camera.view.LifecycleCameraController
import androidx.camera.view.PreviewView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import io.github.kvth.hiroi.ocr.PaddleScreenOcr
import java.io.File
import java.util.concurrent.Executors

/**
 * The camera, as Google Lens has it: what it sees fills the screen, and a photo of it opens in the
 * overlay as a picture does ([Pictures]), cropped to what the screen showed, with its words to
 * look up (Text) or translated over it (Translate), whichever was chosen last. Pinch to zoom, tap
 * to focus, flash; 🖼 opens a picture instead. Closing the overlay comes back here for the next
 * photo. With [ACTION_PICK_PICTURE] it only picks a picture to open (the launcher shortcut).
 *
 * A plain Activity, as Hiroi's others are, that is its own [LifecycleOwner] for CameraX: started
 * while it's in front, so the camera stops behind the overlay.
 */
class CameraActivity : Activity(), LifecycleOwner {
    private val registry = LifecycleRegistry(this)
    override val lifecycle: Lifecycle get() = registry

    private lateinit var preview: PreviewView
    private lateinit var message: TextView
    private lateinit var messageButton: Button
    private lateinit var shutter: View
    private lateinit var flash: Button
    private lateinit var textMode: Button
    private lateinit var translateMode: Button
    private var controller: LifecycleCameraController? = null

    private val worker = Executors.newSingleThreadExecutor()
    private val prefs by lazy { getSharedPreferences(LookupActivity.PREFS, MODE_PRIVATE) }
    private val dp by lazy { resources.displayMetrics.density }

    /** Photos and pictures open translated (Translate), else with words to look up (Text) */
    private var translate = false

    /** A photo is being taken or opened; another waits until the overlay has it */
    private var taking = false

    /** Only a picture to pick ([ACTION_PICK_PICTURE]): gone once it's picked */
    private var pickOnly = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        registry.currentState = Lifecycle.State.CREATED
        translate = intent.getBooleanExtra(EXTRA_TRANSLATE, prefs.getBoolean(KEY_TRANSLATE, false))
        pickOnly = intent.action == ACTION_PICK_PICTURE
        // OCR loads its models (the first time) while a picture is taken or picked
        PaddleScreenOcr.prepareInBackground(this)
        if (pickOnly) {
            if (savedInstanceState == null) pickPicture()
            return
        }
        // Edge-to-edge is the default from Android 15 on, but still has to be requested on 14.
        @Suppress("DEPRECATION")
        window.setDecorFitsSystemWindows(false)
        setContentView(buildContent())
        showMode()
        when {
            !packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) -> showMessage(getString(R.string.camera_none), null) {}
            checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED -> startCamera()
            savedInstanceState == null -> requestPermissions(arrayOf(Manifest.permission.CAMERA), REQUEST_CAMERA)
            else -> askForCamera()
        }
    }

    override fun onResume() {
        super.onResume()
        // Back from the overlay: the next photo
        taking = false
        if (::shutter.isInitialized) shutter.isEnabled = true
        // The camera allowed in the phone's settings meanwhile
        if (!pickOnly && controller == null && checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED &&
            packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)
        ) startCamera()
        registry.currentState = Lifecycle.State.RESUMED
    }

    override fun onPause() {
        // The camera stops behind the overlay (which is see-through, so this one isn't stopped) and dialogs
        registry.currentState = Lifecycle.State.CREATED
        super.onPause()
    }

    override fun onDestroy() {
        registry.currentState = Lifecycle.State.DESTROYED
        worker.shutdown()
        super.onDestroy()
    }

    private fun buildContent(): View {
        preview = PreviewView(this).apply {
            scaleType = PreviewView.ScaleType.FILL_CENTER
            contentDescription = getString(R.string.camera_title)
        }
        message = TextView(this).apply {
            setTextColor(Color.WHITE)
            textSize = 16f
            gravity = Gravity.CENTER
        }
        messageButton = Button(this).apply { isAllCaps = false }
        val messageBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            val pad = (32 * dp).toInt()
            setPadding(pad, pad, pad, pad)
            addView(message, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(messageButton, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { topMargin = (16 * dp).toInt() })
            visibility = View.GONE
        }

        flash = control("") { nextFlash() }
        val top = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(control("✕") { finish() }.apply { contentDescription = getString(R.string.camera_close) })
            addView(View(this@CameraActivity), LinearLayout.LayoutParams(0, 0, 1f))
            addView(flash)
        }

        textMode = control(getString(R.string.camera_text)) { setMode(false) }
        translateMode = control(getString(R.string.camera_translate)) { setMode(true) }
        val modes = LinearLayout(this).apply {
            gravity = Gravity.CENTER
            addView(textMode)
            addView(translateMode)
        }
        val size = (72 * dp).toInt()
        shutter = View(this).apply {
            background = GradientDrawable().apply {
                shape = GradientDrawable.OVAL
                setColor(Color.WHITE)
                setStroke((4 * dp).toInt(), 0x66000000)
            }
            contentDescription = getString(R.string.camera_shutter)
            tooltipText = contentDescription
            setOnClickListener { takePhoto() }
        }
        val gallery = control("🖼") { pickPicture() }.apply {
            textSize = 26f
            contentDescription = getString(R.string.picture_title)
            tooltipText = contentDescription
        }
        val shutterRow = LinearLayout(this).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(FrameLayout(this@CameraActivity).apply { addView(gallery, FrameLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT, Gravity.CENTER)) }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
            addView(shutter, LinearLayout.LayoutParams(size, size))
            addView(View(this@CameraActivity), LinearLayout.LayoutParams(0, 0, 1f))
        }
        val bottom = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(modes, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            addView(shutterRow, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT).apply { topMargin = (8 * dp).toInt() })
        }

        return FrameLayout(this).apply {
            setBackgroundColor(Color.BLACK)
            addView(preview, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            addView(messageBox, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
            addView(top, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.TOP))
            addView(bottom, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
            // The preview goes under the system bars, as the photo does in the overlay; the buttons don't
            setOnApplyWindowInsetsListener { _, insets ->
                val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                val pad = (8 * dp).toInt()
                top.setPadding(bars.left + pad, bars.top + pad, bars.right + pad, pad)
                bottom.setPadding(bars.left + pad, pad, bars.right + pad, bars.bottom + 3 * pad)
                insets
            }
        }
    }

    /** A button over the camera's picture: white, with a shadow so it reads over anything */
    private fun control(text: String, onClick: () -> Unit) = Button(this, null, android.R.attr.borderlessButtonStyle).apply {
        this.text = text
        isAllCaps = false
        minWidth = 0
        minimumWidth = 0
        textSize = 16f
        setTextColor(Color.WHITE)
        setShadowLayer(4 * dp, 0f, 0f, Color.BLACK)
        setOnClickListener { onClick() }
    }

    private fun startCamera() {
        if (controller != null) return
        val camera = LifecycleCameraController(this).apply {
            setEnabledUseCases(CameraController.IMAGE_CAPTURE)
            imageCaptureMode = ImageCapture.CAPTURE_MODE_MINIMIZE_LATENCY
            imageCaptureFlashMode = prefs.getInt(KEY_FLASH, ImageCapture.FLASH_MODE_OFF)
        }
        // A phone (or tablet) with only a camera at the front uses that
        camera.initializationFuture.addListener({
            if (isDestroyed) return@addListener
            runCatching {
                if (!camera.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA) && camera.hasCamera(CameraSelector.DEFAULT_FRONT_CAMERA)) {
                    camera.cameraSelector = CameraSelector.DEFAULT_FRONT_CAMERA
                }
            }.onFailure { Log.w(TAG, "Couldn't choose a camera", it) }
        }, mainExecutor)
        camera.bindToLifecycle(this)
        preview.controller = camera
        controller = camera
        hideMessage()
        showFlash()
    }

    /** Takes a photo, cropped to what the preview shows, and opens it in the overlay */
    private fun takePhoto() {
        val camera = controller ?: return
        if (taking) return
        taking = true
        shutter.isEnabled = false
        // One file, over the last: the overlay keeps the picture, saved screens their own copy
        val file = File(cacheDir, PHOTO).apply { parentFile?.mkdirs() }
        camera.takePicture(ImageCapture.OutputFileOptions.Builder(file).build(), worker, object : ImageCapture.OnImageSavedCallback {
            override fun onImageSaved(output: ImageCapture.OutputFileResults) {
                runOnUiThread {
                    if (isDestroyed) return@runOnUiThread
                    Pictures.open(this@CameraActivity, ImageDecoder.createSource(file), getString(R.string.camera_title), translate, worker, onFailed = ::photoDone)
                }
            }

            override fun onError(exception: ImageCaptureException) {
                Log.w(TAG, "Couldn't take the photo", exception)
                runOnUiThread {
                    if (isDestroyed) return@runOnUiThread
                    Toast.makeText(this@CameraActivity, getString(R.string.camera_failed, exception.message ?: exception.javaClass.simpleName), Toast.LENGTH_LONG).show()
                    photoDone()
                }
            }
        })
    }

    private fun photoDone() {
        taking = false
        if (::shutter.isInitialized) shutter.isEnabled = true
    }

    private fun setMode(translate: Boolean) {
        this.translate = translate
        prefs.edit().putBoolean(KEY_TRANSLATE, translate).apply()
        showMode()
    }

    /** The mode chosen bold and bright, the other dimmed */
    private fun showMode() {
        for ((button, on) in listOf(textMode to !translate, translateMode to translate)) {
            button.alpha = if (on) 1f else 0.6f
            button.paint.isFakeBoldText = on
            button.invalidate()
        }
    }

    private fun nextFlash() {
        val camera = controller ?: return
        val next = FLASH_MODES[(FLASH_MODES.indexOf(camera.imageCaptureFlashMode) + 1) % FLASH_MODES.size]
        camera.imageCaptureFlashMode = next
        prefs.edit().putInt(KEY_FLASH, next).apply()
        showFlash()
    }

    private fun showFlash() {
        val mode = controller?.imageCaptureFlashMode ?: ImageCapture.FLASH_MODE_OFF
        flash.text = getString(when (mode) {
            ImageCapture.FLASH_MODE_AUTO -> R.string.camera_flash_auto
            ImageCapture.FLASH_MODE_ON -> R.string.camera_flash_on
            else -> R.string.camera_flash_off
        })
        flash.visibility = if (controller == null) View.INVISIBLE else View.VISIBLE
    }

    private fun showMessage(text: String, button: String?, onClick: () -> Unit) {
        message.text = text
        messageButton.text = button
        messageButton.visibility = if (button == null) View.GONE else View.VISIBLE
        messageButton.setOnClickListener { onClick() }
        (message.parent as View).visibility = View.VISIBLE
        showFlash()
    }

    private fun hideMessage() {
        (message.parent as View).visibility = View.GONE
    }

    /** Without the camera: why, and a button to allow it (asked again, else in the phone's settings) */
    private fun askForCamera() {
        val askAgain = shouldShowRequestPermissionRationale(Manifest.permission.CAMERA)
        showMessage(getString(R.string.camera_permission), getString(if (askAgain) R.string.camera_allow else R.string.camera_open_settings)) {
            if (askAgain) requestPermissions(arrayOf(Manifest.permission.CAMERA), REQUEST_CAMERA)
            else startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
        }
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode != REQUEST_CAMERA) return
        if (grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) startCamera() else askForCamera()
    }

    private fun pickPicture() {
        val pick = Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE)
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(pick, REQUEST_PICTURE)
        } catch (e: android.content.ActivityNotFoundException) {
            Toast.makeText(this, R.string.translate_picture_failed, Toast.LENGTH_LONG).show()
            if (pickOnly) finish()
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode != REQUEST_PICTURE) return
        val uri = data?.data.takeIf { resultCode == RESULT_OK }
        if (uri != null) {
            // Opened from here, the overlay comes back to the camera
            Pictures.open(this, uri, translate, worker, onOpened = { if (pickOnly) finish() }, onFailed = { if (pickOnly) finish() })
        } else if (pickOnly) {
            finish()
        }
    }

    companion object {
        private const val TAG = "HiroiCamera"
        private const val REQUEST_CAMERA = 1
        private const val REQUEST_PICTURE = 2
        private const val PHOTO = "camera/photo.jpg"

        /** Start in Translate (true) or Text (false), not what was chosen last */
        private const val EXTRA_TRANSLATE = "translate"

        /** Only pick a picture to open, without the camera (the launcher shortcut's) */
        const val ACTION_PICK_PICTURE = "io.github.kvth.hiroi.action.PICK_PICTURE"

        /** Settings, in LookupActivity's preferences: Translate chosen last, and the flash */
        private const val KEY_TRANSLATE = "camera_translate"
        private const val KEY_FLASH = "camera_flash"

        private val FLASH_MODES = listOf(ImageCapture.FLASH_MODE_OFF, ImageCapture.FLASH_MODE_AUTO, ImageCapture.FLASH_MODE_ON)

        /** The camera; in Translate if [translate], Text if false, else as chosen last */
        fun intent(context: Context, translate: Boolean? = null): Intent =
            Intent(context, CameraActivity::class.java).apply { if (translate != null) putExtra(EXTRA_TRANSLATE, translate) }

        /** A picture to pick and open, without the camera */
        fun pickIntent(context: Context): Intent = Intent(context, CameraActivity::class.java).setAction(ACTION_PICK_PICTURE)
    }
}
