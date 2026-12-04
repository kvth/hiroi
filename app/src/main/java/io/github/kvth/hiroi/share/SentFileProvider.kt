package io.github.kvth.hiroi.share

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException

/**
 * Lends the app a file is sent to ([FileTransfer.send]) that file, by content URI, read-only:
 * the share sheet hands apps files only that way. Not exported; the app chosen gets read access
 * to the one file. Its name and size are there to query, as file managers name the copy by them.
 */
class SentFileProvider : ContentProvider() {
    override fun onCreate() = true

    override fun getType(uri: Uri): String = FileTransfer.typeOf(uri.lastPathSegment.orEmpty())

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(existing(uri), ParcelFileDescriptor.MODE_READ_ONLY)

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor {
        val file = existing(uri)
        val columns = projection?.filter { it == OpenableColumns.DISPLAY_NAME || it == OpenableColumns.SIZE }
            ?: listOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        return MatrixCursor(columns.toTypedArray(), 1).apply {
            addRow(columns.map { if (it == OpenableColumns.SIZE) file.length() else file.name })
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?) = 0

    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?) = 0

    private fun existing(uri: Uri): File {
        val file = file(context!!, uri.lastPathSegment ?: throw FileNotFoundException(uri.toString()))
        if (!file.isFile) throw FileNotFoundException(uri.toString())
        return file
    }

    companion object {
        /** The directory the sent files are in, and the file for [name] (only directly in it). */
        fun dir(context: Context) = File(context.cacheDir, "sent")

        fun file(context: Context, name: String) = File(dir(context), File(name).name)

        fun uri(context: Context, name: String): Uri = Uri.Builder()
            .scheme("content")
            .authority("${context.packageName}.sent")
            .appendPath(File(name).name)
            .build()
    }
}
