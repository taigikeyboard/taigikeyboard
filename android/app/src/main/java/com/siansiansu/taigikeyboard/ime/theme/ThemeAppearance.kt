package com.siansiansu.taigikeyboard.ime.theme

import org.json.JSONObject

/**
 * The full set of appearance values a theme captures: 6-role colors plus the
 * key-shadow intensity, the five size scalars (key height / key font /
 * candidate font / corner radius / border width) and the look of the GoodTaigi wheel.
 *
 * Font is intentionally NOT part of a theme: it is a GLOBAL setting
 * (PrefHelper.fontType), so switching themes never changes the font.
 *
 * [colors] stays nullable per role (reuses [KeyboardColorSettings]) for the default
 * theme and built-in themes, where a null role inherits the platform adaptive
 * color. User themes are always seeded ([USER_THEME_SEED]) so they carry no null
 * role and look the same in light and dark mode. The model OWNS the size defaults.
 * Mirrors iOS ThemeAppearance.
 */
data class ThemeAppearance(
    val colors: KeyboardColorSettings = KeyboardColorSettings(),
    val keyShadowIntensity: Float = DEFAULT_KEY_SHADOW_INTENSITY,
    val keyHeightScale: Float = DEFAULT_KEY_HEIGHT_SCALE,
    val keyFontSizeScale: Float = DEFAULT_KEY_FONT_SIZE_SCALE,
    val candidateTextSizeScale: Float = DEFAULT_CANDIDATE_TEXT_SIZE_SCALE,
    val keyCornerRadius: Float = DEFAULT_KEY_CORNER_RADIUS,
    val keyBorderWidth: Float = DEFAULT_KEY_BORDER_WIDTH,
    val goodTaigiWheelStyle: GoodTaigiWheelStyle = GoodTaigiWheelStyle.CIRCLE,
) {
    /**
     * The key style this appearance renders: see-through keys (a clear key fill) are Outlined
     * with a border and Borderless without; any visible fill is Filled, border or not.
     * Mirrors iOS ThemeAppearance.keyStyle.
     */
    val keyStyle: ThemeKeyStyle
        get() =
            when {
                !colors.hasTransparentKeys -> ThemeKeyStyle.CLASSIC
                keyBorderWidth > 0f -> ThemeKeyStyle.FRAMED
                else -> ThemeKeyStyle.CLEAN
            }

    /**
     * This appearance switched to [style]. Filled restores the key fill, shadow and border of
     * [filledKeys] (the editor's last Filled draft); Outlined / Borderless clear the key fill and
     * shadow, Outlined drawing the built-in outline and Borderless none.
     * CROSS-PLATFORM INVARIANT — mirrors iOS ThemeAppearance.withKeyStyle.
     */
    fun withKeyStyle(
        style: ThemeKeyStyle,
        filledKeys: ThemeAppearance,
    ): ThemeAppearance =
        when (style) {
            ThemeKeyStyle.CLASSIC ->
                copy(
                    colors = colors.withKeyFill(filledKeys.colors.normalKeyFillColor ?: UserThemeSeed.KEY_FILL),
                    keyShadowIntensity = filledKeys.keyShadowIntensity,
                    keyBorderWidth = filledKeys.keyBorderWidth,
                )
            ThemeKeyStyle.FRAMED, ThemeKeyStyle.CLEAN ->
                copy(
                    colors = colors.withKeyFill(ThemeKeyStyle.TRANSPARENT_KEY_FILL),
                    keyShadowIntensity = 0f,
                    keyBorderWidth = if (style.isBordered) ThemeKeyStyle.OUTLINED_BORDER_WIDTH else 0f,
                )
        }

    fun toJson(): JSONObject =
        JSONObject().apply {
            put("colors", colors.toJsonObject())
            put("keyShadowIntensity", keyShadowIntensity.toDouble())
            put("keyHeightScale", keyHeightScale.toDouble())
            put("keyFontSizeScale", keyFontSizeScale.toDouble())
            put("candidateTextSizeScale", candidateTextSizeScale.toDouble())
            put("keyCornerRadius", keyCornerRadius.toDouble())
            put("keyBorderWidth", keyBorderWidth.toDouble())
            put("goodTaigiWheelStyle", goodTaigiWheelStyle.id)
        }

    companion object {
        // Appearance defaults — single source of truth for theme sizes AND the PrefHelper
        // settings keys (which reference these). Mirrors iOS ThemeAppearance.default.
        const val DEFAULT_KEY_SHADOW_INTENSITY = 0.0f
        const val DEFAULT_KEY_HEIGHT_SCALE = 1.0f
        const val DEFAULT_KEY_FONT_SIZE_SCALE = 1.0f
        const val DEFAULT_CANDIDATE_TEXT_SIZE_SCALE = 1.0f
        const val DEFAULT_KEY_CORNER_RADIUS = 6.0f
        const val DEFAULT_KEY_BORDER_WIDTH = 0.0f

        /** Factory appearance — adaptive colors, flat shadow, project-default sizes. */
        val DEFAULT = ThemeAppearance()

        /**
         * The draft a NEW user theme starts from: factory sizes + the concrete light
         * palette ([UserThemeSeed.colors]). Also what Reset to Defaults restores. Mirrors iOS
         * ThemeAppearance.userThemeSeed.
         */
        val USER_THEME_SEED = DEFAULT.copy(colors = UserThemeSeed.colors)

        /**
         * Forward-compatible decode: any field absent in stored JSON falls back
         * to the project default, so a future appearance field never strands a
         * theme written by an older build. Mirrors iOS decodeIfPresent.
         */
        fun fromJson(obj: JSONObject): ThemeAppearance {
            val fallback = DEFAULT
            val colors = obj.optJSONObject("colors")?.let { KeyboardColorSettings.fromJson(it) } ?: fallback.colors
            return ThemeAppearance(
                colors = colors,
                keyShadowIntensity = obj.optFloatOrNull("keyShadowIntensity") ?: fallback.keyShadowIntensity,
                keyHeightScale = obj.optFloatOrNull("keyHeightScale") ?: fallback.keyHeightScale,
                keyFontSizeScale = obj.optFloatOrNull("keyFontSizeScale") ?: fallback.keyFontSizeScale,
                candidateTextSizeScale = obj.optFloatOrNull("candidateTextSizeScale") ?: fallback.candidateTextSizeScale,
                keyCornerRadius = obj.optFloatOrNull("keyCornerRadius") ?: fallback.keyCornerRadius,
                keyBorderWidth = obj.optFloatOrNull("keyBorderWidth") ?: fallback.keyBorderWidth,
                goodTaigiWheelStyle = GoodTaigiWheelStyle.fromId(obj.optString("goodTaigiWheelStyle")),
            )
        }

        private fun JSONObject.optFloatOrNull(key: String): Float? = if (has(key) && !isNull(key)) getDouble(key).toFloat() else null
    }
}

/**
 * The look of the GoodTaigi wheel. Every look takes the same colors: the callout fill, the key text
 * and the GoodTaigi highlight. [id] is stored in the theme.
 * CROSS-PLATFORM INVARIANT — mirrors iOS GoodTaigiWheelStyle.
 */
enum class GoodTaigiWheelStyle(
    val id: String,
) {
    CIRCLE("circle"), // a disc, with a small circle behind the picked letter
    SECTOR("sector"), // a disc cut in eight slices, the picked one filled
    BEADS("beads"), // one small disc per letter, no disc behind them
    ;

    companion object {
        /** An absent id, or one this build does not know, is the circle. */
        fun fromId(id: String): GoodTaigiWheelStyle = entries.firstOrNull { it.id == id } ?: CIRCLE
    }
}

/**
 * The key-style axis shared by the built-in families and the user-theme editor: Filled keys,
 * Outlined (see-through keys + outline) or Borderless (see-through keys, no outline). Not
 * stored — a clear key fill plus the border width encode it ([ThemeAppearance.keyStyle]).
 * CROSS-PLATFORM INVARIANT — mirrors iOS ThemeKeyStyle.
 */
enum class ThemeKeyStyle {
    CLASSIC, // filled keys
    FRAMED, // transparent keys + outline border
    CLEAN, // transparent keys, no border
    ;

    /** Keys are transparent (background shows through) for framed / clean. */
    val hasTransparentKeys: Boolean get() = this != CLASSIC

    /** Only the framed style draws the key outline. */
    val isBordered: Boolean get() = this == FRAMED

    companion object {
        /** The see-through key fill — the keyboard background shows through. */
        const val TRANSPARENT_KEY_FILL = 0x00000000

        // CROSS-PLATFORM INVARIANT — mirrors iOS ThemeKeyStyle.outlinedBorderWidth. Drift causes silent divergence.
        const val OUTLINED_BORDER_WIDTH = 1.0f
    }
}
