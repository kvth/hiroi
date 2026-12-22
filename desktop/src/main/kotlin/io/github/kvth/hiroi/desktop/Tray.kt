package io.github.kvth.hiroi.desktop

import javafx.application.Platform
import javafx.embed.swing.SwingFXUtils
import javafx.scene.image.Image
import org.freedesktop.dbus.Struct
import org.freedesktop.dbus.Tuple
import org.freedesktop.dbus.annotations.DBusInterfaceName
import org.freedesktop.dbus.annotations.Position
import org.freedesktop.dbus.connections.impl.DBusConnection
import org.freedesktop.dbus.connections.impl.DBusConnectionBuilder
import org.freedesktop.dbus.interfaces.DBusInterface
import org.freedesktop.dbus.interfaces.Properties
import org.freedesktop.dbus.types.UInt32
import org.freedesktop.dbus.types.Variant
import java.awt.MenuItem
import java.awt.PopupMenu
import java.awt.SystemTray
import java.awt.TrayIcon

/**
 * Hiroi's icon in the system tray while it runs in the background: a click opens its window, its
 * menu reads the screen, opens a picture or quits. On KDE (and other desktops with a
 * StatusNotifierItem host) it's a StatusNotifierItem over D-Bus with a com.canonical.dbusmenu
 * menu, so it's crisp and themed; elsewhere Java's own tray icon, if there's a tray at all.
 */
class Tray(private val app: HiroiApp) {
    private var bus: DBusConnection? = null

    /** What the menu has: its D-Bus id, its label (null for a line between) and what it does */
    private class Item(val id: Int, val label: String?, val action: () -> Unit = {})

    private val items = listOf(
        Item(1, "Read the screen") { app.capture() },
        Item(2, "Open Hiroi") { app.showWindow() },
        Item(3, "Open a picture…") { app.showWindow().openPicture() },
        Item(4, null),
        Item(5, "Quit") { app.quit() },
    )

    /** Shows the icon; false if there's no tray to show it in */
    fun show(): Boolean = runCatching { statusNotifierItem() }.onFailure { log("No StatusNotifierItem host: ${it.message}", it.takeIf { System.getenv("HIROI_DEBUG") != null }) }.isSuccess || awtTray()

    // ---- StatusNotifierItem ------------------------------------------------------------------------

    @DBusInterfaceName("org.kde.StatusNotifierWatcher")
    interface Watcher : DBusInterface {
        @Suppress("FunctionName")
        fun RegisterStatusNotifierItem(service: String)
    }

    @DBusInterfaceName("org.kde.StatusNotifierItem")
    interface StatusNotifierItem : DBusInterface {
        @Suppress("FunctionName") fun Activate(x: Int, y: Int)
        @Suppress("FunctionName") fun SecondaryActivate(x: Int, y: Int)
        @Suppress("FunctionName") fun ContextMenu(x: Int, y: Int)
        @Suppress("FunctionName") fun Scroll(delta: Int, orientation: String)
    }

    @DBusInterfaceName("com.canonical.dbusmenu")
    interface DBusMenu : DBusInterface {
        @Suppress("FunctionName") fun GetLayout(parentId: Int, recursionDepth: Int, propertyNames: List<String>): Reply<UInt32, MenuLayout>
        @Suppress("FunctionName") fun GetGroupProperties(ids: List<Int>, propertyNames: List<String>): List<ItemProperties>
        @Suppress("FunctionName") fun GetProperty(id: Int, name: String): Variant<*>
        @Suppress("FunctionName") fun Event(id: Int, eventId: String, data: Variant<*>, timestamp: UInt32)
        @Suppress("FunctionName") fun EventGroup(events: List<MenuEvent>): List<Int>
        @Suppress("FunctionName") fun AboutToShow(id: Int): Boolean
        @Suppress("FunctionName") fun AboutToShowGroup(ids: List<Int>): Reply<List<Int>, List<Int>>
    }

    class Pixmap(@field:Position(0) val width: Int, @field:Position(1) val height: Int, @field:Position(2) val data: ByteArray) : Struct()

    class ToolTip(
        @field:Position(0) val icon: String,
        @field:Position(1) val pixmaps: List<Pixmap>,
        @field:Position(2) val title: String,
        @field:Position(3) val text: String,
    ) : Struct()

    class MenuLayout(
        @field:Position(0) val id: Int,
        @field:Position(1) val properties: Map<String, @JvmSuppressWildcards Variant<*>>,
        @field:Position(2) val children: List<@JvmSuppressWildcards Variant<*>>,
    ) : Struct()

    /** A method's two return values (dbus-java reads their types from the type arguments) */
    class Reply<A, B>(@field:Position(0) val first: A, @field:Position(1) val second: B) : Tuple()

    class ItemProperties(@field:Position(0) val id: Int, @field:Position(1) val properties: Map<String, @JvmSuppressWildcards Variant<*>>) : Struct()

    class MenuEvent(@field:Position(0) val id: Int, @field:Position(1) val eventId: String, @field:Position(2) val data: Variant<*>, @field:Position(3) val timestamp: UInt32) : Struct()


    private fun statusNotifierItem() {
        val connection = DBusConnectionBuilder.forSessionBus().build()
        val name = "org.kde.StatusNotifierItem-${ProcessHandle.current().pid()}-1"
        val pixmaps = listOf(22, 32, 48, 64).map(::pixmap)
        connection.exportObject("/StatusNotifierItem", ItemObject(pixmaps))
        connection.exportObject("/MenuBar", MenuObject())
        connection.requestBusName(name)
        connection.getRemoteObject("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", Watcher::class.java).RegisterStatusNotifierItem(name)
        bus = connection
    }

    /** The icon at [size], as a StatusNotifierItem wants it: ARGB32 in network byte order */
    private fun pixmap(size: Int): Pixmap {
        val image = onFx { HiroiApp.icons.minByOrNull { kotlin.math.abs(it.width - size) }!!.let { scaled(it, size) } }
        val data = ByteArray(size * size * 4)
        for (y in 0 until size) for (x in 0 until size) {
            val argb = image.getRGB(x, y)
            val i = (y * size + x) * 4
            data[i] = (argb ushr 24).toByte()
            data[i + 1] = (argb ushr 16).toByte()
            data[i + 2] = (argb ushr 8).toByte()
            data[i + 3] = argb.toByte()
        }
        return Pixmap(size, size, data)
    }

    private fun scaled(image: Image, size: Int): java.awt.image.BufferedImage {
        val awt = SwingFXUtils.fromFXImage(image, null)
        val out = java.awt.image.BufferedImage(size, size, java.awt.image.BufferedImage.TYPE_INT_ARGB)
        out.createGraphics().apply {
            setRenderingHint(java.awt.RenderingHints.KEY_INTERPOLATION, java.awt.RenderingHints.VALUE_INTERPOLATION_BICUBIC)
            drawImage(awt, 0, 0, size, size, null)
            dispose()
        }
        return out
    }

    private fun <T> onFx(work: () -> T): T {
        if (Platform.isFxApplicationThread()) return work()
        val result = java.util.concurrent.CompletableFuture<T>()
        Platform.runLater { result.complete(work()) }
        return result.get()
    }

    private inner class ItemObject(pixmaps: List<Pixmap>) : StatusNotifierItem, Properties {
        private val properties: Map<String, Variant<*>> = mapOf(
            "Category" to Variant("ApplicationStatus"),
            "Id" to Variant("hiroi"),
            "Title" to Variant("Hiroi"),
            "Status" to Variant("Active"),
            "WindowId" to Variant(0),
            "IconName" to Variant(""),
            "IconPixmap" to Variant(pixmaps, "a(iiay)"),
            "OverlayIconName" to Variant(""),
            "AttentionIconName" to Variant(""),
            "ToolTip" to Variant(ToolTip("", emptyList(), "Hiroi", "Reads the Japanese on the screen"), "(sa(iiay)ss)"),
            "ItemIsMenu" to Variant(false),
            "Menu" to Variant(org.freedesktop.dbus.DBusPath("/MenuBar")),
        )

        override fun getObjectPath() = "/StatusNotifierItem"

        override fun Activate(x: Int, y: Int) = Platform.runLater { app.showWindow() }

        override fun SecondaryActivate(x: Int, y: Int) = Platform.runLater { app.capture() }

        override fun ContextMenu(x: Int, y: Int) {}

        override fun Scroll(delta: Int, orientation: String) {}

        @Suppress("UNCHECKED_CAST")
        override fun <A : Any?> Get(iface: String, property: String): A = properties.getValue(property) as A

        override fun <A : Any?> Set(iface: String, property: String, value: A) {}

        override fun GetAll(iface: String): Map<String, Variant<*>> = if (iface == "org.kde.StatusNotifierItem") properties else emptyMap()
    }

    private inner class MenuObject : DBusMenu, Properties {
        private val properties: Map<String, Variant<*>> = mapOf(
            "Version" to Variant(UInt32(3)),
            "TextDirection" to Variant("ltr"),
            "Status" to Variant("normal"),
            "IconThemePath" to Variant(emptyList<String>(), "as"),
        )

        override fun getObjectPath() = "/MenuBar"

        private fun itemProperties(item: Item): Map<String, Variant<*>> =
            if (item.label == null) mapOf("type" to Variant("separator")) else mapOf("label" to Variant(item.label), "enabled" to Variant(true), "visible" to Variant(true))

        private fun layout(item: Item) = MenuLayout(item.id, itemProperties(item), emptyList())

        override fun GetLayout(parentId: Int, recursionDepth: Int, propertyNames: List<String>): Reply<UInt32, MenuLayout> {
            val children = if (parentId == 0) items.map { Variant(layout(it), "(ia{sv}av)") } else emptyList()
            val root = if (parentId == 0) MenuLayout(0, mapOf("children-display" to Variant("submenu")), children)
            else items.firstOrNull { it.id == parentId }?.let(::layout) ?: MenuLayout(parentId, emptyMap(), emptyList())
            return Reply(UInt32(1), root)
        }

        override fun GetGroupProperties(ids: List<Int>, propertyNames: List<String>): List<ItemProperties> =
            items.filter { ids.isEmpty() || it.id in ids }.map { ItemProperties(it.id, itemProperties(it)) }

        override fun GetProperty(id: Int, name: String): Variant<*> = items.firstOrNull { it.id == id }?.let { itemProperties(it)[name] } ?: Variant("")

        override fun Event(id: Int, eventId: String, data: Variant<*>, timestamp: UInt32) {
            if (eventId == "clicked") items.firstOrNull { it.id == id }?.let { item -> Platform.runLater(item.action) }
        }

        override fun EventGroup(events: List<MenuEvent>): List<Int> {
            for (event in events) Event(event.id, event.eventId, event.data, event.timestamp)
            return emptyList()
        }

        override fun AboutToShow(id: Int) = false

        override fun AboutToShowGroup(ids: List<Int>): Reply<List<Int>, List<Int>> = Reply(emptyList(), emptyList())

        @Suppress("UNCHECKED_CAST")
        override fun <A : Any?> Get(iface: String, property: String): A = properties.getValue(property) as A

        override fun <A : Any?> Set(iface: String, property: String, value: A) {}

        override fun GetAll(iface: String): Map<String, Variant<*>> = if (iface == "com.canonical.dbusmenu") properties else emptyMap()
    }

    // ---- Java's own tray icon ----------------------------------------------------------------------

    private fun awtTray(): Boolean {
        if (!SystemTray.isSupported()) return false
        return runCatching {
            val menu = PopupMenu()
            for (item in items) {
                if (item.label == null) menu.addSeparator() else menu.add(MenuItem(item.label).apply { addActionListener { Platform.runLater(item.action) } })
            }
            val icon = TrayIcon(onFx { SwingFXUtils.fromFXImage(HiroiApp.icons.first { it.width >= 32.0 }, null) }, "Hiroi", menu).apply {
                isImageAutoSize = true
                addActionListener { Platform.runLater { app.showWindow() } }
            }
            SystemTray.getSystemTray().add(icon)
        }.onFailure { log("No tray icon", it) }.isSuccess
    }
}
