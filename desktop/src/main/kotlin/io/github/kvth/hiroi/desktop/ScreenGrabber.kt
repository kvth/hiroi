package io.github.kvth.hiroi.desktop

import java.awt.GraphicsEnvironment
import java.awt.Rectangle
import java.awt.Robot
import java.awt.image.BufferedImage
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * Takes a screenshot of the whole desktop, in its pixels. Wayland lets an app see the screen only
 * through the desktop's own tools: KDE's Spectacle (which KWin lets take one without asking),
 * grim on wlroots desktops (Sway, Hyprland), GNOME's screenshot tool, or the screenshot portal
 * (which may ask each time). On X11 Java reads the screen itself.
 */
object ScreenGrabber {
    /** How a screenshot is taken; [AUTO] picks one for the desktop it runs on */
    enum class Method(val label: String) {
        AUTO("Automatic"),
        KWIN("KWin (KDE, fast; needs Hiroi installed)"),
        SPECTACLE("Spectacle (KDE)"),
        GRIM("grim (Sway, Hyprland…)"),
        GNOME("GNOME Screenshot"),
        PORTAL("Screenshot portal"),
        PORTAL_INTERACTIVE("Screenshot portal, asking each time"),
        X11("X11"),
    }

    private const val KEY = "screenshot_method"

    var method: Method
        get() = Desktop.desktop.getString(KEY, null)?.let { name -> Method.entries.firstOrNull { it.name == name } } ?: Method.AUTO
        set(value) {
            Desktop.desktop.edit().putString(KEY, value.name).apply()
        }

    /** What [AUTO] takes here */
    fun automatic(): Method {
        val session = System.getenv("XDG_SESSION_TYPE").orEmpty()
        val desktop = System.getenv("XDG_CURRENT_DESKTOP").orEmpty().uppercase()
        val wayland = session == "wayland" || System.getenv("WAYLAND_DISPLAY") != null
        return when {
            !wayland && System.getenv("DISPLAY") != null -> Method.X11
            "KDE" in desktop -> Method.KWIN
            "GNOME" in desktop -> Method.PORTAL
            onPath("grim") -> Method.GRIM
            onPath("spectacle") -> Method.SPECTACLE
            else -> Method.PORTAL
        }
    }

    /** The desktop as it is now, by [method]. Blocks; throws with what went wrong. */
    fun grab(method: Method = this.method): BufferedImage = when (if (method == Method.AUTO) automatic() else method) {
        Method.KWIN -> kwin()
        Method.SPECTACLE -> command("spectacle", "-b", "-n", "-f", "-o")
        Method.GRIM -> command("grim")
        Method.GNOME -> command("gnome-screenshot", "-f")
        Method.PORTAL -> Portal.screenshot(interactive = false)
        Method.PORTAL_INTERACTIVE -> Portal.screenshot(interactive = true)
        Method.X11 -> x11()
        Method.AUTO -> error("unreachable")
    }

    /**
     * KWin's own screenshot, if it lets Hiroi take one (it's installed, with its menu entry); else
     * Spectacle's, from then on, since KWin will keep saying no.
     */
    private fun kwin(): BufferedImage {
        if (!kwinRefused) {
            try {
                return KWinScreenshot.capture()
            } catch (e: Exception) {
                kwinRefused = true
                log("KWin's screenshot failed, taking Spectacle's from now on: ${e.message}")
            }
        }
        return command("spectacle", "-b", "-n", "-f", "-o")
    }

    @Volatile private var kwinRefused = false

    /** Runs [command] with a PNG file to write as its last argument, and reads it */
    private fun command(vararg command: String): BufferedImage {
        check(onPath(command[0])) { "${command[0]} isn't installed" }
        val folder = File(Paths.cache, "screenshots").apply { mkdirs() }
        val file = File.createTempFile("screen", ".png", folder)
        try {
            val process = ProcessBuilder(*command, file.path).redirectErrorStream(true).redirectOutput(ProcessBuilder.Redirect.DISCARD).start()
            if (!process.waitFor(20, TimeUnit.SECONDS)) {
                process.destroyForcibly()
                error("${command[0]} took too long")
            }
            check(file.length() > 0) { "${command[0]} made no screenshot (exit ${process.exitValue()})" }
            return Images.read(file)
        } finally {
            file.delete()
        }
    }

    private fun x11(): BufferedImage {
        val bounds = GraphicsEnvironment.getLocalGraphicsEnvironment().screenDevices
            .map { it.defaultConfiguration.bounds }.fold(Rectangle()) { all, b -> all.union(b) }
        return Robot().createScreenCapture(bounds)
    }

    fun onPath(program: String) = System.getenv("PATH").orEmpty().split(':').any { File(it, program).canExecute() }
}
