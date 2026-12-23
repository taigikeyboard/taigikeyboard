package com.siansiansu.taigikeyboard.engine

import com.siansiansu.taigikeyboard.engine.proto.AppConfig
import com.siansiansu.taigikeyboard.ime.settings.CandidateDisplayMode
import com.siansiansu.taigikeyboard.ime.settings.PojMarkerOptions
import com.siansiansu.taigikeyboard.ime.settings.StubEngineSettings
import com.siansiansu.taigikeyboard.ime.settings.SyllableSeparator
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import com.siansiansu.taigikeyboard.engine.proto.CandidateDisplayMode as ProtoCandidateDisplayMode
import com.siansiansu.taigikeyboard.engine.proto.SyllableSeparator as ProtoSyllableSeparator

/**
 * The wire config every request carries: what [appConfig] and the composing
 * projection [continuousAppConfig] put on each field. Mirrors iOS
 * `RustEngineBridgeAppConfigTests`; the builder only builds a proto, so no
 * engine is needed.
 */
class EngineAppConfigTest {
    // The TPS layout goes out as "tps" with the swap and Syllable Separator as stored — the engine
    // applies the TPS fold itself (`AppConfig::renders_hanji_first` / `rendered_syllable_joiner`).
    @Test
    fun continuousAppConfig_tpsLayout_sendsTpsWithTheStoredFlags() {
        val settings = StubEngineSettings(
            inputMode = "tps",
            isHanjiFirst = false,
            syllableSeparator = SyllableSeparator.NONE,
            isTpsOrMappedToER = true,
        )

        val config = continuousAppConfig(settings)

        assertEquals("tps", config.inputMode)
        assertFalse("the swap goes out unfolded; the engine reads tps as Hanji-first", config.isHanjiFirst)
        assertEquals(
            "the separator goes out as stored; the engine exempts tps",
            ProtoSyllableSeparator.SYLLABLE_SEPARATOR_NONE,
            config.syllableSeparator,
        )
        assertTrue("the or→er dialect switch rides the config", config.tpsOrMapsToEr)
    }

    @Test
    fun continuousAppConfig_romanizationModes_forwardEverySetting() {
        for (mode in listOf("tl", "poj", "english")) {
            val settings = StubEngineSettings(
                inputMode = mode,
                candidateDisplayMode = CandidateDisplayMode.COMBINED,
                isHanjiFirst = true,
                isOutputBothScripts = true,
                syllableSeparator = SyllableSeparator.SPACE,
                pojMarkerOptions = PojMarkerOptions(
                    isDoubleTapOOEnabled = true,
                    isDoubleTapNNEnabled = true,
                    isNasalMarkerUppercaseEnabled = false,
                ),
            )

            val config = continuousAppConfig(settings)

            assertEquals(mode, config.inputMode)
            assertTrue(mode, config.isHanjiFirst)
            assertTrue(mode, config.outputBothScripts)
            assertEquals(mode, ProtoCandidateDisplayMode.CANDIDATE_DISPLAY_MODE_COMBINED, config.candidateDisplayMode)
            assertEquals(mode, ProtoSyllableSeparator.SYLLABLE_SEPARATOR_SPACE, config.syllableSeparator)
            assertTrue(mode, config.ooDoubletapEnabled)
            assertTrue(mode, config.nnDoubletapEnabled)
            assertTrue("$mode: ⁿ becomes ᴺ OFF is inverted on the wire", config.forceLowercaseNasalMarker)
            assertFalse(mode, config.tpsOrMapsToEr)
        }
    }

    // #772: every composing op carries the dictionary switches, so the nailed-join
    // compound oracle filters by them (an absent field would read as every source on).
    @Test
    fun continuousAppConfig_carriesTheDictionarySwitches() {
        val config = continuousAppConfig(StubEngineSettings(isTaiHuaDictEnabled = false))

        assertTrue(config.hasDictionarySources())
        assertFalse(config.dictionarySources.taihoa)
        assertTrue(config.dictionarySources.kautian)
        assertTrue(config.dictionarySources.hasKautianSubcollections())
    }

    // Nextword and case transform pass only what they read; the rest keeps the proto defaults.
    @Test
    fun appConfig_unpassedFields_keepTheProtoDefaults() {
        val config = appConfig("tps", isHanjiFirst = true)

        assertFalse(config.hasDictionarySources())

        assertEquals("tps", config.inputMode)
        assertTrue(config.isHanjiFirst)
        assertFalse(config.ooDoubletapEnabled)
        assertFalse(config.nnDoubletapEnabled)
        assertFalse(config.forceLowercaseNasalMarker)
        assertFalse(config.outputBothScripts)
        assertEquals(ProtoCandidateDisplayMode.CANDIDATE_DISPLAY_MODE_SIDE_BY_SIDE, config.candidateDisplayMode)
        assertEquals(ProtoSyllableSeparator.SYLLABLE_SEPARATOR_HYPHEN, config.syllableSeparator)
        assertFalse(config.tpsOrMapsToEr)
        assertFalse(config.khinsiannInHanji)
        assertFalse(config.hanLoMixed)
        assertFalse(config.autoSpaceEnabled)
        assertFalse(config.hanLoAutoSpaceEnabled)
        assertFalse(config.hanLoInWordHyphenEnabled)
    }

    @Test
    fun continuousAppConfig_forwardsKhinsiannInHanji() {
        val backing = StubEngineSettings()
        assertFalse(continuousAppConfig(backing).khinsiannInHanji)
        backing.isKhinsiannInHanjiEnabled = true
        assertTrue(continuousAppConfig(backing).khinsiannInHanji)
    }

    @Test
    fun continuousAppConfig_forwardsHanLoMixed() {
        val backing = StubEngineSettings()
        assertFalse(continuousAppConfig(backing).hanLoMixed)
        backing.isHanLoMixedEnabled = true
        assertTrue(continuousAppConfig(backing).hanLoMixed)
    }

    @Test
    fun continuousAppConfig_forwardsAutoSpaceCascadeIncludingUnderTps() {
        val backing = StubEngineSettings()
        val initial = continuousAppConfig(backing)
        assertFalse(initial.autoSpaceEnabled)
        assertFalse(initial.hanLoAutoSpaceEnabled)
        assertFalse(initial.hanLoInWordHyphenEnabled)

        backing.isAutoSpaceEnabled = true
        backing.isHanLoAutoSpaceEnabled = true
        backing.isHanLoInWordHyphenEnabled = true
        for (mode in listOf("tl", "poj", "tps", "english")) {
            backing.inputMode = mode
            val cfg = continuousAppConfig(backing)
            assertTrue(mode, cfg.autoSpaceEnabled)
            assertTrue(mode, cfg.hanLoAutoSpaceEnabled)
            assertTrue(mode, cfg.hanLoInWordHyphenEnabled)
        }
    }

    // An unknown stored mode keeps each path's historical reading: composing TL, nextword POJ.
    @Test
    fun engineInputMode_passesTheFourModes_andMapsAnyOtherValueToTheFallback() {
        for (mode in listOf("tl", "poj", "tps", "english")) {
            assertEquals(mode, engineInputMode(mode, unknownAs = "poj"))
        }
        assertEquals("tl", engineInputMode("klingon", unknownAs = "tl"))
        assertEquals("poj", engineInputMode("", unknownAs = "poj"))
        assertEquals("tl", continuousAppConfig(StubEngineSettings(inputMode = "klingon")).inputMode)
    }

    /** The case ops send only the nasal-marker switch, inverted on the wire as in `appConfig`. */
    @Test
    fun caseAppConfig_carriesOnlyTheInvertedNasalMarkerSwitch() {
        assertTrue(
            "ⁿ becomes ᴺ OFF is inverted on the wire",
            caseAppConfig(isNasalMarkerUppercaseEnabled = false).forceLowercaseNasalMarker,
        )
        assertEquals(AppConfig.getDefaultInstance(), caseAppConfig(isNasalMarkerUppercaseEnabled = true))
    }
}
