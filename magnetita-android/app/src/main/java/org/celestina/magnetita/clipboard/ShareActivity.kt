package org.celestina.magnetita.clipboard

import android.app.Activity
import android.content.Intent
import android.net.Uri
import androidx.core.content.IntentCompat
import android.os.Bundle
import android.widget.Toast
import org.celestina.magnetita.R
import org.celestina.magnetita.link.LinkService
import org.celestina.magnetita.share.MAX_FILES_PER_SEND
import org.celestina.magnetita.share.describeFile

/** The share target: text becomes the desktop's clipboard; files travel on their own streams. */
class ShareActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val send = intent?.takeIf { it.action == Intent.ACTION_SEND || it.action == Intent.ACTION_SEND_MULTIPLE }
        val streams: List<Uri> = when (send?.action) {
            Intent.ACTION_SEND -> listOfNotNull(IntentCompat.getParcelableExtra(send, Intent.EXTRA_STREAM, Uri::class.java))
            Intent.ACTION_SEND_MULTIPLE -> IntentCompat.getParcelableArrayListExtra(send, Intent.EXTRA_STREAM, Uri::class.java).orEmpty()
            else -> emptyList()
        }
        val text = send?.getStringExtra(Intent.EXTRA_TEXT)
        when {
            streams.isNotEmpty() -> {
                val files = streams.take(MAX_FILES_PER_SEND).mapNotNull { describeFile(contentResolver, it) }
                files.forEach { LinkService.send(this, it) }
                val said = when {
                    files.isEmpty() -> getString(R.string.file_unreadable)
                    streams.size > MAX_FILES_PER_SEND -> getString(R.string.files_capped, MAX_FILES_PER_SEND)
                    else -> resources.getQuantityString(R.plurals.files_offered, files.size, files.size)
                }
                Toast.makeText(this, said, Toast.LENGTH_SHORT).show()
            }
            !text.isNullOrBlank() -> {
                LinkService.sendClipboard(this, text)
                Toast.makeText(this, R.string.clipboard_sent, Toast.LENGTH_SHORT).show()
            }
            else -> Toast.makeText(this, R.string.clipboard_empty, Toast.LENGTH_SHORT).show()
        }
        finish()
    }
}
