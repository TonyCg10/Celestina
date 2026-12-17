package org.celestina.magnetita.phone

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.provider.ContactsContract
import org.celestina.magnetita.link.LinkService
import org.celestina.magnetita.link.Outbound
import org.celestina.magnetita.link.PhoneContact
import java.io.ByteArrayOutputStream
import java.util.Base64

/**
 * The phone's contacts as vCard 4.0, one per contact with its name, numbers
 * and a small photo, versioned by the contact's last update so the desktop asks only
 * for what changed. Deletions are not tracked by the provider in a way a
 * one-way reader can see, so a removed contact stays on the desktop until
 * the daemon restarts and asks from zero.
 */
class PhoneBook(private val context: Context) {
    /** Sends every contact changed after `since`, in pages of 200. */
    fun send(since: Long) {
        if (!PhonePermissions.granted(context, android.Manifest.permission.READ_CONTACTS)) {
            LinkService.send(context, Outbound.Contacts(since, emptyList(), emptyList(), true))
            return
        }
        val numbers = HashMap<Long, MutableList<String>>()
        context.contentResolver.query(
            ContactsContract.CommonDataKinds.Phone.CONTENT_URI,
            arrayOf(ContactsContract.CommonDataKinds.Phone.CONTACT_ID, ContactsContract.CommonDataKinds.Phone.NUMBER),
            null, null, null,
        )?.use { c ->
            while (c.moveToNext()) {
                val id = c.getLong(0)
                val number = c.getString(1) ?: continue
                numbers.getOrPut(id) { mutableListOf() }.add(number)
            }
        }
        val contacts = ArrayList<PhoneContact>()
        var version = since
        context.contentResolver.query(
            ContactsContract.Contacts.CONTENT_URI,
            arrayOf(ContactsContract.Contacts._ID, ContactsContract.Contacts.DISPLAY_NAME, ContactsContract.Contacts.CONTACT_LAST_UPDATED_TIMESTAMP, ContactsContract.Contacts.PHOTO_THUMBNAIL_URI),
            "${ContactsContract.Contacts.CONTACT_LAST_UPDATED_TIMESTAMP} > ?",
            arrayOf(since.toString()),
            null,
        )?.use { c ->
            while (c.moveToNext()) {
                val id = c.getLong(0)
                val name = c.getString(1) ?: continue
                val updated = c.getLong(2)
                val photo = c.getString(3)?.let { thumbnail(it) }
                if (updated > version) version = updated
                contacts += PhoneContact(id, updated, vcard(name, numbers[id].orEmpty(), photo))
            }
        }
        val pages = contacts.chunked(200)
        if (pages.isEmpty()) {
            LinkService.send(context, Outbound.Contacts(version, emptyList(), emptyList(), true))
            return
        }
        pages.forEachIndexed { i, page ->
            LinkService.send(context, Outbound.Contacts(version, page, emptyList(), i == pages.lastIndex))
        }
    }

    private fun thumbnail(uri: String): ByteArray? = runCatching {
        context.contentResolver.openInputStream(Uri.parse(uri))?.use { BitmapFactory.decodeStream(it) }?.let { jpeg(it) }
    }.getOrNull()

    companion object {
        /** The wire's vCard bound (`MAX_VCARD`); a card over it loses its photo, never the contact. */
        const val MAX_VCARD = 16 * 1024
        private const val PHOTO_SIDE = 96

        /** The picture scaled to fit 96 px, as JPEG. */
        private fun jpeg(bitmap: Bitmap): ByteArray {
            val scale = PHOTO_SIDE.toFloat() / maxOf(bitmap.width, bitmap.height)
            val small = if (scale < 1f) Bitmap.createScaledBitmap(bitmap, maxOf(1, (bitmap.width * scale).toInt()), maxOf(1, (bitmap.height * scale).toInt()), true) else bitmap
            return ByteArrayOutputStream().also { small.compress(Bitmap.CompressFormat.JPEG, 80, it) }.toByteArray()
        }

        /** A minimal vCard 4.0: the name, the numbers and the JPEG photo when the card stays within the bound. */
        fun vcard(name: String, numbers: List<String>, photoJpeg: ByteArray? = null): String {
            val plain = card(name, numbers, null)
            if (photoJpeg == null || photoJpeg.isEmpty()) return plain
            val withPhoto = card(name, numbers, photoJpeg)
            return if (withPhoto.toByteArray(Charsets.UTF_8).size <= MAX_VCARD) withPhoto else plain
        }

        private fun card(name: String, numbers: List<String>, photoJpeg: ByteArray?): String = buildString {
            append("BEGIN:VCARD\r\nVERSION:4.0\r\n")
            append("FN:").append(escape(name)).append("\r\n")
            numbers.forEach { append("TEL:").append(it.replace("\\s".toRegex(), "")).append("\r\n") }
            if (photoJpeg != null) append("PHOTO:data:image/jpeg;base64,").append(Base64.getEncoder().encodeToString(photoJpeg)).append("\r\n")
            append("END:VCARD\r\n")
        }

        private fun escape(text: String) = text.replace("\\", "\\\\").replace("\n", "\\n").replace(",", "\\,").replace(";", "\\;")
    }
}
