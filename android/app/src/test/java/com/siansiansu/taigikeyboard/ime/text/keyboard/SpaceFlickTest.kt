package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.ime.text.keyboard.SpaceFlickTracker.Phase
import com.siansiansu.taigikeyboard.ime.text.keyboard.SpaceFlickTracker.TouchOutcome
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

// Pins the Android space-bar flick classifier, tracker, and switch helper
// (docs/architecture/behavioral-invariants.md §65).
class SpaceFlickTest {
    private val minTravelPx = 40f
    private val startX = 100f
    private val startY = 20f

    private fun trackerStartedOnSpaceBar(minTravel: Float = minTravelPx): SpaceFlickTracker =
        SpaceFlickTracker(minTravel).apply {
            assertTrue(begin(isOnSpaceBar = true, isAllowed = true, x = startX, y = startY, timeMs = 0L))
        }

    // INVARIANT_space_flick_gesture_thresholds (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `INVARIANT_space_flick_gesture_thresholds classifies quick horizontal flicks`() {
        assertTrue(SpaceFlick.isFlick(startX, startY, startX + 60f, startY, 120L, minTravelPx))
        assertTrue(SpaceFlick.isFlick(startX, startY, startX - 60f, startY, 120L, minTravelPx))
        assertTrue(SpaceFlick.isFlick(startX, startY, startX + minTravelPx, startY, 100L, minTravelPx))
        assertTrue(SpaceFlick.isFlick(startX, startY, startX - 80f, startY, SpaceFlick.MAXIMUM_DURATION_MS, minTravelPx))
        assertTrue(SpaceFlick.isFlick(startX, startY, startX + 60f, startY - 20f, 100L, minTravelPx))
    }

    // INVARIANT_space_flick_gesture_thresholds (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `INVARIANT_space_flick_gesture_thresholds rejects taps, short slides, slow drags, and vertical moves`() {
        // Tap / tiny jitter
        assertFalse(SpaceFlick.isFlick(startX, startY, startX, startY, 80L, minTravelPx))
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 6f, startY + 2f, 80L, minTravelPx))
        // Just short of minimum travel
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + minTravelPx - 1f, startY, 100L, minTravelPx))
        assertFalse(SpaceFlick.isFlick(startX, startY, startX - minTravelPx + 1f, startY, 100L, minTravelPx))
        // Slow drags past duration limit
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 120f, startY, 800L, minTravelPx))
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 120f, startY, SpaceFlick.MAXIMUM_DURATION_MS + 1L, minTravelPx))
        // Mostly vertical moves
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 45f, startY - 60f, 100L, minTravelPx))
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 45f, startY + 30f, 100L, minTravelPx))
        // Invalid duration / threshold
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 60f, startY, -1L, minTravelPx))
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 60f, startY, 100L, 0f))
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 60f, startY, 100L, -10f))
    }

    // INVARIANT_space_flick_gesture_thresholds (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `INVARIANT_space_flick_gesture_thresholds preserves fractional density scaling without truncation`() {
        val scaledMinTravelPx = SpaceFlick.MINIMUM_TRAVEL_DP * 2.625f
        assertEquals(105f, scaledMinTravelPx, 0f)
        assertFalse(SpaceFlick.isFlick(startX, startY, startX + 104.5f, startY, 100L, scaledMinTravelPx))
        assertTrue(SpaceFlick.isFlick(startX, startY, startX + 105f, startY, 100L, scaledMinTravelPx))
    }

    // INVARIANT_space_flick_toggled_mode (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `INVARIANT_space_flick_toggled_mode switches between English and last Taigi mode`() {
        assertEquals("english", SpaceFlick.toggledMode(current = "tl", lastTaigi = "poj"))
        assertEquals("english", SpaceFlick.toggledMode(current = "poj", lastTaigi = "tl"))
        assertEquals("english", SpaceFlick.toggledMode(current = "tps", lastTaigi = "tl"))

        assertEquals("tl", SpaceFlick.toggledMode(current = "english", lastTaigi = "tl"))
        assertEquals("poj", SpaceFlick.toggledMode(current = "english", lastTaigi = "poj"))
        assertEquals("tps", SpaceFlick.toggledMode(current = "english", lastTaigi = "tps"))

        assertEquals("tl", SpaceFlick.toggledMode(current = "english", lastTaigi = "english"))
        assertEquals("tl", SpaceFlick.toggledMode(current = "english", lastTaigi = ""))
        assertEquals("tl", SpaceFlick.toggledMode(current = "english", lastTaigi = "unknown"))
    }

    // INVARIANT_space_flick_blocked_under_panel (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `INVARIANT_space_flick_blocked_under_panel prevents flick tracking and switching`() {
        val tracker = SpaceFlickTracker(minTravelPx)
        assertFalse(tracker.begin(isOnSpaceBar = true, isAllowed = false, x = startX, y = startY, timeMs = 0L))
        assertEquals(Phase.IDLE, tracker.phase)
        assertFalse(tracker.move(startX + 80f, startY, 100L))
        assertEquals(TouchOutcome.SPACE, tracker.end(startX + 80f, startY, 120L, isAllowed = true))

        // Overlay opens mid-touch: end must not emit FLICK.
        val midTouch = trackerStartedOnSpaceBar()
        assertTrue(midTouch.move(startX + 60f, startY, 80L))
        assertEquals(TouchOutcome.SPACE, midTouch.end(startX + 60f, startY, 120L, isAllowed = false))

        // Switch helper short-circuits when an overlay is open.
        val events = mutableListOf<String>()
        val switched =
            performSpaceFlickSwitch(
                isOverlayOpen = true,
                isComposing = true,
                commitCompositionWithoutSpace = { events += "commit" },
                clearCandidates = { events += "clear" },
                currentInputMode = "tl",
                lastTaigiInputMode = "tl",
                setInputMode = { events += "mode:$it" },
            )
        assertFalse(switched)
        assertTrue(events.isEmpty())
    }

    // INVARIANT_space_flick_mutual_exclusion (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `INVARIANT_space_flick_mutual_exclusion resolves every touch to space, flick, or none`() {
        // Tap -> SPACE
        val tap = trackerStartedOnSpaceBar()
        assertFalse(tap.move(startX + 4f, startY, 50L))
        assertEquals(Phase.PENDING, tap.phase)
        assertEquals(TouchOutcome.SPACE, tap.end(startX + 4f, startY, 90L))
        assertEquals(Phase.IDLE, tap.phase)

        // Quick flick -> FLICK (arms only once)
        val flick = trackerStartedOnSpaceBar()
        assertFalse(flick.move(startX - 20f, startY, 40L))
        assertTrue(flick.move(startX - 45f, startY, 80L))
        assertEquals(Phase.ARMED, flick.phase)
        assertFalse(flick.move(startX - 70f, startY, 100L))
        assertEquals(TouchOutcome.FLICK, flick.end(startX - 70f, startY, 120L))

        // Fast lift past travel without prior MOVE -> FLICK (Android owns UP before dispatch)
        val fastLift = trackerStartedOnSpaceBar()
        assertEquals(TouchOutcome.FLICK, fastLift.end(startX + 55f, startY, 100L))

        // Armed then returned inside key -> SPACE
        val cameBack = trackerStartedOnSpaceBar()
        assertTrue(cameBack.move(startX + 50f, startY, 100L))
        assertEquals(TouchOutcome.SPACE, cameBack.end(startX + 3f, startY, 200L))

        // Armed then held past duration limit inside key -> NONE (no stray space on slow drag)
        val heldLong = trackerStartedOnSpaceBar()
        assertTrue(heldLong.move(startX + 50f, startY, 100L))
        assertEquals(TouchOutcome.NONE, heldLong.end(startX + 90f, startY, 900L))

        // Near-edge horizontal drift completing a flick -> FLICK
        val edgeFlick = trackerStartedOnSpaceBar()
        assertFalse(edgeFlick.move(startX + 25f, startY, 40L, driftedOffKey = true))
        assertTrue(edgeFlick.hasDriftedOffKey)
        assertTrue(edgeFlick.move(startX + 50f, startY, 80L, driftedOffKey = true))
        assertEquals(TouchOutcome.FLICK, edgeFlick.end(startX + 55f, startY, 120L))

        // Horizontal drift stopping short of flick -> NONE
        val shortDrift = trackerStartedOnSpaceBar()
        assertFalse(shortDrift.move(startX + 25f, startY, 40L, driftedOffKey = true))
        assertEquals(TouchOutcome.NONE, shortDrift.end(startX + 30f, startY, 120L))

        // Slightly slanted flick triggering vertical drift -> FLICK
        val slantedFlick = trackerStartedOnSpaceBar()
        assertTrue(slantedFlick.move(startX + 60f, startY - 20f, 80L, driftedOffKey = true))
        assertEquals(TouchOutcome.FLICK, slantedFlick.end(startX + 65f, startY - 20f, 120L))

        // Vertical drag off key -> NONE
        val verticalCancel = trackerStartedOnSpaceBar()
        assertFalse(verticalCancel.move(startX + 5f, startY - 50f, 80L, driftedOffKey = true))
        assertEquals(TouchOutcome.NONE, verticalCancel.end(startX + 5f, startY - 60f, 120L))

        // Long-press already fired -> NONE
        val longPress = trackerStartedOnSpaceBar()
        assertEquals(TouchOutcome.NONE, longPress.end(startX + 60f, startY, 120L, isBlockedByLongPress = true))

        // Real long-press sequence: cancel() then blocked end() -> NONE
        val longPressCancelled = trackerStartedOnSpaceBar()
        assertTrue(longPressCancelled.move(startX + 50f, startY, 100L))
        longPressCancelled.cancel()
        assertEquals(Phase.IDLE, longPressCancelled.phase)
        assertEquals(TouchOutcome.NONE, longPressCancelled.end(startX + 60f, startY, 350L, isBlockedByLongPress = true))

        // Unblocked cancel() clears armed phase so end() never returns FLICK
        val cancelled = trackerStartedOnSpaceBar()
        assertTrue(cancelled.move(startX + 50f, startY, 100L))
        cancelled.cancel()
        assertEquals(Phase.IDLE, cancelled.phase)
        assertEquals(TouchOutcome.SPACE, cancelled.end(startX + 60f, startY, 120L))

        // Multi-touch handoff: rollover and in-time armed commit Space; drift and armed-past-limit do not.
        val rollover = trackerStartedOnSpaceBar()
        assertTrue(rollover.shouldCommitSpaceOnInterrupt(80L))
        assertTrue(rollover.move(startX + 50f, startY, 100L))
        assertTrue(rollover.shouldCommitSpaceOnInterrupt(SpaceFlick.MAXIMUM_DURATION_MS))
        assertFalse(rollover.shouldCommitSpaceOnInterrupt(SpaceFlick.MAXIMUM_DURATION_MS + 1L))
        val driftedInterrupt = trackerStartedOnSpaceBar()
        assertFalse(driftedInterrupt.move(startX + 20f, startY, 80L, driftedOffKey = true))
        assertFalse(driftedInterrupt.shouldCommitSpaceOnInterrupt(90L))

        // Long-press cursor-hold helpers.
        val windowTracker = trackerStartedOnSpaceBar()
        assertFalse(windowTracker.isPastFlickWindow(SpaceFlick.MAXIMUM_DURATION_MS))
        assertTrue(windowTracker.isPastFlickWindow(SpaceFlick.MAXIMUM_DURATION_MS + 1L))
        assertTrue(windowTracker.isHorizontalFromStart(startX + 30f, startY - 10f))
        assertFalse(windowTracker.isHorizontalFromStart(startX + 20f, startY - 20f))
        assertFalse(windowTracker.isHorizontalFromStart(startX + 10f, startY - 30f))
        windowTracker.cancel()
        assertFalse(windowTracker.isPastFlickWindow(SpaceFlick.MAXIMUM_DURATION_MS + 1L))
    }

    // INVARIANT_space_flick_commits_without_space (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `INVARIANT_space_flick_commits_without_space commits before clearing and switching`() {
        for (mode in listOf("tl", "poj", "tps")) {
            val events = mutableListOf<String>()
            val switched =
                performSpaceFlickSwitch(
                    isOverlayOpen = false,
                    isComposing = true,
                    commitCompositionWithoutSpace = { events += "commit" },
                    clearCandidates = { events += "clear" },
                    currentInputMode = mode,
                    lastTaigiInputMode = mode,
                    setInputMode = { events += "mode:$it" },
                )
            assertTrue(switched)
            assertEquals(listOf("commit", "clear", "mode:english"), events)
        }

        val idleEvents = mutableListOf<String>()
        val idleSwitched =
            performSpaceFlickSwitch(
                isOverlayOpen = false,
                isComposing = false,
                commitCompositionWithoutSpace = { idleEvents += "commit" },
                clearCandidates = { idleEvents += "clear" },
                currentInputMode = "english",
                lastTaigiInputMode = "poj",
                setInputMode = { idleEvents += "mode:$it" },
            )
        assertTrue(idleSwitched)
        assertEquals(listOf("mode:poj"), idleEvents)
    }
}
