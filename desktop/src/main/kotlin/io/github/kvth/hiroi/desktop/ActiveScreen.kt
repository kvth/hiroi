package io.github.kvth.hiroi.desktop

import javafx.geometry.Rectangle2D
import org.freedesktop.dbus.annotations.DBusInterfaceName
import org.freedesktop.dbus.connections.impl.DBusConnectionBuilder
import org.freedesktop.dbus.interfaces.DBusInterface
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/**
 * Which screen the overlay goes on, with several: on KDE the one KWin has in front (its active
 * output, where the mouse or the window in use is), which Wayland doesn't tell an app otherwise.
 */
object ActiveScreen {
    @DBusInterfaceName("org.kde.KWin")
    interface KWin : DBusInterface {
        fun activeOutputName(): String
    }

    /** The outputs as kscreen-doctor has them: name to where they are on the desktop, in its coordinates */
    internal fun outputs(json: String): Map<String, Rectangle2D> {
        val list = JSONObject(json).getJSONArray("outputs")
        return (0 until list.length()).map { list.getJSONObject(it) }.filter { it.optBoolean("enabled") }.associate { o ->
            val pos = o.getJSONObject("pos")
            val size = o.getJSONObject("size")
            val scale = o.optDouble("scale", 1.0).takeIf { it > 0 } ?: 1.0
            o.getString("name") to Rectangle2D(pos.getDouble("x"), pos.getDouble("y"), size.getDouble("width") / scale, size.getDouble("height") / scale)
        }
    }

    /**
     * Which of [screens] (JavaFX's) is KWin's active output: the one with the output's middle in it,
     * each set of screens taken relative to all of them, as JavaFX's coordinates (XWayland's) may be
     * scaled from KWin's. Null if it's not KDE or it can't tell.
     */
    fun onKde(screens: List<Rectangle2D>): Rectangle2D? = runCatching {
        if (screens.size < 2 || !ScreenGrabber.onPath("kscreen-doctor")) return null
        val name = DBusConnectionBuilder.forSessionBus().build().use { bus ->
            bus.getRemoteObject("org.kde.KWin", "/KWin", KWin::class.java).activeOutputName()
        }
        val process = ProcessBuilder("kscreen-doctor", "-j").redirectError(ProcessBuilder.Redirect.DISCARD).start()
        val json = process.inputStream.bufferedReader().readText()
        process.waitFor(5, TimeUnit.SECONDS)
        val outputs = outputs(json)
        pick(outputs[name] ?: return null, outputs.values.toList(), screens)
    }.getOrNull()

    internal fun pick(active: Rectangle2D, outputs: List<Rectangle2D>, screens: List<Rectangle2D>): Rectangle2D? {
        fun union(all: List<Rectangle2D>) = all.reduce { a, b ->
            Rectangle2D(minOf(a.minX, b.minX), minOf(a.minY, b.minY), maxOf(a.maxX, b.maxX) - minOf(a.minX, b.minX), maxOf(a.maxY, b.maxY) - minOf(a.minY, b.minY))
        }
        val kde = union(outputs)
        val fx = union(screens)
        val x = fx.minX + (active.minX + active.width / 2 - kde.minX) / kde.width * fx.width
        val y = fx.minY + (active.minY + active.height / 2 - kde.minY) / kde.height * fx.height
        return screens.firstOrNull { it.contains(x, y) }
    }
}
