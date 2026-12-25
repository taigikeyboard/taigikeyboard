package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import org.junit.Assert.assertEquals
import org.junit.Test

/** The symbol page opens with a digit row while the GoodTaigi grid is on. Mirrors iOS GoodTaigiDigitRowTests. */
class GoodTaigiDigitRowTest {
    private val digits = "1234567890".map { KeyData(it.code, label = it.toString()) }
    private val symbols = KeyboardLayoutData(
        KeyboardMode.SYMBOLS,
        "symbols",
        "ltr",
        rows = List(5) { listOf(KeyData('/'.code, label = "/")) },
        digitRow = digits,
    )

    @Test
    fun symbolPage_opensWithTheDigitsOnlyWhileTheGridIsOnAndWhole() {
        assertEquals(listOf(digits) + symbols.rows, symbols.withGoodTaigiDigitRow("1", isSplit = false).rows)
        assertEquals(symbols, symbols.withGoodTaigiDigitRow("0", isSplit = false))
        assertEquals(symbols, symbols.withGoodTaigiDigitRow("1", isSplit = true))
        val otherPage = symbols.copy(digitRow = emptyList())
        assertEquals(otherPage, otherPage.withGoodTaigiDigitRow("1", isSplit = false))
    }

    @Test
    fun fittingRows_keepsTheHeight() {
        for (keyHeight in 40..160) {
            val dimensions = KeyDimensions(
                desiredKeyWidth = 90,
                desiredKeyHeight = keyHeight,
                smartbarHeightFactor = 1f,
                containerWidth = 1080,
                keyMarginH = 6,
                keyMarginV = 7,
                isLandscape = false,
            )
            val (fitted, leftover) = dimensions.fittingRows(6, 5)
            assertEquals(goodTaigiGridHeight(5, dimensions), goodTaigiGridHeight(6, fitted) + leftover)
            assertEquals(dimensions to 0, dimensions.fittingRows(5, 5))
        }
    }
}
