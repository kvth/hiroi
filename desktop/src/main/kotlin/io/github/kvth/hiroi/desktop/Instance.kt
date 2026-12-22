package io.github.kvth.hiroi.desktop

import java.io.File
import java.net.StandardProtocolFamily
import java.net.UnixDomainSocketAddress
import java.nio.ByteBuffer
import java.nio.channels.ServerSocketChannel
import java.nio.channels.SocketChannel
import java.nio.charset.StandardCharsets

/**
 * One Hiroi at a time: the first listens on a socket in the runtime directory ([Paths.socket]),
 * and a `hiroi --capture` started after (by a desktop shortcut) hands its command to it and ends,
 * so the models stay loaded and the overlay comes up fast.
 */
object Instance {
    /** Sends [command] (a line) to the running Hiroi; false if none is running */
    fun send(command: String): Boolean {
        val socket = Paths.socket
        if (!socket.exists()) return false
        return try {
            SocketChannel.open(UnixDomainSocketAddress.of(socket.toPath())).use { channel ->
                channel.write(StandardCharsets.UTF_8.encode(command.replace('\n', ' ') + "\n"))
                channel.shutdownOutput()
                // Its answer, once it has taken the command
                channel.read(ByteBuffer.allocate(16))
            }
            true
        } catch (_: Exception) {
            false
        }
    }

    /** Listens for commands from Hirois started after this one, each handed to [onCommand] on a thread of its own */
    fun listen(onCommand: (String) -> Unit) {
        val socket: File = Paths.socket
        socket.delete()
        val server = ServerSocketChannel.open(StandardProtocolFamily.UNIX).bind(UnixDomainSocketAddress.of(socket.toPath()))
        socket.setReadable(true, true)
        socket.setWritable(true, true)
        Runtime.getRuntime().addShutdownHook(Thread { socket.delete() })
        Thread({
            while (true) {
                val channel = runCatching { server.accept() }.getOrNull() ?: break
                runCatching {
                    channel.use {
                        val bytes = java.io.ByteArrayOutputStream()
                        val buffer = ByteBuffer.allocate(4096)
                        while (channel.read(buffer) > 0) {
                            bytes.write(buffer.array(), 0, buffer.position())
                            buffer.clear()
                        }
                        val command = bytes.toString(StandardCharsets.UTF_8).trim()
                        channel.write(StandardCharsets.UTF_8.encode("ok\n"))
                        if (command.isNotEmpty()) onCommand(command)
                    }
                }.onFailure { log("A command from another Hiroi failed", it) }
            }
        }, "hiroi-instance").apply { isDaemon = true }.start()
    }
}
