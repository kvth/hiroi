package io.github.kvth.hiroi.desktop

import org.freedesktop.dbus.FileDescriptor
import org.freedesktop.dbus.annotations.DBusInterfaceName
import org.freedesktop.dbus.connections.impl.DBusConnectionBuilder
import org.freedesktop.dbus.interfaces.DBusInterface
import org.freedesktop.dbus.types.UInt32
import org.freedesktop.dbus.types.Variant
import java.awt.image.BufferedImage
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.channels.Channels
import java.nio.channels.Pipe

/**
 * KWin's own screenshots (org.kde.KWin.ScreenShot2), as Spectacle takes them: KWin writes the
 * desktop's pixels into a pipe, in a tenth of the time Spectacle takes to start. KWin lets only
 * the programs whose menu entry says so (X-KDE-DBUS-Restricted-Interfaces, which
 * scripts/install-linux.sh writes for Hiroi's launcher) take one; others get an error, and
 * [ScreenGrabber] takes Spectacle then.
 */
object KWinScreenshot {
    @DBusInterfaceName("org.kde.KWin.ScreenShot2")
    interface ScreenShot2 : DBusInterface {
        @Suppress("FunctionName")
        fun CaptureWorkspace(options: Map<String, @JvmSuppressWildcards Variant<*>>, pipe: FileDescriptor): Map<String, @JvmSuppressWildcards Variant<*>>
    }

    fun capture(): BufferedImage {
        DBusConnectionBuilder.forSessionBus().build().use { bus ->
            val kwin = bus.getRemoteObject("org.kde.KWin", "/org/kde/KWin/ScreenShot2", ScreenShot2::class.java)
            val pipe = Pipe.open()
            val sink = pipe.sink()
            val source = pipe.source()
            // KWin writes after it answers: read all of it on a thread of its own, until it closes its end
            val bytes = ByteArrayOutputStream(1 shl 24)
            val reader = Thread({ Channels.newInputStream(source).use { it.copyTo(bytes, 1 shl 20) } }, "hiroi-kwin-pipe").apply { isDaemon = true; start() }
            val info = try {
                kwin.CaptureWorkspace(mapOf("include-cursor" to Variant(false), "native-resolution" to Variant(true)), FileDescriptor(fdOf(sink)))
            } finally {
                // Its copy is KWin's now; ours goes, so the pipe ends when KWin's does
                sink.close()
            }
            reader.join(10_000)
            check(!reader.isAlive) { "KWin's screenshot didn't come" }
            fun int(key: String) = (info[key]?.value as? Number)?.toInt() ?: (info[key]?.value as? UInt32)?.toInt() ?: error("KWin's screenshot has no $key")
            return image(ByteBuffer.wrap(bytes.toByteArray()), int("width"), int("height"), int("stride"), int("format"))
        }
    }

    /** The pixels as QImage lays them out, in its [format] */
    internal fun image(data: ByteBuffer, width: Int, height: Int, stride: Int, format: Int): BufferedImage {
        check(data.capacity() >= stride * height) { "KWin's screenshot is ${data.capacity()} bytes, not ${stride * height}" }
        val image = BufferedImage(width, height, BufferedImage.TYPE_INT_RGB)
        val row = IntArray(width)
        for (y in 0 until height) {
            val base = y * stride
            for (x in 0 until width) {
                val i = base + x * 4
                row[x] = when (format) {
                    // Format_RGB32, ARGB32, ARGB32_Premultiplied: 0xAARRGGBB in the machine's order (little-endian: B G R A)
                    4, 5, 6 -> ((data.get(i + 2).toInt() and 0xff) shl 16) or ((data.get(i + 1).toInt() and 0xff) shl 8) or (data.get(i).toInt() and 0xff)
                    // Format_RGBX8888, RGBA8888, RGBA8888_Premultiplied: R G B A bytes
                    16, 17, 18 -> ((data.get(i).toInt() and 0xff) shl 16) or ((data.get(i + 1).toInt() and 0xff) shl 8) or (data.get(i + 2).toInt() and 0xff)
                    else -> error("KWin's screenshot is in QImage format $format, which Hiroi doesn't read")
                }
            }
            image.setRGB(0, y, width, 1, row, 0, width)
        }
        return image
    }

    /** [sink]'s file descriptor number, which the D-Bus message passes to KWin */
    private fun fdOf(sink: Pipe.SinkChannel): Int = sink.javaClass.getMethod("getFDVal").apply { isAccessible = true }.invoke(sink) as Int
}
