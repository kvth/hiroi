package io.github.kvth.hiroi.share

import android.app.Activity
import android.app.AlertDialog
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.webkit.MimeTypeMap
import io.github.kvth.hiroi.R
import java.io.File

/**
 * Files Hiroi writes (exports) and reads (imports). Opening goes through GET_CONTENT, whose
 * picker also lists the apps that hand out files, such as file managers. Saving can't reach
 * those: only the system's picker saves a file (CREATE_DOCUMENT), so the file can be sent to an
 * app from the share sheet instead, where file managers, Drive and chats take it.
 */
object FileTransfer {

    /** Picks a file to read, or several with [multiple]: of any type, as apps disagree on the zip and JSON ones. */
    fun openIntent(multiple: Boolean = false): Intent =
        Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
            .apply { if (multiple) putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true) }

    /** Picks where to save a new file, suggesting [name]. */
    fun saveIntent(name: String): Intent =
        Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType(typeOf(name))
            .putExtra(Intent.EXTRA_TITLE, name)

    /** Asks whether the file is saved ([save]) or sent to an app ([send]). */
    fun askSaveOrSend(activity: Activity, title: CharSequence, save: () -> Unit, send: () -> Unit) {
        AlertDialog.Builder(activity)
            .setTitle(title)
            .setItems(arrayOf(activity.getString(R.string.file_save), activity.getString(R.string.file_send))) { _, which ->
                if (which == 0) save() else send()
            }
            .show()
    }

    /**
     * A new file named [name] to write what's sent into. The files sent before are deleted: the
     * apps they went to had them when they were sent, and a collection can be large.
     */
    fun sendFile(context: Context, name: String): File {
        val dir = SentFileProvider.dir(context)
        dir.listFiles()?.forEach { it.delete() }
        dir.mkdirs()
        return SentFileProvider.file(context, name)
    }

    /** The share sheet, with [file] (from [sendFile]) to send. */
    fun send(activity: Activity, file: File) {
        val uri = SentFileProvider.uri(activity, file.name)
        val send = Intent(Intent.ACTION_SEND)
            .setType(typeOf(file.name))
            .putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        // The read access goes with the clip, through the share sheet to the app chosen
        send.clipData = ClipData.newRawUri(file.name, uri)
        activity.startActivity(Intent.createChooser(send, file.name))
    }

    fun typeOf(name: String): String = when (val extension = name.substringAfterLast('.', "").lowercase()) {
        "zip" -> "application/zip"
        "json" -> "application/json"
        else -> MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension) ?: "application/octet-stream"
    }
}
