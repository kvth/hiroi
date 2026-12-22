package io.github.kvth.hiroi.desktop

import io.github.kvth.hiroi.ResultsHtml
import javafx.scene.Scene
import org.freedesktop.dbus.annotations.DBusInterfaceName
import org.freedesktop.dbus.connections.impl.DBusConnectionBuilder
import org.freedesktop.dbus.interfaces.DBusInterface
import org.freedesktop.dbus.types.Variant

/**
 * Light or dark, as the desktop prefers (the settings portal's org.freedesktop.appearance
 * color-scheme, which KDE and GNOME set) or as chosen on the Settings page: the windows' look and
 * the results' colours.
 */
object Theme {
    enum class Mode(val label: String) { SYSTEM("As the desktop"), LIGHT("Light"), DARK("Dark") }

    private const val KEY = "theme"

    var mode: Mode
        get() = Desktop.desktop.getString(KEY, null)?.let { name -> Mode.entries.firstOrNull { it.name == name } } ?: Mode.SYSTEM
        set(value) {
            Desktop.desktop.edit().putString(KEY, value.name).apply()
        }

    @DBusInterfaceName("org.freedesktop.portal.Settings")
    interface Settings : DBusInterface {
        @Suppress("FunctionName")
        fun Read(namespace: String, key: String): Variant<*>
    }

    /** Whether the desktop prefers dark: asked once, since Hiroi's windows are made again often */
    private val desktopPrefersDark: Boolean by lazy {
        runCatching {
            DBusConnectionBuilder.forSessionBus().build().use { bus ->
                val settings = bus.getRemoteObject("org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", Settings::class.java)
                var value: Any? = settings.Read("org.freedesktop.appearance", "color-scheme")
                while (value is Variant<*>) value = value.value
                // 1: prefer dark, 2: prefer light, 0: no preference
                (value as? Number)?.toInt() == 1 || (value as? org.freedesktop.dbus.types.UInt32)?.toInt() == 1
            }
        }.getOrDefault(false)
    }

    val dark: Boolean get() = when (mode) {
        Mode.DARK -> true
        Mode.LIGHT -> false
        Mode.SYSTEM -> desktopPrefersDark
    }

    /** Asks the desktop now, off the JavaFX thread, so the first window needn't wait */
    fun preload() = Thread({ desktopPrefersDark }, "hiroi-theme").apply { isDaemon = true }.start()

    /** Hiroi's stylesheets on [scene], the dark one too when it's dark */
    fun style(scene: Scene) {
        scene.stylesheets += Theme::class.java.getResource("hiroi.css")!!.toExternalForm()
        if (dark) scene.stylesheets += Theme::class.java.getResource("hiroi-dark.css")!!.toExternalForm()
    }

    /** The results page's colours, as the app's in a light or dark theme */
    fun resultColors(): ResultsHtml.Colors =
        if (dark) ResultsHtml.Colors("#E6E1E5", "#CAC4D0", "#A8C7FA", "#1F1F23") else ResultsHtml.Colors("#1C1B1F", "#5F5B66", "#3A5F9E", "#FFFFFF")
}
