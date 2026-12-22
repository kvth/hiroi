package io.github.kvth.hiroi.desktop

import java.io.File

/** Where Hiroi keeps its files on Linux, as the XDG base directories say */
object Paths {
    private val home = File(System.getProperty("user.home"))

    private fun xdg(variable: String, fallback: String) =
        File(System.getenv(variable)?.takeIf { it.startsWith("/") } ?: File(home, fallback).path, "hiroi")

    /** The settings, a JSON file per settings group ([JsonStore]) */
    val config: File get() = xdg("XDG_CONFIG_HOME", ".config")

    /** The dictionaries, the lookups and the comments */
    val data: File get() = xdg("XDG_DATA_HOME", ".local/share")

    /** Screenshots on their way, Tatoeba's sentences */
    val cache: File get() = xdg("XDG_CACHE_HOME", ".cache")

    /** The running Hiroi's socket ([Instance]) */
    val socket: File
        get() = File(System.getenv("XDG_RUNTIME_DIR")?.takeIf { File(it).isDirectory } ?: System.getProperty("java.io.tmpdir"), "hiroi-${System.getProperty("user.name")}.sock")
}
