package org.celestina.magnetita.phone

import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import org.celestina.magnetita.link.AppIcon
import org.celestina.magnetita.link.AppVersion
import java.io.ByteArrayOutputStream

/**
 * The icons of this phone's apps for the desktop's app picker: a 96 px PNG per
 * app, sent only when the desktop's copy is not of the installed versionCode.
 * Rendering is blocking work; call [answer] off the main thread.
 */
class AppIcons(private val context: Context) {
    /** One entry per requested app, in order. */
    fun answer(apps: List<AppVersion>): List<AppIcon> = apps.take(MAX_APPS).map { app ->
        val installed = installedVersion(app.packageName)
        if (!sends(app.versionCode, installed)) {
            AppIcon(app.packageName, installed ?: 0L, ByteArray(0))
        } else {
            AppIcon(app.packageName, installed ?: 0L, render(app.packageName))
        }
    }

    @Suppress("DEPRECATION")
    private fun installedVersion(packageName: String): Long? = runCatching {
        context.packageManager.getPackageInfo(packageName, 0).longVersionCode
    }.getOrNull()

    /** The icon as PNG; empty when it cannot be drawn or does not fit the wire's bound. */
    private fun render(packageName: String): ByteArray = runCatching {
        val drawable = context.packageManager.getApplicationIcon(packageName)
        val bitmap = Bitmap.createBitmap(SIDE, SIDE, Bitmap.Config.ARGB_8888)
        drawable.setBounds(0, 0, SIDE, SIDE)
        drawable.draw(Canvas(bitmap))
        val png = ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        bitmap.recycle()
        if (png.size <= MAX_PNG) png else ByteArray(0)
    }.getOrElse { ByteArray(0) }

    companion object {
        /** The wire's bounds: `APP_ICON_SIDE`, `MAX_APP_ICON_PNG` and `MAX_APP_ICONS`. */
        const val SIDE = 96
        const val MAX_PNG = 64 * 1024
        const val MAX_APPS = 8

        /** Whether the icon travels: the app is installed and the desktop's copy is not its version. */
        fun sends(held: Long, installed: Long?): Boolean = installed != null && installed != held
    }
}
