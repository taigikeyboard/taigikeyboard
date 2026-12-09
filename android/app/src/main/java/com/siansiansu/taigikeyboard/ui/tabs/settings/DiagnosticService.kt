package com.siansiansu.taigikeyboard.ui.tabs.settings

import android.content.Context
import android.os.Build
import androidx.core.view.WindowInsetsCompat
import com.siansiansu.taigikeyboard.BuildConfig
import com.siansiansu.taigikeyboard.ime.core.KeyboardBottomInset

private const val UNKNOWN = "unknown"

// Snapshot of local device and app state for user-initiated bug reports.
// No data is transmitted — the user controls when and how to share.
data class DiagnosticInfo(
    val appVersion: String,
    val buildNumber: Int,
    val osVersion: String,
    val deviceModel: String,
    // The inputs of the keyboard's bottom gap (`KeyboardBottomInset`), read from the app window,
    // so a report of keys on the screen edge says what the OEM reports.
    val bottomInset: String,
) {
    fun formatted(): String =
        """
            |App: v$appVersion ($buildNumber)
            |OS: Android $osVersion (API ${Build.VERSION.SDK_INT})
            |Device: $deviceModel
            |Bottom inset: $bottomInset
        """.trimMargin().trim()
}

// Gathers local diagnostic information on demand.
object DiagnosticService {
    fun gather(
        context: Context,
        windowInsets: WindowInsetsCompat?,
    ): DiagnosticInfo {
        val appVersion =
            try {
                context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: UNKNOWN
            } catch (_: Exception) {
                UNKNOWN
            }

        return DiagnosticInfo(
            appVersion = appVersion,
            buildNumber = BuildConfig.VERSION_CODE,
            osVersion = Build.VERSION.RELEASE,
            deviceModel = "${Build.MANUFACTURER} ${Build.MODEL}",
            bottomInset = bottomInset(context, windowInsets),
        )
    }

    private fun bottomInset(
        context: Context,
        windowInsets: WindowInsetsCompat?,
    ): String {
        val inset = windowInsets?.let { "${KeyboardBottomInset.maxBottomInsetPx(it)}px" } ?: UNKNOWN
        val frame = KeyboardBottomInset.frameHeightPx(context.resources)
        val gesture = KeyboardBottomInset.isGestureNavigation(context)
        return "app window $inset, frame ${frame}px, gesture navigation $gesture"
    }
}
