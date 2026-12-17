package org.celestina.magnetita.phone

import android.Manifest
import android.content.BroadcastReceiver
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
import android.content.Context
import android.content.Intent
import android.database.ContentObserver
import android.media.AudioManager
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.provider.CallLog
import android.telecom.TelecomManager
import android.telephony.TelephonyManager
import org.celestina.magnetita.link.CallLogEntry
import org.celestina.magnetita.link.LinkService
import org.celestina.magnetita.link.Outbound

/**
 * What the phone is doing with a call, from the phone-state broadcast, and
 * the three things the desktop may do about it. The state machine is pure
 * so the JVM tests pin it: ringing then off-hook is an answered call,
 * ringing then idle a missed one, off-hook then idle an ended one.
 */
object CallStateMachine {
    const val RINGING = 0
    const val ANSWERED = 1
    const val MISSED = 2
    const val ENDED = 3

    // The broadcast's words, spelled here so the JVM tests need no framework.
    private const val STATE_RINGING = "RINGING"
    private const val STATE_OFFHOOK = "OFFHOOK"
    private const val STATE_IDLE = "IDLE"

    /** The event to send for a transition, or null when nothing changed. */
    fun transition(previous: String?, next: String): Int? = when (next) {
        STATE_RINGING -> RINGING
        STATE_OFFHOOK -> if (previous == STATE_RINGING) ANSWERED else null
        STATE_IDLE -> when (previous) {
            STATE_RINGING -> MISSED
            STATE_OFFHOOK -> ENDED
            else -> null
        }
        else -> null
    }
}

/**
 * The call log and dialling, as pure rules the JVM tests pin. The wire's
 * kinds are 0 in, 1 out, 2 missed, 3 rejected; the provider's `TYPE` values
 * are spelled here so the tests need no framework.
 */
object CallRules {
    const val MAX_ENTRIES = 200
    /** `CallLog.Calls.PRESENTATION_ALLOWED`. */
    const val PRESENTATION_ALLOWED = 1
    private const val MAX_IDENT = 128

    /** `CallError` reasons; the desktop shows them in its log. */
    const val DENIED = "permission-denied"
    const val INVALID = "invalid-number"
    const val REFUSED = "dial-refused"

    /** Voicemail is not a call of the user's; blocked ones read as rejected. */
    fun kind(type: Int): Int? = when (type) {
        1, 7 -> 0
        2 -> 1
        3 -> 2
        5, 6 -> 3
        else -> null
    }

    /** The longest prefix of `text` that fits `max` UTF-8 bytes without splitting a character. */
    fun clip(text: String, max: Int = MAX_IDENT): String {
        if (text.toByteArray(Charsets.UTF_8).size <= max) return text
        var end = text.length
        while (end > 0 && text.substring(0, end).toByteArray(Charsets.UTF_8).size > max) {
            end--
            if (end > 0 && Character.isHighSurrogate(text[end - 1])) end--
        }
        return text.substring(0, end)
    }

    /** One provider row as a wire entry, or null for a row the desktop does not list. */
    fun entry(
        number: String?,
        name: String?,
        type: Int,
        dateMs: Long,
        durationS: Long,
        presentation: Int = PRESENTATION_ALLOWED,
    ): CallLogEntry? {
        val kind = kind(type) ?: return null
        // A hidden number reads as "-2" or similar: the desktop could not dial it.
        val shown = if (presentation == PRESENTATION_ALLOWED) number.orEmpty() else ""
        return CallLogEntry(
            number = clip(shown),
            name = name?.takeIf { it.isNotBlank() }?.let { clip(it) },
            kind = kind,
            startMs = dateMs.coerceAtLeast(0),
            durationS = durationS.coerceIn(0, Int.MAX_VALUE.toLong()).toInt(),
        )
    }

    /** What may be dialled: digits, `+`, `*`, `#`, after dropping the separators people type. */
    fun dialNumber(raw: String): String? {
        val n = raw.filterNot { it.isWhitespace() || it in "-()." }
        if (n.isEmpty() || n.toByteArray(Charsets.UTF_8).size > MAX_IDENT) return null
        return n.takeIf { c -> c.all { it in '0'..'9' || it in "+*#" } }
    }

    /** Runs `place` for a valid number when the grant exists; the error reason, or null when it went out. */
    fun dial(raw: String, granted: Boolean, place: (String) -> Unit): String? {
        val number = dialNumber(raw) ?: return INVALID
        if (!granted) return DENIED
        return try {
            place(number)
            null
        } catch (_: SecurityException) {
            DENIED
        } catch (_: Exception) {
            REFUSED
        }
    }
}

class Calls(private val context: Context) {
    private var mutedVolume: Int? = null

    // The newest start already told to the desktop: a log change sends only what is after it.
    @Volatile private var watermark = 0L
    private var watcher: HandlerThread? = null
    private var observer: ContentObserver? = null

    /** The desktop asks for the calls that started at or after `sinceMs`. */
    fun sendLog(sinceMs: Long) {
        val entries = read(sinceMs)
        if (entries == null) {
            LinkService.send(context, Outbound.CallError(CallRules.DENIED))
            return
        }
        noteSent(entries)
        LinkService.send(context, Outbound.CallLog(entries))
    }

    /** The desktop asks to dial; a failure goes back as a `CallError`. */
    fun dial(number: String) {
        val reason = CallRules.dial(number, PhonePermissions.granted(context, Manifest.permission.CALL_PHONE)) { n ->
            // Checked again where lint can see it: the grant can go between the two.
            if (ContextCompat.checkSelfPermission(context, Manifest.permission.CALL_PHONE) != PackageManager.PERMISSION_GRANTED) {
                throw SecurityException("CALL_PHONE not granted")
            }
            val telecom = context.getSystemService(TelecomManager::class.java) ?: throw IllegalStateException("no telecom")
            telecom.placeCall(Uri.fromParts("tel", n, null), Bundle())
        }
        if (reason != null) LinkService.send(context, Outbound.CallError(reason))
    }

    /** Tells the desktop about calls that appear in the log after this; a burst of changes becomes one send. */
    @Synchronized
    fun watch() {
        if (observer != null) return
        if (!PhonePermissions.granted(context, Manifest.permission.READ_CALL_LOG)) return
        val thread = HandlerThread("call-log").also { it.start() }
        val handler = Handler(thread.looper)
        val changed = Runnable { announce() }
        val obs = object : ContentObserver(handler) {
            override fun onChange(selfChange: Boolean) {
                handler.removeCallbacks(changed)
                handler.postDelayed(changed, DEBOUNCE_MS)
            }
        }
        val registered = runCatching {
            context.contentResolver.registerContentObserver(CallLog.Calls.CONTENT_URI, true, obs)
        }.isSuccess
        if (!registered) {
            thread.quitSafely()
            return
        }
        watcher = thread
        observer = obs
        handler.post { if (watermark == 0L) read(0, 1)?.firstOrNull()?.let { watermark = it.startMs } }
    }

    @Synchronized
    fun unwatch() {
        observer?.let { runCatching { context.contentResolver.unregisterContentObserver(it) } }
        observer = null
        watcher?.quitSafely()
        watcher = null
    }

    private fun announce() {
        val entries = read(watermark + 1) ?: return
        if (entries.isEmpty()) return
        noteSent(entries)
        LinkService.send(context, Outbound.CallLog(entries))
    }

    private fun noteSent(entries: List<CallLogEntry>) {
        entries.maxOfOrNull { it.startMs }?.let { if (it > watermark) watermark = it }
    }

    /** Newest first, from `sinceMs` on; null when the log may not be read. */
    private fun read(sinceMs: Long, limit: Int = CallRules.MAX_ENTRIES): List<CallLogEntry>? {
        if (!PhonePermissions.granted(context, Manifest.permission.READ_CALL_LOG)) return null
        val out = ArrayList<CallLogEntry>()
        try {
            context.contentResolver.query(
                CallLog.Calls.CONTENT_URI,
                arrayOf(CallLog.Calls.NUMBER, CallLog.Calls.CACHED_NAME, CallLog.Calls.TYPE, CallLog.Calls.DATE, CallLog.Calls.DURATION, CallLog.Calls.NUMBER_PRESENTATION),
                "${CallLog.Calls.DATE} >= ?",
                arrayOf(sinceMs.toString()),
                "${CallLog.Calls.DATE} DESC",
            )?.use { c ->
                while (out.size < limit && c.moveToNext()) {
                    CallRules.entry(c.getString(0), c.getString(1), c.getInt(2), c.getLong(3), c.getLong(4), c.getInt(5))?.let { out += it }
                }
            }
        } catch (_: SecurityException) {
            return null
        }
        return out
    }

    /** The desktop's action: 0 mute, 1 answer, 2 hang up. */
    fun act(action: Int) {
        val telecom = context.getSystemService(TelecomManager::class.java) ?: return
        when (action) {
            0 -> {
                val audio = context.getSystemService(AudioManager::class.java) ?: return
                if (mutedVolume == null) mutedVolume = audio.getStreamVolume(AudioManager.STREAM_RING)
                runCatching { audio.setStreamVolume(AudioManager.STREAM_RING, 0, 0) }
            }
            1 -> if (ContextCompat.checkSelfPermission(context, Manifest.permission.ANSWER_PHONE_CALLS) == PackageManager.PERMISSION_GRANTED) {
                @Suppress("DEPRECATION")
                runCatching { telecom.acceptRingingCall() }
            }
            2 -> if (ContextCompat.checkSelfPermission(context, Manifest.permission.ANSWER_PHONE_CALLS) == PackageManager.PERMISSION_GRANTED) {
                runCatching { telecom.endCall() }
            }
        }
    }

    private companion object {
        const val DEBOUNCE_MS = 1500L
    }

    /** A call ended: the ringer volume comes back if the desktop muted it. */
    fun restoreRinger() {
        val audio = context.getSystemService(AudioManager::class.java) ?: return
        mutedVolume?.let { runCatching { audio.setStreamVolume(AudioManager.STREAM_RING, it, 0) } }
        mutedVolume = null
    }

    /** The phone-state broadcast, delivered with the number when the call log grant exists. */
    class Receiver : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action != TelephonyManager.ACTION_PHONE_STATE_CHANGED) return
            val next = intent.getStringExtra(TelephonyManager.EXTRA_STATE) ?: return
            @Suppress("DEPRECATION")
            val number = intent.getStringExtra(TelephonyManager.EXTRA_INCOMING_NUMBER)
            if (number != null) lastNumber = number
            val event = CallStateMachine.transition(previous, next)
            previous = next
            if (event != null) {
                LinkService.send(context, Outbound.Call(event, lastNumber.orEmpty(), null, System.currentTimeMillis()))
                if (event == CallStateMachine.ENDED || event == CallStateMachine.MISSED) LinkService.callEnded(context)
            }
        }

        companion object {
            @Volatile private var previous: String? = null
            @Volatile private var lastNumber: String? = null
        }
    }
}
