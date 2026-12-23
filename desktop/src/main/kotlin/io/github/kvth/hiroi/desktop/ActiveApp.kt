package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.settings.RecentApps
import org.freedesktop.dbus.annotations.DBusInterfaceName
import org.freedesktop.dbus.connections.impl.DBusConnectionBuilder
import org.freedesktop.dbus.interfaces.DBusInterface
import org.json.JSONObject
import java.io.File
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit

/**
 * The app whose window is in front, as the phone has the app the overlay is over, for the
 * profile the overlay uses ([io.github.kvth.hiroi.settings.Profiles.forApp]): its desktop file's
 * name where the desktop says it (org.kde.okular, firefox), else its window class, in lower case.
 * KDE: a KWin script that tells it over D-Bus; Sway: swaymsg; Hyprland: hyprctl; X11: xprop.
 * Null where it can't tell (GNOME on Wayland lets no app see other windows).
 */
object ActiveApp {
    /** What Hiroi's own windows are, which use the default profile */
    const val HIROI = "hiroi"

    val recent: RecentApps get() = RecentApps(Desktop.store(RecentApps.PREFS))

    fun current(): String? {
        val desktop = System.getenv("XDG_CURRENT_DESKTOP").orEmpty().uppercase()
        val wayland = System.getenv("WAYLAND_DISPLAY") != null || System.getenv("XDG_SESSION_TYPE") == "wayland"
        val found = runCatching {
            when {
                "KDE" in desktop && wayland -> kwin()
                System.getenv("SWAYSOCK") != null -> sway()
                System.getenv("HYPRLAND_INSTANCE_SIGNATURE") != null -> hyprland()
                !wayland && System.getenv("DISPLAY") != null -> x11()
                else -> null
            }
        }.onFailure { log("Can't tell which app is in front: ${it.message}") }.getOrNull()
        return found?.let(::clean)?.takeIf { it.isNotEmpty() }
    }

    /** An app's name as kept: lower case, without a desktop file's .desktop */
    internal fun clean(app: String): String = app.trim().removeSuffix(".desktop").lowercase()

    // ---- KDE ---------------------------------------------------------------------------------------

    @DBusInterfaceName("org.kde.kwin.Scripting")
    interface Scripting : DBusInterface {
        fun loadScript(path: String, name: String): Int
        fun unloadScript(name: String): Boolean
    }

    @DBusInterfaceName("org.kde.kwin.Script")
    interface Script : DBusInterface {
        fun run()
    }

    @DBusInterfaceName("io.github.kvth.hiroi.ActiveWindow")
    interface Receiver : DBusInterface {
        fun active(desktopFile: String, resourceClass: String)
    }

    /**
     * KWin's active window, as kdotool asks for it: a script loaded into KWin calls back to
     * [Receiver] on this connection with the window's desktop file and class. Plasma 6's
     * workspace.activeWindow, Plasma 5's activeClient.
     */
    private fun kwin(): String? = DBusConnectionBuilder.forSessionBus().build().use { bus ->
        val answer = CompletableFuture<String>()
        bus.exportObject("/ActiveWindow", object : Receiver {
            override fun active(desktopFile: String, resourceClass: String) {
                answer.complete(desktopFile.ifBlank { resourceClass })
            }
            override fun getObjectPath() = "/ActiveWindow"
        })
        val script = File.createTempFile("hiroi-active-window", ".js")
        try {
            script.writeText(
                """
                var w = workspace.activeWindow || workspace.activeClient;
                callDBus("${bus.uniqueName}", "/ActiveWindow", "io.github.kvth.hiroi.ActiveWindow", "active",
                    w && w.desktopFileName ? String(w.desktopFileName) : "", w && w.resourceClass ? String(w.resourceClass) : "");
                """.trimIndent(),
            )
            val name = "hiroi-active-window-${ProcessHandle.current().pid()}"
            val scripting = bus.getRemoteObject("org.kde.KWin", "/Scripting", Scripting::class.java)
            runCatching { scripting.unloadScript(name) }
            val id = scripting.loadScript(script.path, name)
            try {
                // Plasma 6's path for it, else Plasma 5's
                runCatching { bus.getRemoteObject("org.kde.KWin", "/Scripting/Script$id", Script::class.java).run() }
                    .recoverCatching { bus.getRemoteObject("org.kde.KWin", "/$id", Script::class.java).run() }
                    .getOrThrow()
                answer.get(2, TimeUnit.SECONDS)
            } finally {
                runCatching { scripting.unloadScript(name) }
            }
        } finally {
            script.delete()
        }
    }

    // ---- Sway, Hyprland, X11 -----------------------------------------------------------------------

    private fun sway(): String? {
        val tree = run("swaymsg", "-t", "get_tree", "-r") ?: return null
        return focusedInSway(JSONObject(tree))
    }

    /** The focused window in Sway's tree: its app_id (Wayland's), else its X11 class */
    internal fun focusedInSway(node: JSONObject): String? {
        if (node.optBoolean("focused") && (node.has("app_id") || node.has("window_properties"))) {
            return node.optString("app_id").takeIf { it.isNotBlank() && it != "null" }
                ?: node.optJSONObject("window_properties")?.optString("class")?.takeIf { it.isNotBlank() }
        }
        for (key in listOf("nodes", "floating_nodes")) {
            val children = node.optJSONArray(key) ?: continue
            for (i in 0 until children.length()) focusedInSway(children.getJSONObject(i))?.let { return it }
        }
        return null
    }

    private fun hyprland(): String? {
        val json = run("hyprctl", "activewindow", "-j") ?: return null
        return classInHyprland(json)
    }

    internal fun classInHyprland(json: String): String? =
        runCatching { JSONObject(json) }.getOrNull()?.let { it.optString("initialClass").ifBlank { it.optString("class") } }?.takeIf { it.isNotBlank() }

    private fun x11(): String? {
        val root = run("xprop", "-root", "_NET_ACTIVE_WINDOW") ?: return null
        val id = Regex("window id # (0x[0-9a-fA-F]+)").find(root)?.groupValues?.get(1)?.takeIf { it != "0x0" } ?: return null
        return classInXprop(run("xprop", "-id", id, "WM_CLASS") ?: return null)
    }

    /** WM_CLASS's class (its second string: Firefox in "Navigator", "firefox"… is its first) */
    internal fun classInXprop(line: String): String? {
        val names = Regex("\"([^\"]*)\"").findAll(line).map { it.groupValues[1] }.toList()
        return (names.getOrNull(1) ?: names.firstOrNull())?.takeIf { it.isNotBlank() }
    }

    private fun run(vararg command: String): String? {
        if (!ScreenGrabber.onPath(command.first())) return null
        val process = ProcessBuilder(*command).redirectError(ProcessBuilder.Redirect.DISCARD).start()
        val out = process.inputStream.bufferedReader().readText()
        if (!process.waitFor(3, TimeUnit.SECONDS)) process.destroy()
        return out.takeIf { process.exitValue() == 0 }
    }

    /** Apps to pick from for a profile: [listed] ones first, then those Hiroi was opened over lately */
    fun choices(listed: Collection<String>): List<String> = (listed.sorted() + recent.list()).distinct().filter { it != HIROI }
}
