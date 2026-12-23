package com.siansiansu.taigikeyboard.ime.text.candidates

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The highlight moves along the strip, which scrolls only to show a candidate that is cut off or out of view. */
@RunWith(AndroidJUnit4::class)
class CandidateStripRevealTest {
    @get:Rule
    val rule = createComposeRule()

    private val list = LazyListState()

    /** Ten items of 100 dp in a strip of 250 dp: 0 and 1 show whole, 2 by half. */
    private fun setStrip(itemWidth: Int = 100) {
        rule.setContent {
            LazyRow(Modifier.width(250.dp).height(40.dp), state = list) {
                items(10) { Box(Modifier.width(itemWidth.dp).fillMaxHeight()) }
            }
        }
    }

    /** How far the strip has scrolled after revealing [index], in dp. */
    private fun scrolledTo(
        index: Int,
        itemWidth: Int = 100,
    ): Float {
        rule.runOnIdle { runBlocking { list.reveal(index) } }
        return rule.runOnIdle { list.firstVisibleItemIndex * itemWidth + list.firstVisibleItemScrollOffset / rule.density.density }
    }

    @Test
    fun aCandidateInView_leavesTheStripAlone() {
        setStrip()
        assertEquals(0f, scrolledTo(1), 1f)
    }

    @Test
    fun aCandidateCutOffAtTheEnd_scrollsByTheHiddenPart() {
        setStrip()
        // Item 2 ends at 300, the strip at 250.
        assertEquals(50f, scrolledTo(2), 1f)
        assertEquals(150f, scrolledTo(3), 1f)
    }

    @Test
    fun aCandidateOutOfView_stopsAtTheEndItCameFrom() {
        setStrip()
        // Item 7 ends at 800.
        assertEquals(550f, scrolledTo(7), 1f)
        // Item 5 starts at 500, left of the strip's 550.
        assertEquals(500f, scrolledTo(5), 1f)
    }

    @Test
    fun theFirstCandidate_returnsToTheStart() {
        setStrip()
        scrolledTo(9)
        assertEquals(0f, scrolledTo(0), 1f)
    }

    @Test
    fun aCandidateWiderThanTheStrip_showsItsStart() {
        setStrip(itemWidth = 400)
        assertEquals(400f, scrolledTo(1, itemWidth = 400), 1f)
    }
}
