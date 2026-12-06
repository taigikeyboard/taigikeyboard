package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.app.Activity
import android.content.Context
import android.inputmethodservice.InputMethodService
import android.os.Build
import androidx.window.layout.DisplayFeature
import androidx.window.layout.FoldingFeature
import androidx.window.layout.WindowInfoTracker
import com.siansiansu.taigikeyboard.ime.core.logging.LoggerBackend
import com.siansiansu.taigikeyboard.ime.core.logging.NullLoggerBackend
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map

private const val TAG = "FoldableWindowTracker"

/** Extracts the horizontal bounds of the first vertical [FoldingFeature], if any. */
internal fun extractVerticalFold(displayFeatures: List<DisplayFeature>): VerticalFoldBounds? {
    val fold =
        displayFeatures
            .filterIsInstance<FoldingFeature>()
            .firstOrNull { it.orientation == FoldingFeature.Orientation.VERTICAL }
            ?: return null
    return VerticalFoldBounds(leftPx = fold.bounds.left, rightPx = fold.bounds.right)
}

/**
 * Observes vertical [FoldingFeature] bounds for an [InputMethodService] or [Activity]
 * (`@UiContext`) on API 30+. Returns `flowOf(null)` on older APIs or unsupported
 * contexts, and falls back to `null` if Jetpack WindowManager extensions are unavailable.
 */
internal fun observeVerticalFold(
    context: Context,
    logger: LoggerBackend = NullLoggerBackend,
): Flow<VerticalFoldBounds?> {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) return flowOf(null)
    if (context !is InputMethodService && context !is Activity) return flowOf(null)
    return try {
        WindowInfoTracker
            .getOrCreate(context)
            .windowLayoutInfo(context)
            .map { info ->
                logger.debug(TAG) { "windowLayoutInfo displayFeatures=${info.displayFeatures}" }
                extractVerticalFold(info.displayFeatures)
            }.catch { e ->
                when (e) {
                    is IllegalArgumentException,
                    is NotImplementedError,
                    is UnsupportedOperationException,
                    is SecurityException,
                    -> {
                        logger.debug(TAG) { "WindowInfoTracker unavailable (${e::class.simpleName})" }
                        emit(null)
                    }
                    else -> throw e
                }
            }.distinctUntilChanged()
    } catch (e: IllegalArgumentException) {
        logger.debug(TAG) { "WindowInfoTracker rejected context (${e::class.simpleName})" }
        flowOf(null)
    } catch (e: UnsupportedOperationException) {
        logger.debug(TAG) { "WindowInfoTracker unsupported (${e::class.simpleName})" }
        flowOf(null)
    } catch (e: NotImplementedError) {
        logger.debug(TAG) { "WindowInfoTracker not implemented (${e::class.simpleName})" }
        flowOf(null)
    } catch (e: SecurityException) {
        logger.debug(TAG) { "WindowInfoTracker security error (${e::class.simpleName})" }
        flowOf(null)
    }
}
