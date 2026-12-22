package io.github.kvth.hiroi.desktop

import javafx.application.Application
import java.io.File
import kotlin.system.exitProcess

private const val USAGE = """Usage: hiroi [--capture | --open FILE… | --search TEXT | --quit]
  (nothing)       opens Hiroi's window
  --capture       reads the screen: bind it to a shortcut in your desktop's settings
  --open FILE…    reads pictures, or opens saved screens (.hiroi.webp)
  --search TEXT   looks TEXT up
  --quit          stops the Hiroi running in the background"""

/**
 * Hiroi's command line. A Hiroi already running takes the command ([Instance]) and this one
 * ends; else this one starts ([HiroiApp]) and keeps running for the next ones.
 */
fun main(args: Array<String>) {
    val command = when (args.firstOrNull()) {
        null -> "show"
        "--capture", "-c" -> "capture"
        "--open", "-o" -> {
            if (args.size < 2) usage()
            "open " + args.drop(1).joinToString("\t") { File(it).absolutePath }
        }
        "--search", "-s" -> "search " + args.drop(1).joinToString(" ")
        "--quit", "-q" -> "quit"
        "--help", "-h" -> { println(USAGE); return }
        else -> if (File(args[0]).isFile) "open " + args.joinToString("\t") { File(it).absolutePath } else usage()
    }
    if (Instance.send(command)) return
    if (command == "quit") return
    HiroiApp.firstCommand = command
    Application.launch(HiroiApp::class.java)
}

private fun usage(): Nothing {
    System.err.println(USAGE)
    exitProcess(2)
}
