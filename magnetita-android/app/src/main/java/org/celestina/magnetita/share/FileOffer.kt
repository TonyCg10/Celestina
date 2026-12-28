// A picked or shared document as the file offer the link sends.
package org.celestina.magnetita.share

import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import org.celestina.magnetita.link.Outbound

/** The link's queues keep 64 messages and drop the oldest, so one pick offers no more than this. */
const val MAX_FILES_PER_SEND = 32

/** Name, size and type from the provider; null when it will not say. */
fun describeFile(resolver: ContentResolver, uri: Uri): Outbound.File? = runCatching {
    val mime = resolver.getType(uri) ?: "application/octet-stream"
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
        if (!cursor.moveToFirst()) return@use null
        val name = cursor.getString(cursor.getColumnIndexOrThrow(OpenableColumns.DISPLAY_NAME)) ?: return@use null
        val sizeIndex = cursor.getColumnIndexOrThrow(OpenableColumns.SIZE)
        val size = if (cursor.isNull(sizeIndex)) -1L else cursor.getLong(sizeIndex)
        if (size < 0) null else Outbound.File(uri.toString(), name, size, mime)
    }
}.getOrNull()
