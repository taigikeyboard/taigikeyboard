package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.ime.settings.OneHandedMode
import com.siansiansu.taigikeyboard.ime.settings.PreferenceKeys
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyType
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Pure-JVM tests for [SplitKeyboardPolicy]. */
class SplitKeyboardLayoutTest {
    private fun key(
        label: String,
        code: Int = label.firstOrNull()?.code ?: 0,
        type: KeyType = KeyType.CHARACTER,
    ): KeyData = KeyData(code = code, label = label, type = type)

    private fun spaceKey(): KeyData = KeyData(code = KeyCode.SPACE, label = " ")

    // --- eligibility ---

    // INVARIANT_split_keyboard_eligibility
    @Test
    fun `isSplitEligible rejects phones in portrait and landscape`() {
        // Portrait phone: 412dp wide, sw=412
        assertFalse(
            SplitKeyboardPolicy.isSplitEligible(
                containerWidthPx = 1080,
                density = 2.625f,
                smallestScreenWidthDp = 412,
                verticalFold = null,
            ),
        )
        // Landscape phone: 892dp wide, sw=412, no fold
        assertFalse(
            SplitKeyboardPolicy.isSplitEligible(
                containerWidthPx = 2340,
                density = 2.625f,
                smallestScreenWidthDp = 412,
                verticalFold = null,
            ),
        )
    }

    @Test
    fun `isSplitEligible accepts unfolded foldable with vertical fold even when sw is below 600`() {
        // Clamshell in landscape with vertical fold or foldable reporting sw<600
        assertTrue(
            SplitKeyboardPolicy.isSplitEligible(
                containerWidthPx = 2106,
                density = 2.4375f,
                smallestScreenWidthDp = 412,
                verticalFold = VerticalFoldBounds(1053, 1053),
            ),
        )
    }

    @Test
    fun `isSplitEligible rejects clamshell portrait with vertical fold when container is narrower than 600dp`() {
        // 412dp wide container even if a fold exists
        assertFalse(
            SplitKeyboardPolicy.isSplitEligible(
                containerWidthPx = 1080,
                density = 2.625f,
                smallestScreenWidthDp = 412,
                verticalFold = VerticalFoldBounds(540, 540),
            ),
        )
    }

    @Test
    fun `isSplitEligible accepts rotated foldable and tablet via smallestScreenWidthDp`() {
        // Unfolded foldable rotated 90 deg: hinge is horizontal (verticalFold == null), sw >= 600
        assertTrue(
            SplitKeyboardPolicy.isSplitEligible(
                containerWidthPx = 2106,
                density = 2.4375f,
                smallestScreenWidthDp = 720,
                verticalFold = null,
            ),
        )
    }

    @Test
    fun `isSplitEligible rejects invalid dimensions`() {
        assertFalse(SplitKeyboardPolicy.isSplitEligible(0, 2f, 700, null))
        assertFalse(SplitKeyboardPolicy.isSplitEligible(1600, 0f, 700, null))
    }

    // --- resolveSplitSpec ---

    // INVARIANT_split_keyboard_one_handed_precedence
    // INVARIANT_split_keyboard_splittable_pages
    @Test
    fun `resolveSplitSpec respects disabled toggle, one-handed precedence, and non-splittable modes`() {
        assertNull(
            SplitKeyboardPolicy.resolveSplitSpec(
                containerWidthPx = 2106,
                density = 2.4375f,
                smallestScreenWidthDp = 800,
                verticalFold = VerticalFoldBounds(1053, 1053),
                isSplitEnabled = false,
                oneHandedMode = OneHandedMode.OFF,
                mode = KeyboardMode.CHARACTERS,
            ),
        )
        assertNull(
            SplitKeyboardPolicy.resolveSplitSpec(
                containerWidthPx = 2106,
                density = 2.4375f,
                smallestScreenWidthDp = 800,
                verticalFold = VerticalFoldBounds(1053, 1053),
                isSplitEnabled = true,
                oneHandedMode = OneHandedMode.LEFT,
                mode = KeyboardMode.CHARACTERS,
            ),
        )
        for (mode in listOf(
            KeyboardMode.NUMERIC,
            KeyboardMode.NUMERIC_ADVANCED,
            KeyboardMode.PHONE,
            KeyboardMode.PHONE2,
            KeyboardMode.CLIPBOARD,
        )) {
            assertNull(
                "mode=$mode should not split",
                SplitKeyboardPolicy.resolveSplitSpec(
                    containerWidthPx = 2106,
                    density = 2.4375f,
                    smallestScreenWidthDp = 800,
                    verticalFold = VerticalFoldBounds(1053, 1053),
                    isSplitEnabled = true,
                    oneHandedMode = OneHandedMode.OFF,
                    mode = mode,
                ),
            )
        }
        for (mode in listOf(KeyboardMode.CHARACTERS, KeyboardMode.SYMBOLS, KeyboardMode.SYMBOLS2)) {
            assertNotNull(
                "mode=$mode should split",
                SplitKeyboardPolicy.resolveSplitSpec(
                    containerWidthPx = 2106,
                    density = 2.4375f,
                    smallestScreenWidthDp = 800,
                    verticalFold = VerticalFoldBounds(1053, 1053),
                    isSplitEnabled = true,
                    oneHandedMode = OneHandedMode.OFF,
                    mode = mode,
                ),
            )
        }
    }

    // INVARIANT_split_keyboard_gap_geometry
    @Test
    fun `resolveSplitSpec caps half width on wide foldable and preserves total width`() {
        // foldable_1_1: 2106px @ 390dpi (density 2.4375) = 864dp
        // maxHalfPx = round(300 * 2.4375) = 731, capGap = 2106 - 2*731 = 644
        val spec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 2106,
            density = 2.4375f,
            smallestScreenWidthDp = 864,
            verticalFold = VerticalFoldBounds(1053, 1053),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
        )!!

        assertEquals(731, spec.leftHalfWidth)
        assertEquals(644, spec.gapWidth)
        assertEquals(731, spec.rightHalfWidth)
        assertEquals(2106, spec.leftHalfWidth + spec.gapWidth + spec.rightHalfWidth)
        assertEquals(1462, spec.effectiveKeyAreaWidth)
        assertEquals(1375, spec.rightHalfOffsetX)
    }

    @Test
    fun `resolveSplitSpec widens gap for wide physical hinge`() {
        // 1200px @ density 2.0 (600dp): minGap = max(216, 192) = 216, capGap = 0
        // Hinge 260px wide at [470, 730] + 2 * 24px pad = 308px > 216
        val spec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 1200,
            density = 2.0f,
            smallestScreenWidthDp = 600,
            verticalFold = VerticalFoldBounds(470, 730),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
        )!!

        assertEquals(308, spec.gapWidth)
        assertEquals(446, spec.leftHalfWidth)
        assertEquals(446, spec.rightHalfWidth)
        assertTrue(spec.leftHalfWidth <= 470 - 24)
        assertTrue(spec.rightHalfOffsetX >= 730 + 24)
    }

    @Test
    fun `resolveSplitSpec clamps halves clear of off-center vertical fold`() {
        // 1800px @ density 2.0 (900dp): symmetric would give 600 | 600 | 600
        // Off-center fold [500, 560] intrudes into left 600px half (foldLeft = 476)
        val spec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 1800,
            density = 2.0f,
            smallestScreenWidthDp = 900,
            verticalFold = VerticalFoldBounds(500, 560),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
        )!!

        assertEquals(476, spec.leftHalfWidth)
        assertEquals(600, spec.rightHalfWidth)
        assertEquals(724, spec.gapWidth)
        assertEquals(1800, spec.leftHalfWidth + spec.gapWidth + spec.rightHalfWidth)
        assertEquals(2 * 476, spec.effectiveKeyAreaWidth)
        assertTrue(spec.rightHalfOffsetX >= 560 + 24)
    }

    @Test
    fun `resolveSplitSpec keeps equal letter widths across uneven halves on off-center fold`() {
        val spec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 1800,
            density = 2.0f,
            smallestScreenWidthDp = 900,
            verticalFold = VerticalFoldBounds(500, 560),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
        )!!
        val dims = KeyboardLayoutSolver.solveKeyDimensions(
            KeyDimensionsInput(
                containerWidth = spec.effectiveKeyAreaWidth,
                keyMarginH = 6,
                keyMarginV = 10,
                baseKeyHeight = 80f,
                isLandscape = true,
                keyHeightScale = 1.0f,
                isSplit = true,
                compactLandscapeHeight = false,
            ),
        )
        val leftRow = "asdfg".map { key(it.toString()) }
        val rightRow = "hjkl".map { key(it.toString()) }

        val leftSpecs = solveRowSegment(
            row = leftRow,
            segmentWidth = spec.leftHalfWidth,
            segmentOffsetX = 0,
            rootWidth = 1800,
            align = RowSegmentAlign.START,
            stretchFirstToEdge = true,
            stretchLastToEdge = false,
            keyDimensions = dims,
            keyboardLayoutType = "qwerty",
            mode = KeyboardMode.CHARACTERS,
        )
        val rightSpecs = solveRowSegment(
            row = rightRow,
            segmentWidth = spec.rightHalfWidth,
            segmentOffsetX = spec.rightHalfOffsetX,
            rootWidth = 1800,
            align = RowSegmentAlign.END,
            stretchFirstToEdge = false,
            stretchLastToEdge = true,
            keyDimensions = dims,
            keyboardLayoutType = "qwerty",
            mode = KeyboardMode.CHARACTERS,
        )

        val leftWidths = leftSpecs.map { it.width }.toSet()
        val rightWidths = rightSpecs.map { it.width }.toSet()
        assertEquals(1, leftWidths.size)
        assertEquals(leftWidths, rightWidths)
        assertTrue(leftSpecs.last().keyLeft + leftSpecs.last().width <= spec.leftHalfWidth)
        assertTrue(rightSpecs.first().keyLeft >= spec.rightHalfOffsetX)
    }

    @Test
    fun `resolveSplitSpec returns null when hinge cannot be cleared without violating min half width`() {
        // 1200px @ density 2.0 (minHalfPx = 360, padPx = 24):
        // Wide hinge [300, 900] -> foldLeft = 276 < 360 and 1200 - foldRight = 276 < 360
        assertNull(
            SplitKeyboardPolicy.resolveSplitSpec(
                containerWidthPx = 1200,
                density = 2.0f,
                smallestScreenWidthDp = 600,
                verticalFold = VerticalFoldBounds(300, 900),
                isSplitEnabled = true,
                oneHandedMode = OneHandedMode.OFF,
                mode = KeyboardMode.CHARACTERS,
            ),
        )

        // 1400px @ density 2.0 (minHalfPx = 360, padPx = 24):
        // Extreme off-center fold [200, 220] -> foldLeft = 176 < 360
        assertNull(
            SplitKeyboardPolicy.resolveSplitSpec(
                containerWidthPx = 1400,
                density = 2.0f,
                smallestScreenWidthDp = 700,
                verticalFold = VerticalFoldBounds(200, 220),
                isSplitEnabled = true,
                oneHandedMode = OneHandedMode.OFF,
                mode = KeyboardMode.CHARACTERS,
            ),
        )
    }

    @Test
    fun `resolveSplitSpec translates window fold bounds into container coordinates`() {
        val localSpec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 1800,
            density = 2.0f,
            smallestScreenWidthDp = 900,
            verticalFold = VerticalFoldBounds(500, 560),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
            containerWindowLeftPx = 0,
        )
        val insetSpec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 1800,
            density = 2.0f,
            smallestScreenWidthDp = 900,
            verticalFold = VerticalFoldBounds(600, 660),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
            containerWindowLeftPx = 100,
        )
        assertEquals(localSpec, insetSpec)

        // Fold outside the container (e.g. off-screen after window inset translation) on a narrow-sw device
        assertNull(
            SplitKeyboardPolicy.resolveSplitSpec(
                containerWidthPx = 1800,
                density = 2.0f,
                smallestScreenWidthDp = 412,
                verticalFold = VerticalFoldBounds(2000, 2060),
                isSplitEnabled = true,
                oneHandedMode = OneHandedMode.OFF,
                mode = KeyboardMode.CHARACTERS,
                containerWindowLeftPx = 100,
            ),
        )
    }

    // INVARIANT_split_keyboard_splittable_pages
    @Test
    fun `callout eligibility via resolveSplitSpec stays false in numeric phone and clipboard modes`() {
        val calloutSplittableModes = listOf(
            KeyboardMode.CHARACTERS,
            KeyboardMode.SYMBOLS,
            KeyboardMode.SYMBOLS2,
        )
        val calloutUnsplittableModes = listOf(
            KeyboardMode.NUMERIC,
            KeyboardMode.NUMERIC_ADVANCED,
            KeyboardMode.PHONE,
            KeyboardMode.PHONE2,
            KeyboardMode.CLIPBOARD,
        )

        for (mode in calloutSplittableModes) {
            assertNotNull(
                "Expected splittable mode $mode",
                SplitKeyboardPolicy.resolveSplitSpec(
                    containerWidthPx = 2106,
                    density = 2.4375f,
                    smallestScreenWidthDp = 864,
                    verticalFold = VerticalFoldBounds(1053, 1053),
                    isSplitEnabled = true,
                    oneHandedMode = OneHandedMode.OFF,
                    mode = mode,
                ),
            )
        }
        for (mode in calloutUnsplittableModes) {
            assertNull(
                "Expected unsplittable mode $mode",
                SplitKeyboardPolicy.resolveSplitSpec(
                    containerWidthPx = 2106,
                    density = 2.4375f,
                    smallestScreenWidthDp = 864,
                    verticalFold = VerticalFoldBounds(1053, 1053),
                    isSplitEnabled = true,
                    oneHandedMode = OneHandedMode.OFF,
                    mode = mode,
                ),
            )
        }
    }

    // INVARIANT_split_keyboard_gap_geometry
    @Test
    fun `resolveSplitSpec enforces minimum gap fraction on 650dp screen`() {
        // 1300px @ density 2.0 (650dp): capGap = 1300 - 1200 = 100
        // minGap = max(round(1300 * 0.18) = 234, 192) = 234
        val spec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 1300,
            density = 2.0f,
            smallestScreenWidthDp = 650,
            verticalFold = null,
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
        )!!

        assertEquals(234, spec.gapWidth)
        assertEquals(533, spec.leftHalfWidth)
        assertEquals(533, spec.rightHalfWidth)
    }

    // --- splitRow ---

    @Test
    fun `splitRow splits 10-key rows evenly and duplicates center key on 9-key letter rows`() {
        val tenKeys = "qwertyuiop".map { key(it.toString()) }
        val split10 = SplitKeyboardPolicy.splitRow(tenKeys)
        assertEquals(listOf("q", "w", "e", "r", "t"), split10.left.map { it.label })
        assertEquals(listOf("y", "u", "i", "o", "p"), split10.right.map { it.label })

        val nineKeys = "asdfghjkl".map { key(it.toString()) }
        val split9 = SplitKeyboardPolicy.splitRow(nineKeys)
        assertEquals(listOf("a", "s", "d", "f", "g"), split9.left.map { it.label })
        assertEquals(listOf("g", "h", "j", "k", "l"), split9.right.map { it.label })
    }

    @Test
    fun `splitRow repeats v and equivalent center key on 9-key bottom glyph rows`() {
        val row = listOf(key("shift", KeyCode.SHIFT, KeyType.MODIFIER)) +
            "zxcvbnm".map { key(it.toString()) } +
            listOf(key("delete", KeyCode.DELETE, KeyType.ENTER_EDITING))
        val split = SplitKeyboardPolicy.splitRow(row)
        assertEquals(listOf("shift", "z", "x", "c", "v"), split.left.map { it.label })
        assertEquals(listOf("v", "b", "n", "m", "delete"), split.right.map { it.label })

        // Symbols bottom glyph row: [view_symbols2, ., ,, ?, !, *, +, @, delete] -> ! repeated on both halves
        val symbolsRow = listOf(key("1/2", KeyCode.VIEW_SYMBOLS2, KeyType.SYSTEM_GUI)) +
            listOf(".", ",", "?", "!", "*", "+", "@").map { key(it) } +
            listOf(key("delete", KeyCode.DELETE, KeyType.ENTER_EDITING))
        val splitSymbols = SplitKeyboardPolicy.splitRow(symbolsRow)
        assertEquals(listOf("1/2", ".", ",", "?", "!"), splitSymbols.left.map { it.label })
        assertEquals(listOf("!", "*", "+", "@", "delete"), splitSymbols.right.map { it.label })

        // Single-key row should not duplicate
        val single = SplitKeyboardPolicy.splitRow(listOf(key("x")))
        assertEquals(listOf("x"), single.left.map { it.label })
        assertTrue(single.right.isEmpty())
    }

    @Test
    fun `splitRow duplicates spacebar on standard, phahTaigi, moe2, english, and symbols bottom rows`() {
        // Standard TL/POJ with globe + comma + emoji + space + hyphen + translate + enter
        val standard = listOf(
            key("123", KeyCode.VIEW_SYMBOLS, KeyType.SYSTEM_GUI),
            key("globe", KeyCode.LANGUAGE_SWITCH, KeyType.SYSTEM_GUI),
            key(","),
            key("emoji", KeyCode.SWITCH_TO_MEDIA_CONTEXT, KeyType.SYSTEM_GUI),
            spaceKey(),
            key("-"),
            key("translate", KeyCode.TRANSLATE, KeyType.FUNCTION),
            key("enter", KeyCode.ENTER, KeyType.ENTER_EDITING),
        )
        val splitStd = SplitKeyboardPolicy.splitRow(standard)
        assertEquals(listOf("123", "globe", ",", "emoji", " "), splitStd.left.map { it.label })
        assertEquals(listOf(" ", "-", "translate", "enter"), splitStd.right.map { it.label })

        // Symbols without translate: [ABC, 123, SPACE, enter] (size 4, spaceIndex 2 <= (4+1)/2=2)
        val symbolsNoTranslate = listOf(
            key("ABC", KeyCode.VIEW_CHARACTERS, KeyType.SYSTEM_GUI),
            key("123", KeyCode.VIEW_NUMERIC_ADVANCED, KeyType.SYSTEM_GUI),
            spaceKey(),
            key("enter", KeyCode.ENTER, KeyType.ENTER_EDITING),
        )
        val splitSym = SplitKeyboardPolicy.splitRow(symbolsNoTranslate)
        assertEquals(listOf("ABC", "123", " "), splitSym.left.map { it.label })
        assertEquals(listOf(" ", "enter"), splitSym.right.map { it.label })

        // PhahTaigi without globe: [123, emoji, SPACE, translate, enter]
        val phahNoGlobe = listOf(
            key("123", KeyCode.VIEW_SYMBOLS, KeyType.SYSTEM_GUI),
            key("emoji", KeyCode.SWITCH_TO_MEDIA_CONTEXT, KeyType.SYSTEM_GUI),
            spaceKey(),
            key("translate", KeyCode.TRANSLATE, KeyType.FUNCTION),
            key("enter", KeyCode.ENTER, KeyType.ENTER_EDITING),
        )
        val splitPhah = SplitKeyboardPolicy.splitRow(phahNoGlobe)
        assertEquals(listOf("123", "emoji", " "), splitPhah.left.map { it.label })
        assertEquals(listOf(" ", "translate", "enter"), splitPhah.right.map { it.label })
    }

    @Test
    fun `splitRow keeps TPS 5 and 4 bottom alignment without duplicating late spacebar`() {
        // TPS bottom row: [123, ㄌ, ㆡ, ㄙ, ㆨ, ㆤ, SPACE, emoji, enter] (9 keys, spaceIndex = 6 > 5)
        val tpsBottom = listOf(
            key("123", KeyCode.VIEW_SYMBOLS, KeyType.SYSTEM_GUI),
            key("ㄌ", 0),
            key("ㆡ", 0),
            key("ㄙ", 0),
            key("ㆨ", 0),
            key("ㆤ", 0),
            spaceKey(),
            key("emoji", KeyCode.SWITCH_TO_MEDIA_CONTEXT, KeyType.SYSTEM_GUI),
            key("enter", KeyCode.ENTER, KeyType.ENTER_EDITING),
        )
        val splitTps = SplitKeyboardPolicy.splitRow(tpsBottom)
        assertEquals(listOf("123", "ㄌ", "ㆡ", "ㄙ", "ㆨ"), splitTps.left.map { it.label })
        assertEquals(listOf("ㆤ", " ", "emoji", "enter"), splitTps.right.map { it.label })

        // TPS bottom row with globe: [123, globe, ㄌ, ㆡ, ㄙ, ㆨ, ㆤ, SPACE, emoji, enter] (10 keys, spaceIndex = 7 > 5)
        val tpsBottomWithGlobe = listOf(
            key("123", KeyCode.VIEW_SYMBOLS, KeyType.SYSTEM_GUI),
            key("globe", KeyCode.LANGUAGE_SWITCH, KeyType.SYSTEM_GUI),
            key("ㄌ", 0),
            key("ㆡ", 0),
            key("ㄙ", 0),
            key("ㆨ", 0),
            key("ㆤ", 0),
            spaceKey(),
            key("emoji", KeyCode.SWITCH_TO_MEDIA_CONTEXT, KeyType.SYSTEM_GUI),
            key("enter", KeyCode.ENTER, KeyType.ENTER_EDITING),
        )
        val splitTpsGlobe = SplitKeyboardPolicy.splitRow(tpsBottomWithGlobe)
        assertEquals(listOf("123", "globe", "ㄌ", "ㆡ", "ㄙ"), splitTpsGlobe.left.map { it.label })
        assertEquals(listOf("ㆨ", "ㆤ", " ", "emoji", "enter"), splitTpsGlobe.right.map { it.label })
    }

    @Test
    fun `splitRow and solveRowSegment duplicate spacebar on 6-key URL and email bottom rows`() {
        val spec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 1200,
            density = 2.0f,
            smallestScreenWidthDp = 600,
            verticalFold = VerticalFoldBounds(590, 610),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
        )!!
        val dims = KeyboardLayoutSolver.solveKeyDimensions(
            KeyDimensionsInput(
                containerWidth = spec.effectiveKeyAreaWidth,
                keyMarginH = 6,
                keyMarginV = 9,
                baseKeyHeight = 76f,
                isLandscape = false,
                keyHeightScale = 1.0f,
                isSplit = true,
                compactLandscapeHeight = false,
            ),
        )

        for (variationKey in listOf("/", "@")) {
            val row = listOf(
                key("123", KeyCode.VIEW_SYMBOLS, KeyType.SYSTEM_GUI),
                key("globe", KeyCode.LANGUAGE_SWITCH, KeyType.SYSTEM_GUI),
                key(variationKey),
                key("emoji", KeyCode.SWITCH_TO_MEDIA_CONTEXT, KeyType.SYSTEM_GUI),
                spaceKey(),
                key("enter", KeyCode.ENTER, KeyType.ENTER_EDITING),
            )
            val split = SplitKeyboardPolicy.splitRow(row)
            assertEquals(listOf("123", "globe", variationKey, "emoji", " "), split.left.map { it.label })
            assertEquals(listOf(" ", "enter"), split.right.map { it.label })

            val leftSpecs = solveRowSegment(
                row = split.left,
                segmentWidth = spec.leftHalfWidth,
                segmentOffsetX = 0,
                rootWidth = 1200,
                align = RowSegmentAlign.START,
                stretchFirstToEdge = true,
                stretchLastToEdge = false,
                keyDimensions = dims,
                keyboardLayoutType = "phahTaigi",
                mode = KeyboardMode.CHARACTERS,
            )
            val rightSpecs = solveRowSegment(
                row = split.right,
                segmentWidth = spec.rightHalfWidth,
                segmentOffsetX = spec.rightHalfOffsetX,
                rootWidth = 1200,
                align = RowSegmentAlign.END,
                stretchFirstToEdge = false,
                stretchLastToEdge = true,
                keyDimensions = dims,
                keyboardLayoutType = "phahTaigi",
                mode = KeyboardMode.CHARACTERS,
            )

            assertEquals(spec.leftHalfWidth, leftSpecs.last().hitRight)
            assertEquals(spec.rightHalfOffsetX, rightSpecs.first().hitLeft)
            assertEquals(1200, rightSpecs.last().hitRight)
            for (specs in listOf(leftSpecs, rightSpecs)) {
                for (i in specs.indices) {
                    assertTrue("width must be > 0", specs[i].width > 0)
                    if (i > 0) {
                        assertTrue(specs[i - 1].keyLeft + specs[i - 1].width <= specs[i].keyLeft)
                        assertEquals(specs[i - 1].hitRight, specs[i].hitLeft)
                    }
                }
            }
        }
    }

    @Test
    fun `splitRow handles empty row`() {
        val split = SplitKeyboardPolicy.splitRow(emptyList())
        assertTrue(split.left.isEmpty())
        assertTrue(split.right.isEmpty())
    }

    // --- useCompactLandscapeHeight ---

    @Test
    fun `useCompactLandscapeHeight keeps full height only on tall split screens`() {
        assertFalse(SplitKeyboardPolicy.useCompactLandscapeHeight(isLandscape = false, isSplit = false, screenHeightDp = 400))
        assertTrue(SplitKeyboardPolicy.useCompactLandscapeHeight(isLandscape = true, isSplit = false, screenHeightDp = 864))
        assertFalse(SplitKeyboardPolicy.useCompactLandscapeHeight(isLandscape = true, isSplit = true, screenHeightDp = 864))
        assertTrue(SplitKeyboardPolicy.useCompactLandscapeHeight(isLandscape = true, isSplit = true, screenHeightDp = 420))
    }

    // --- solveRowSegment ---

    @Test
    fun `solveRowSegment places halves flush outer edges with dead center gap`() {
        val spec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 2106,
            density = 2.4375f,
            smallestScreenWidthDp = 864,
            verticalFold = VerticalFoldBounds(1053, 1053),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
        )!!
        val dims = KeyboardLayoutSolver.solveKeyDimensions(
            KeyDimensionsInput(
                containerWidth = spec.effectiveKeyAreaWidth,
                keyMarginH = 7,
                keyMarginV = 11,
                baseKeyHeight = 93f,
                isLandscape = true,
                keyHeightScale = 1.0f,
                isSplit = true,
                compactLandscapeHeight = false,
            ),
        )
        val homeRow = "asdfghjkl".map { key(it.toString()) }
        val split = SplitKeyboardPolicy.splitRow(homeRow)

        val leftSpecs = solveRowSegment(
            row = split.left,
            segmentWidth = spec.leftHalfWidth,
            segmentOffsetX = 0,
            rootWidth = 2106,
            align = RowSegmentAlign.START,
            stretchFirstToEdge = true,
            stretchLastToEdge = false,
            keyDimensions = dims,
            keyboardLayoutType = "qwerty",
            mode = KeyboardMode.CHARACTERS,
        )
        val rightSpecs = solveRowSegment(
            row = split.right,
            segmentWidth = spec.rightHalfWidth,
            segmentOffsetX = spec.rightHalfOffsetX,
            rootWidth = 2106,
            align = RowSegmentAlign.END,
            stretchFirstToEdge = false,
            stretchLastToEdge = true,
            keyDimensions = dims,
            keyboardLayoutType = "qwerty",
            mode = KeyboardMode.CHARACTERS,
        )

        // Left half starts flush at 0; outer first key stretches hitLeft to 0; inner key does not stretch
        assertTrue(leftSpecs.first().isFirstInRow)
        assertEquals(0, leftSpecs.first().hitLeft)
        assertEquals(7, leftSpecs.first().keyLeft)
        assertFalse(leftSpecs.last().isLastInRow)
        assertTrue(leftSpecs.last().hitRight <= spec.leftHalfWidth)

        // Right half (5 keys with duplicated 'g') sits flush right against 2106; inner key leaves center gap dead
        assertFalse(rightSpecs.first().isFirstInRow)
        assertTrue(rightSpecs.first().hitLeft >= spec.rightHalfOffsetX)
        assertTrue(rightSpecs.last().isLastInRow)
        assertEquals(2106, rightSpecs.last().hitRight)
    }

    @Test
    fun `solveRowSegment flex-grows both split spacebars and avoids overlap on crowded bottom row`() {
        val spec = SplitKeyboardPolicy.resolveSplitSpec(
            containerWidthPx = 1200,
            density = 2.0f,
            smallestScreenWidthDp = 600,
            verticalFold = VerticalFoldBounds(590, 610),
            isSplitEnabled = true,
            oneHandedMode = OneHandedMode.OFF,
            mode = KeyboardMode.CHARACTERS,
        )!!
        val dims = KeyboardLayoutSolver.solveKeyDimensions(
            KeyDimensionsInput(
                containerWidth = spec.effectiveKeyAreaWidth,
                keyMarginH = 6,
                keyMarginV = 9,
                baseKeyHeight = 76f,
                isLandscape = false,
                keyHeightScale = 1.0f,
                isSplit = true,
                compactLandscapeHeight = false,
            ),
        )
        val crowdedBottom = listOf(
            key("123", KeyCode.VIEW_SYMBOLS, KeyType.SYSTEM_GUI),
            key("globe", KeyCode.LANGUAGE_SWITCH, KeyType.SYSTEM_GUI),
            key(","),
            key("emoji", KeyCode.SWITCH_TO_MEDIA_CONTEXT, KeyType.SYSTEM_GUI),
            spaceKey(),
            key("-"),
            key("translate", KeyCode.TRANSLATE, KeyType.FUNCTION),
            key("enter", KeyCode.ENTER, KeyType.ENTER_EDITING),
        )
        val split = SplitKeyboardPolicy.splitRow(crowdedBottom)

        val leftSpecs = solveRowSegment(
            row = split.left,
            segmentWidth = spec.leftHalfWidth,
            segmentOffsetX = 0,
            rootWidth = 1200,
            align = RowSegmentAlign.START,
            stretchFirstToEdge = true,
            stretchLastToEdge = false,
            keyDimensions = dims,
            keyboardLayoutType = "qwerty",
            mode = KeyboardMode.CHARACTERS,
        )
        val rightSpecs = solveRowSegment(
            row = split.right,
            segmentWidth = spec.rightHalfWidth,
            segmentOffsetX = spec.rightHalfOffsetX,
            rootWidth = 1200,
            align = RowSegmentAlign.END,
            stretchFirstToEdge = false,
            stretchLastToEdge = true,
            keyDimensions = dims,
            keyboardLayoutType = "qwerty",
            mode = KeyboardMode.CHARACTERS,
        )

        // Both halves expand SPACE to fill their exact half widths
        assertEquals(spec.leftHalfWidth, leftSpecs.last().hitRight)
        assertEquals(spec.rightHalfOffsetX, rightSpecs.first().hitLeft)
        assertEquals(1200, rightSpecs.last().hitRight)

        // Every key has positive width and non-overlapping bounds
        for (specs in listOf(leftSpecs, rightSpecs)) {
            for (i in specs.indices) {
                assertTrue("width must be > 0", specs[i].width > 0)
                if (i > 0) {
                    assertTrue(specs[i - 1].keyLeft + specs[i - 1].width <= specs[i].keyLeft)
                    assertEquals(specs[i - 1].hitRight, specs[i].hitLeft)
                }
            }
        }
    }

    // --- nextSplitToggleState ---

    @Test
    fun `nextSplitToggleState toggles split off when active and exits one-handed mode to split`() {
        assertEquals(
            SplitToggleState(OneHandedMode.OFF, isSplitEnabled = false),
            SplitKeyboardPolicy.nextSplitToggleState(OneHandedMode.OFF, isSplitEnabled = true),
        )
        assertEquals(
            SplitToggleState(OneHandedMode.OFF, isSplitEnabled = true),
            SplitKeyboardPolicy.nextSplitToggleState(OneHandedMode.OFF, isSplitEnabled = false),
        )
        assertEquals(
            SplitToggleState(OneHandedMode.OFF, isSplitEnabled = true),
            SplitKeyboardPolicy.nextSplitToggleState(OneHandedMode.LEFT, isSplitEnabled = true),
        )
        assertEquals(
            SplitToggleState(OneHandedMode.OFF, isSplitEnabled = true),
            SplitKeyboardPolicy.nextSplitToggleState(OneHandedMode.RIGHT, isSplitEnabled = false),
        )
    }

    // --- shared invariant constants ---

    // INVARIANT_split_keyboard_eligibility
    // INVARIANT_split_keyboard_gap_geometry
    @Test
    fun `split constants and preference key match iOS`() {
        assertEquals(600f, SplitKeyboardPolicy.MIN_SPLIT_CONTAINER_WIDTH_DP)
        assertEquals(600, SplitKeyboardPolicy.LARGE_SCREEN_SW_DP)
        assertEquals(0.18f, SplitKeyboardPolicy.MIN_SPLIT_GAP_FRACTION)
        assertEquals(96f, SplitKeyboardPolicy.MIN_SPLIT_GAP_DP)
        assertEquals(300f, SplitKeyboardPolicy.MAX_SPLIT_HALF_WIDTH_DP)
        assertEquals(180f, SplitKeyboardPolicy.MIN_SPLIT_HALF_WIDTH_DP)
        assertEquals(4, SplitKeyboardPolicy.MIN_SPACE_REPEAT_INDEX)
        assertEquals("keyboard__split_keyboard_enabled", PreferenceKeys.SPLIT_KEYBOARD_ENABLED.name)
    }
}
