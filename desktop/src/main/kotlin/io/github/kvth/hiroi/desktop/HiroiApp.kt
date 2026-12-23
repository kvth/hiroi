package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.ScreenJson
import io.github.kvth.hiroi.saved.HiroiWebp
import javafx.application.Application
import javafx.application.Platform
import javafx.geometry.Rectangle2D
import javafx.scene.Group
import javafx.scene.Scene
import javafx.scene.SnapshotParameters
import javafx.scene.image.Image
import javafx.scene.paint.Color
import javafx.scene.robot.Robot
import javafx.scene.shape.Rectangle
import javafx.scene.shape.SVGPath
import javafx.stage.Screen
import javafx.stage.Stage
import org.json.JSONArray
import java.io.File

/**
 * Hiroi on the desktop: its window ([MainWindow]) when asked for, and the overlays over the screen
 * ([Overlay]). It keeps running after its window is closed, listening for the next
 * `hiroi --capture` ([Instance]), until Quit.
 */
class HiroiApp : Application() {
    private var window: MainWindow? = null
    private val overlays = mutableListOf<Overlay>()
    @Volatile private var capturing = false

    /** Whether Hiroi's icon is in the tray, where it can be opened again after its window is closed */
    @Volatile var hasTray = false

    override fun start(stage: Stage) {
        Platform.setImplicitExit(false)
        app = this
        Ocr.preload()
        Theme.preload()
        // Tatoeba's sentences for the results' examples, downloaded once in the background
        Thread({ OfflineExamples.start() }, "hiroi-examples-start").apply { isDaemon = true }.start()
        Marks.syncWhenDue()
        // The tray's icon, made off the JavaFX thread (it asks the desktop over D-Bus) with the icons drawn on it
        Thread({ hasTray = Tray(this).show() }, "hiroi-tray").apply { isDaemon = true }.start()
        Instance.listen { command -> Platform.runLater { handle(command) } }
        handle(firstCommand ?: "show")
    }

    fun handle(command: String) {
        val name = command.substringBefore(' ')
        val argument = command.substringAfter(' ', "")
        when (name) {
            "show" -> showWindow()
            "capture" -> capture()
            "open" -> argument.split('\t').filter { it.isNotBlank() }.forEach { open(File(it)) }
            "search" -> showWindow().search(argument)
            "quit" -> quit()
            else -> log("Unknown command: $command")
        }
    }

    fun showWindow(): MainWindow = (window ?: MainWindow(this).also { window = it }).apply { show() }

    /** A new window in place of the one there was, after the profile in use changed */
    fun reopenWindow() {
        window = null
        showWindow()
    }

    fun quit() {
        overlays.toList().forEach { it.close() }
        Platform.exit()
        System.exit(0)
    }

    /**
     * Takes a screenshot and shows it with its text in an overlay on the screen the mouse is on.
     * An overlay already open closes first, so it isn't in the screenshot.
     */
    fun capture() {
        if (capturing) return
        capturing = true
        val wasOpen = overlays.isNotEmpty()
        overlays.toList().forEach { it.close() }
        // Which screen: KWin's in front on KDE; else where the mouse is (on X11, and on Wayland while it's over one of Hiroi's windows)
        val mouse = runCatching { Robot().mousePosition }.getOrNull()
        val screens = Screen.getScreens().map { it.bounds }
        // Hiroi's own window in front uses the default profile, whatever the desktop calls it
        val ownWindow = javafx.stage.Window.getWindows().any { it.isFocused }
        Thread({
            if (wasOpen) Thread.sleep(250)
            // The app in front, for its profile, asked while the screenshot is taken
            val app = if (ownWindow) java.util.concurrent.CompletableFuture.completedFuture(ActiveApp.HIROI)
            else java.util.concurrent.CompletableFuture.supplyAsync { ActiveApp.current() }
            val active = ActiveScreen.onKde(screens)
            val started = System.currentTimeMillis()
            val shot = runCatching { ScreenGrabber.grab() }
            log("Screenshot in ${System.currentTimeMillis() - started} ms")
            val inFront = runCatching { app.get(3, java.util.concurrent.TimeUnit.SECONDS) }.getOrNull()
            if (inFront != null && inFront != ActiveApp.HIROI) ActiveApp.recent.add(inFront)
            Platform.runLater {
                capturing = false
                shot.onSuccess { image ->
                    val desktop = screens.reduce { a, b -> Rectangle2D(minOf(a.minX, b.minX), minOf(a.minY, b.minY), maxOf(a.maxX, b.maxX) - minOf(a.minX, b.minX), maxOf(a.maxY, b.maxY) - minOf(a.minY, b.minY)) }
                    val screen = active ?: mouse?.let { m -> screens.firstOrNull { it.contains(m) } } ?: Screen.getPrimary().bounds
                    // The screenshot has the whole desktop in its pixels, which are more than JavaFX's with display scaling
                    val sx = image.width / desktop.width
                    val sy = image.height / desktop.height
                    val part = io.github.kvth.hiroi.Box(
                        ((screen.minX - desktop.minX) * sx).toInt(), ((screen.minY - desktop.minY) * sy).toInt(),
                        ((screen.maxX - desktop.minX) * sx).toInt(), ((screen.maxY - desktop.minY) * sy).toInt(),
                    )
                    val picture = if (screens.size == 1) image else Images.crop(image, part)
                    overlay(picture, screen, "Hiroi", null, inFront)
                }.onFailure {
                    log("Screenshot failed", it)
                    showWindow().error("Can't take a screenshot: ${it.message}\n\nChoose another way to take it on the Screen page.")
                }
            }
        }, "hiroi-capture").apply { isDaemon = true }.start()
    }

    /**
     * An overlay over [image] (on [screen], full screen; else in a window), with [blocks] read
     * already or none yet, using the profile of [app], the app whose window was in front
     */
    fun overlay(image: java.awt.image.BufferedImage, screen: Rectangle2D?, title: String, blocks: List<io.github.kvth.hiroi.ScreenBlock>?, app: String?) {
        overlays += Overlay(image, screen, title, blocks, app, onClosed = { overlays.remove(it) })
    }

    /** A picture read with OCR, or a saved screen with what Hiroi read on it, in a window of its own */
    fun open(file: File) {
        Thread({
            val opened = runCatching {
                val image = Images.read(file)
                val saved = runCatching { HiroiWebp.entries(file)?.get("blocks.json") }.getOrNull()
                    ?.let { ScreenJson.blocks(JSONArray(it.decodeToString())) }
                image to saved
            }
            Platform.runLater {
                opened.onSuccess { (image, blocks) ->
                    overlay(image, null, "${file.name} – Hiroi", blocks?.filterNot { it.removed }, null)
                }.onFailure {
                    log("Can't open $file", it)
                    showWindow().error("Can't open ${file.name}: ${it.message}")
                }
            }
        }, "hiroi-open").apply { isDaemon = true }.start()
    }

    companion object {
        @Volatile var firstCommand: String? = null
        lateinit var app: HiroiApp

        /** 拾 on Hiroi's blue, as the app's icon, at the sizes a window's icon is asked in */
        val icons: List<Image> by lazy { listOf(16, 32, 48, 64, 128, 256).map(::icon) }

        private fun icon(size: Int): Image {
            val path = SVGPath().apply { content = ICON_PATH; fill = Color.WHITE }
            val back = Rectangle(108.0, 108.0, Color.web("#1E3A5F")).apply { arcWidth = 28.0; arcHeight = 28.0 }
            val group = Group(back, path).apply { scaleX = size / 108.0; scaleY = size / 108.0 }
            Scene(Group(group), Color.TRANSPARENT)
            return group.snapshot(SnapshotParameters().apply { fill = Color.TRANSPARENT }, null)
        }

        /** 拾 from Noto Sans CJK JP Bold (SIL Open Font License), as the app's ic_launcher_foreground */
        const val ICON_PATH = "M35.62 29V39.05H29.19V44.96H35.62V54.59C32.91 55.28 30.41 55.81 28.34 56.23L29.93 62.4L35.62 60.86V72.3C35.62 73.04 35.3 73.31 34.61 73.31C33.92 73.31 31.74 73.31 29.66 73.2C30.41 74.85 31.21 77.35 31.42 79C35.14 79 37.64 78.79 39.45 77.83C41.21 76.93 41.74 75.33 41.74 72.3V59.21L47.48 57.56L46.74 51.82L41.74 53.1V44.96H45.84L44.35 46.02C45.52 47.4 47.01 49.8 47.7 51.45C49.4 50.28 50.99 48.89 52.54 47.4V51.71H71.1V47.09C72.7 48.68 74.4 50.12 76.05 51.29C77.01 49.32 78.39 46.98 79.66 45.38C74.03 42.14 68.34 35.38 64.56 29.05H58.55C56.31 33.79 51.79 39.96 46.85 44.11V39.05H41.74V29ZM61.79 35.54C63.76 38.79 66.74 42.67 70.09 46.07H53.87C57.16 42.67 59.93 38.84 61.79 35.54ZM49.29 57.03V78.95H55.41V77.03H68.34V78.79H74.77V57.03ZM55.41 71.23V62.83H68.34V71.23Z"
    }
}
