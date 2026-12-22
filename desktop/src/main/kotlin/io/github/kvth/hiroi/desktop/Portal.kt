package io.github.kvth.hiroi.desktop

import org.freedesktop.dbus.DBusPath
import org.freedesktop.dbus.annotations.DBusInterfaceName
import org.freedesktop.dbus.connections.impl.DBusConnectionBuilder
import org.freedesktop.dbus.interfaces.DBusInterface
import org.freedesktop.dbus.interfaces.DBusSigHandler
import org.freedesktop.dbus.messages.DBusSignal
import org.freedesktop.dbus.types.UInt32
import org.freedesktop.dbus.types.Variant
import java.awt.image.BufferedImage
import java.io.File
import java.net.URI
import java.util.UUID
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/**
 * xdg-desktop-portal's Screenshot (org.freedesktop.portal.Screenshot): the desktop takes the
 * screenshot, saves it and answers with its file, which is read and deleted. Unless
 * [screenshot]'s interactive, the desktop may still ask whether Hiroi may (KDE does).
 */
object Portal {
    @DBusInterfaceName("org.freedesktop.portal.Screenshot")
    interface Screenshot : DBusInterface {
        @Suppress("FunctionName")
        fun Screenshot(parentWindow: String, options: Map<String, @JvmSuppressWildcards Variant<*>>): DBusPath
    }

    @DBusInterfaceName("org.freedesktop.portal.Request")
    interface Request : DBusInterface {
        class Response(path: String, val response: UInt32, val results: Map<String, @JvmSuppressWildcards Variant<*>>) : DBusSignal(path, response, results)
    }

    fun screenshot(interactive: Boolean): BufferedImage {
        DBusConnectionBuilder.forSessionBus().build().use { bus ->
            val token = "hiroi" + UUID.randomUUID().toString().replace("-", "")
            // The request's object, known before the call, so its answer can't come before it's listened for
            val sender = bus.uniqueName.removePrefix(":").replace('.', '_')
            val requestPath = "/org/freedesktop/portal/desktop/request/$sender/$token"
            val answer = CompletableFuture<Request.Response>()
            val handler = DBusSigHandler<Request.Response> { signal -> if (signal.path == requestPath) answer.complete(signal) }
            bus.addSigHandler(Request.Response::class.java, handler)
            try {
                val portal = bus.getRemoteObject("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Screenshot::class.java)
                portal.Screenshot("", mapOf("handle_token" to Variant(token), "interactive" to Variant(interactive)))
                val response = try {
                    answer.get(if (interactive) 120 else 30, TimeUnit.SECONDS)
                } catch (_: TimeoutException) {
                    error("The screenshot portal didn't answer: is it waiting for you to allow it?")
                }
                check(response.response.toInt() == 0) { "The screenshot was cancelled" }
                val uri = response.results["uri"]?.value as? String ?: error("The screenshot portal gave no picture")
                val file = File(URI(uri))
                try {
                    return Images.read(file)
                } finally {
                    file.delete()
                }
            } finally {
                bus.removeSigHandler(Request.Response::class.java, handler)
            }
        }
    }
}
