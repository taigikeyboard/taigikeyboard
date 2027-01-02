package com.siansiansu.taigikeyboard.ime.text.composing

import android.content.Context
import android.graphics.Bitmap
import android.view.ContextThemeWrapper
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.widget.EditText
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.TaigiKeyboardApplication
import com.siansiansu.taigikeyboard.engine.ContinuousCommitOutcome
import com.siansiansu.taigikeyboard.engine.LetterCase
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.backupExport
import com.siansiansu.taigikeyboard.engine.backupImport
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiResult
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke
import com.siansiansu.taigikeyboard.engine.proto.ResetUserData
import com.siansiansu.taigikeyboard.engine.userDataReset
import com.siansiansu.taigikeyboard.ime.dictionary.TaigiWord
import com.siansiansu.taigikeyboard.ime.settings.CandidateDisplayMode
import com.siansiansu.taigikeyboard.ime.settings.EngineSettings
import com.siansiansu.taigikeyboard.ime.settings.EngineSettingsProvider
import com.siansiansu.taigikeyboard.ime.settings.PojMarkerOptions
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.settings.SyllableSeparator
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateDisplayParams
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateMode
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateStripState
import com.siansiansu.taigikeyboard.ime.text.candidates.TaigiAutocompleteService
import com.siansiansu.taigikeyboard.ime.text.candidates.TaigiCandidateStrip
import com.siansiansu.taigikeyboard.ime.text.candidates.continuousPick
import com.siansiansu.taigikeyboard.ime.text.candidates.isStaleCandidateTap
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiKeys
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyDimensionsInput
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardAppearance
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardLayoutSolver
import com.siansiansu.taigikeyboard.ime.text.keyboard.goodTaigiGridHeight
import com.siansiansu.taigikeyboard.ime.theme.GoodTaigiWheelStyle
import com.siansiansu.taigikeyboard.ime.theme.KeyboardColorSettings
import com.siansiansu.taigikeyboard.ime.theme.ThemeId
import com.siansiansu.taigikeyboard.ime.theme.ThemeResolver
import com.siansiansu.taigikeyboard.ime.theme.getColorFromAttr
import com.siansiansu.taigikeyboard.ime.theme.withNightMode
import com.siansiansu.taigikeyboard.typeface.TypefaceLoader
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

/**
 * Android Emulator E2E tests and visual verification captures for caret-scoped candidates
 * (#1687 / PR #1688), backed by the real `librust_taigi.so` engine, production dictionaries,
 * [ComposingManager], [TaigiAutocompleteService], [TaigiCandidateStrip], [GoodTaigiKeys],
 * and a real [EditText] + [InputConnection].
 *
 * Screenshot writing is disabled by default and enabled only when the instrumentation argument
 * `caret_e2e_screenshots=true` is passed.
 */
@RunWith(AndroidJUnit4::class)
class CaretScopedCandidatesE2eTest {
    @get:Rule
    val rule = createComposeRule()

    private lateinit var app: TaigiKeyboardApplication
    private lateinit var context: Context
    private lateinit var editText: EditText
    private lateinit var ic: InputConnection
    private lateinit var composingManager: ComposingManager
    private lateinit var autocompleteService: TaigiAutocompleteService

    private var savedUserDataBackup: ByteArray? = null
    private var didSnapshotUserData = false
    private var captureState by mutableStateOf(CaptureUiState())

    private val shouldSaveScreenshots: Boolean
        get() = InstrumentationRegistry.getArguments().getString(SCREENSHOT_ARG) == "true"

    @Before
    fun setUp() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        context = instrumentation.targetContext
        app = context.applicationContext as TaigiKeyboardApplication

        val ready = runBlocking { app.compositionRoot.awaitLexiconReady() }
        assertTrue("Production lexicon must finish installing before E2E tests", ready)

        savedUserDataBackup = checkNotNull(RustEngineBridge.backupExport("test")) { "Failed to snapshot user data before test" }
        didSnapshotUserData = true
        resetLearningStores()

        composingManager =
            ComposingManager(
                settingsProvider = object : EngineSettingsProvider {
                    override val current: EngineSettings = TestEngineSettings
                },
                logger = app.compositionRoot.logger,
            )
        composingManager.bumpGeneration()
        autocompleteService =
            TaigiAutocompleteService(
                logger = app.compositionRoot.logger,
                continuousFetcher = composingManager::fetchContinuousCandidates,
            )

        val gridSettings = GridSettings(DEFAULT_GOOD_TAIGI_CONFIG)
        val appearance = ThemeResolver.resolved(ThemeId.DEFAULT, isDark = false, userThemes = emptyList())
        rule.setContent {
            val baseContext = LocalContext.current
            val baseConfig = LocalConfiguration.current
            val lightConfig = remember(baseConfig) { baseConfig.withNightMode(false) }
            val lightContext = remember(baseContext, lightConfig) { baseContext.createConfigurationContext(lightConfig) }
            val themedContext = remember(lightContext) { ContextThemeWrapper(lightContext, R.style.KeyboardTheme) }

            CompositionLocalProvider(
                LocalContext provides lightContext,
                LocalConfiguration provides lightConfig,
            ) {
                CaptureRoot(
                    state = captureState,
                    gridSettings = gridSettings,
                    themedContext = themedContext,
                    colorSettings = appearance.colors,
                    candidateTextSizeScale = appearance.candidateTextSizeScale,
                    keyHeightScale = appearance.keyHeightScale,
                    keyFontSizeScale = appearance.keyFontSizeScale,
                    keyCornerRadius = appearance.keyCornerRadius,
                    keyBorderWidth = appearance.keyBorderWidth,
                    keyShadowIntensity = appearance.keyShadowIntensity,
                    onEditTextCreated = { created ->
                        editText = created
                    },
                )
            }
        }

        rule.runOnIdle {
            editText.requestFocus()
            ic = checkNotNull(editText.onCreateInputConnection(EditorInfo()))
        }
    }

    @After
    fun tearDown() {
        rule.runOnIdle {
            if (::composingManager.isInitialized && ::ic.isInitialized) {
                composingManager.reset(ic)
                composingManager.bumpGeneration()
            }
        }
        if (didSnapshotUserData) {
            resetLearningStores()
            savedUserDataBackup?.let { backup ->
                checkNotNull(RustEngineBridge.backupImport(backup)) { "Failed to restore user data after test" }
            }
            savedUserDataBackup = null
            didSnapshotUserData = false
        }
    }

    @Test
    fun caretScopedCandidates_walkthroughAndScreenshots() {
        val outputDir = File(context.filesDir, OUTPUT_DIRECTORY)
        if (shouldSaveScreenshots) {
            outputDir.deleteRecursively()
            outputDir.mkdirs()
        }

        // 1/7: `guabeh|` (caret at end, full tail candidates visible).
        typeRaw("guabeh")
        val fullTail = fetchCandidates()
        rule.runOnIdle {
            assertEquals("guabeh", composingManager.rawInput.value)
            assertEquals("guabeh", composingManager.displayText.value)
            assertEquals(6, composingManager.rawCaretBytes)
            assertEquals(6, composingManager.engineCaretUtf16)
            assertEquals(6, composingManager.composingCaretUtf16)
            assertEquals("guabeh", editText.text.toString())
            assertEquals(6, editText.selectionStart)
            assertTrue("expected non-empty full-tail candidates", fullTail.isNotEmpty())
            assertTrue("expected listingToken on full-tail candidates", fullTail.all { it.listingToken() != null })
        }
        updateAndCapture(
            stepLabel = "1/7 · Full tail (guabeh|)",
            candidates = fullTail,
            fileName = "android-1-full-tail.png",
            outputDir = outputDir,
        )

        // 2/7: `gua|beh` (caret moved left 3 steps, candidates scoped to `gua`).
        moveCaretSteps(right = false, count = 3)
        val prefixWords = fetchCandidates()
        rule.runOnIdle {
            assertEquals("guabeh", composingManager.rawInput.value)
            assertEquals(3, composingManager.rawCaretBytes)
            assertEquals(3, composingManager.engineCaretUtf16)
            assertEquals(3, composingManager.composingCaretUtf16)
            assertEquals(3, editText.selectionStart)
            assertTrue("expected 我 or 外 in gua|beh candidates: ${prefixWords.hanjiList()}", prefixWords.any { it.hanji == "我" || it.hanji == "外" })
            assertTrue("expected 我 in gua|beh candidates: ${prefixWords.hanjiList()}", prefixWords.any { it.hanji == "我" })
            assertFalse("did not expect 欲 in gua|beh candidates: ${prefixWords.hanjiList()}", prefixWords.any { it.hanji == "欲" })
        }
        updateAndCapture(
            stepLabel = "2/7 · Caret prefix (gua|beh)",
            candidates = prefixWords,
            fileName = "android-2-caret-prefix.png",
            outputDir = outputDir,
        )

        // 3/7: `|guabeh` (caret at 0 with nothing nailed — empty list, no `guabeh` fallback).
        moveCaretSteps(right = false, count = 3)
        val zeroWords = fetchCandidates()
        rule.runOnIdle {
            assertEquals("guabeh", composingManager.rawInput.value)
            assertEquals(0, composingManager.rawCaretBytes)
            assertEquals(0, composingManager.engineCaretUtf16)
            assertEquals(0, composingManager.composingCaretUtf16)
            assertEquals(0, editText.selectionStart)
            assertTrue("expected empty candidate list at |guabeh, got ${zeroWords.map { it.displayText }}", zeroWords.isEmpty())
        }
        updateAndCapture(
            stepLabel = "3/7 · Caret zero (|guabeh)",
            candidates = zeroWords,
            fileName = "android-3-caret-zero.png",
            outputDir = outputDir,
        )

        // 4/7: Move back to `gua|beh`, pick `我` -> `我beh|`, caret jumps to end of `beh`.
        moveCaretSteps(right = true, count = 3)
        val rePrefixWords = fetchCandidates()
        val guaWord = findHanji(rePrefixWords, "我")
        val nailOutcome = commitCandidate(guaWord)
        val nailedTailWords = fetchCandidates()
        rule.runOnIdle {
            assertEquals(ContinuousCommitOutcome.Nailed, nailOutcome)
            assertTrue(composingManager.isComposing())
            assertEquals("beh", composingManager.rawInput.value)
            assertEquals("我beh", composingManager.displayText.value)
            assertEquals(3, composingManager.rawCaretBytes)
            assertEquals(4, composingManager.engineCaretUtf16)
            assertEquals(4, composingManager.composingCaretUtf16)
            assertEquals("我beh", editText.text.toString())
            assertEquals(4, editText.selectionStart)
            assertTrue("expected 欲 in 我beh| candidates: ${nailedTailWords.hanjiList()}", nailedTailWords.any { it.hanji == "欲" })
        }
        updateAndCapture(
            stepLabel = "4/7 · Nailed tail (我beh|)",
            candidates = nailedTailWords,
            fileName = "android-4-nailed-tail.png",
            outputDir = outputDir,
        )

        // 5/7: Move caret to 0 with `我` nailed -> `我|beh`, scoped to LastNailedSegment (`gua`).
        moveCaretSteps(right = false, count = 3)
        val reselectWords = fetchCandidates()
        rule.runOnIdle {
            assertTrue(composingManager.isComposing())
            assertEquals("beh", composingManager.rawInput.value)
            assertEquals("我beh", composingManager.displayText.value)
            assertEquals(0, composingManager.rawCaretBytes)
            assertEquals(1, composingManager.engineCaretUtf16)
            assertEquals(1, composingManager.composingCaretUtf16)
            assertEquals("我beh", editText.text.toString())
            assertEquals(1, editText.selectionStart)
            assertTrue("expected 外 in 我|beh reselect candidates: ${reselectWords.hanjiList()}", reselectWords.any { it.hanji == "外" })
        }
        updateAndCapture(
            stepLabel = "5/7 · Nailed reselect (我|beh)",
            candidates = reselectWords,
            fileName = "android-5-nailed-reselect.png",
            outputDir = outputDir,
        )

        // 7/7: From `我|beh`, reselect `外` -> `外beh|`, pick `欲` -> finalized `外欲`.
        val guaAlt = findHanji(reselectWords, "外")
        val repickOutcome = commitCandidate(guaAlt)
        val afterRepickWords = fetchCandidates()
        rule.runOnIdle {
            assertEquals(ContinuousCommitOutcome.Nailed, repickOutcome)
            assertEquals("beh", composingManager.rawInput.value)
            assertEquals("外beh", composingManager.displayText.value)
            assertEquals(3, composingManager.rawCaretBytes)
            assertEquals(4, composingManager.engineCaretUtf16)
            assertEquals("外beh", editText.text.toString())
            assertEquals(4, editText.selectionStart)
            assertTrue("expected 欲 after reselecting 外: ${afterRepickWords.hanjiList()}", afterRepickWords.any { it.hanji == "欲" })
        }
        val behWord = findHanji(afterRepickWords, "欲")
        val finalOutcome = commitCandidate(behWord)
        val afterFinalize = fetchCandidates()
        rule.runOnIdle {
            assertTrue("expected Finalized outcome, got $finalOutcome", finalOutcome is ContinuousCommitOutcome.Finalized)
            assertFalse(composingManager.isComposing())
            assertEquals("", composingManager.rawInput.value)
            assertEquals("", composingManager.displayText.value)
            assertEquals("外欲", editText.text.toString())
            assertEquals(2, editText.selectionStart)
            assertTrue("expected empty candidate list after finalize", afterFinalize.isEmpty())
            assertEquals("␣", goodTaigiSpaceLegend(raw = "", composing = false))
        }
        updateAndCapture(
            stepLabel = "7/7 · Finalized (外欲)",
            candidates = afterFinalize,
            fileName = "android-7-finalized.png",
            outputDir = outputDir,
        )

        // 6/7: All-nailed empty tail `我|` (`rawInput == ""` and `isComposing == true`).
        rule.runOnIdle {
            editText.setText("")
            editText.setSelection(0)
            composingManager.reset(ic)
        }
        typeRaw("guabeh")
        val allNailedStartWords = fetchCandidates()
        val guaForAllNailed = findHanji(allNailedStartWords, "我")
        val nailAllOutcome = commitCandidate(guaForAllNailed)
        rule.runOnIdle {
            assertEquals(ContinuousCommitOutcome.Nailed, nailAllOutcome)
            repeat(3) { composingManager.deleteBackward(ic) }
        }
        val allNailedWords = fetchCandidates()
        rule.runOnIdle {
            assertTrue("all-nailed state must stay composing", composingManager.isComposing())
            assertEquals("", composingManager.rawInput.value)
            assertEquals("我", composingManager.displayText.value)
            assertEquals(0, composingManager.rawCaretBytes)
            assertEquals(1, composingManager.engineCaretUtf16)
            assertEquals(1, composingManager.composingCaretUtf16)
            assertEquals("我", editText.text.toString())
            assertEquals(1, editText.selectionStart)
            assertTrue("expected reselect candidates at 我|, got ${allNailedWords.hanjiList()}", allNailedWords.any { it.hanji == "外" })

            assertEquals("⇥", goodTaigiSpaceLegend(raw = "", composing = true))
            assertEquals("next", goodTaigiSpaceStroke(path = listOf(0, 0, 0, 0, 0, 80))?.action)
            assertEquals("choose", goodTaigiSpaceStroke(path = listOf(0, 0, 0, 0, 0, 350))?.action)
            assertEquals("cursor", goodTaigiSpaceStroke(path = listOf(0, 0, 0, 30, 0, 80))?.action)
        }
        updateAndCapture(
            stepLabel = "6/7 · All-nailed (我|) · GoodTaigi ⇥",
            candidates = allNailedWords,
            fileName = "android-6-all-nailed-goodtaigi.png",
            outputDir = outputDir,
        )
    }

    @Test
    fun unnailViaMoveCaretLeftAndDeleteBackward() {
        // Un-nail via moveCaret(ic, right = false) at `我|beh` -> `gua|beh`.
        nailGuaAtZeroOfBeh()
        rule.runOnIdle {
            val refreshed = composingManager.moveCaret(ic, right = false)
            assertTrue("un-nail via MoveCaret(Left) should request refresh", refreshed)
            assertTrue(composingManager.isComposing())
            assertEquals("guabeh", composingManager.rawInput.value)
            assertEquals("guabeh", composingManager.displayText.value)
            assertEquals(3, composingManager.rawCaretBytes)
            assertEquals(3, composingManager.engineCaretUtf16)
            assertEquals("guabeh", editText.text.toString())
            assertEquals(3, editText.selectionStart)
            composingManager.reset(ic)
            editText.setText("")
            editText.setSelection(0)
        }

        // Un-nail via deleteBackward(ic) at `我|beh` -> `gua|beh`.
        nailGuaAtZeroOfBeh()
        rule.runOnIdle {
            assertTrue(composingManager.deleteBackward(ic))
            assertTrue(composingManager.isComposing())
            assertEquals("guabeh", composingManager.rawInput.value)
            assertEquals("guabeh", composingManager.displayText.value)
            assertEquals(3, composingManager.rawCaretBytes)
            assertEquals(3, composingManager.engineCaretUtf16)
            assertEquals("guabeh", editText.text.toString())
            assertEquals(3, editText.selectionStart)
        }
    }

    @Test
    fun hiddenToneDigit_disambiguatesStateTokenAndCaret() {
        typeRaw("ka2")
        val wordsAtEnd = fetchCandidates()
        val tokenAtEnd = rule.runOnIdle { composingManager.stateToken() }
        rule.runOnIdle {
            assertEquals("ka2", tokenAtEnd.rawInput)
            assertEquals("ká", tokenAtEnd.displayText)
            assertEquals(2, tokenAtEnd.engineCaretUtf16)
            assertEquals(3, tokenAtEnd.rawCaretBytes)
            assertTrue(composingManager.isCaretAtEnd)
            assertTrue("expected candidates for ka2|", wordsAtEnd.isNotEmpty())
        }

        moveCaretSteps(right = false, count = 1)
        val wordsInside = fetchCandidates()
        val tokenInside = rule.runOnIdle { composingManager.stateToken() }
        rule.runOnIdle {
            assertEquals("ka2", tokenInside.rawInput)
            assertEquals("ká", tokenInside.displayText)
            assertEquals(2, tokenInside.engineCaretUtf16)
            assertEquals(2, tokenInside.rawCaretBytes)
            assertFalse(composingManager.isCaretAtEnd)
            assertNotEquals("StateToken must distinguish ka2| from ka|2", tokenAtEnd, tokenInside)
            assertNotEquals(
                "listingToken must distinguish ka2| from ka|2",
                wordsAtEnd.firstOrNull()?.listingToken(),
                wordsInside.firstOrNull()?.listingToken(),
            )
            assertTrue(isStaleCandidateTap(publishedToken = tokenAtEnd, liveToken = tokenInside))
        }
    }

    @Test
    fun staleTapRejection_platformTokenAndEngineListingToken() {
        typeRaw("guabeh")
        val tokenAtEnd = rule.runOnIdle { composingManager.stateToken() }
        val candidatesAtEnd = fetchCandidates()
        val staleCandidate = findHanji(candidatesAtEnd, "我")
        val staleListingToken = staleCandidate.listingToken()
        assertNotNull("engine must emit non-zero listingToken", staleListingToken)

        moveCaretSteps(right = false, count = 3)
        val tokenAtPrefix = rule.runOnIdle { composingManager.stateToken() }
        rule.runOnIdle {
            assertTrue(isStaleCandidateTap(publishedToken = tokenAtEnd, liveToken = tokenAtPrefix))
            assertFalse(isStaleCandidateTap(publishedToken = tokenAtPrefix, liveToken = tokenAtPrefix))
            assertFalse(isStaleCandidateTap(publishedToken = null, liveToken = tokenAtPrefix))
        }

        // Real JNI commitContinuous carrying stale listingToken must return Ignored with zero mutation.
        val stalePick = checkNotNull(continuousPick(staleCandidate))
        assertEquals(staleListingToken, stalePick.listingToken)
        val outcome = rule.runOnIdle { composingManager.commitContinuous(stalePick, ic) }
        rule.runOnIdle {
            assertEquals(ContinuousCommitOutcome.Ignored, outcome)
            assertTrue(composingManager.isComposing())
            assertEquals("guabeh", composingManager.rawInput.value)
            assertEquals("guabeh", composingManager.displayText.value)
            assertEquals(3, composingManager.rawCaretBytes)
            assertEquals(3, composingManager.engineCaretUtf16)
            assertEquals("guabeh", editText.text.toString())
            assertEquals(3, editText.selectionStart)
        }
    }

    @Test
    fun editBoundaryBeforeSuffix_insertsAndRemovesAtomicallyWithCaretAtEnd() {
        typeRaw("tho2ang5")
        moveCaretSteps(right = false, count = 3)
        rule.runOnIdle {
            assertEquals(5, composingManager.rawCaretBytes)
            assertFalse(composingManager.isCaretAtEnd)

            val insertRefreshed = composingManager.editBoundaryBeforeSuffix(suffix = "ang5", remove = false, ic = ic)
            assertTrue("inserting '-' should request candidate refresh", insertRefreshed)
            assertEquals("tho2-ang5", composingManager.rawInput.value)
            assertEquals(9, composingManager.rawCaretBytes)
            assertTrue(composingManager.isCaretAtEnd)
            assertEquals(composingManager.displayText.value, editText.text.toString())
            assertEquals(composingManager.displayText.value.length, editText.selectionStart)

            val removeRefreshed = composingManager.editBoundaryBeforeSuffix(suffix = "ang5", remove = true, ic = ic)
            assertTrue("removing '-' should request candidate refresh", removeRefreshed)
            assertEquals("tho2ang5", composingManager.rawInput.value)
            assertEquals(8, composingManager.rawCaretBytes)
            assertTrue(composingManager.isCaretAtEnd)
            assertEquals(composingManager.displayText.value, editText.text.toString())
            assertEquals(composingManager.displayText.value.length, editText.selectionStart)
        }
    }

    private fun nailGuaAtZeroOfBeh() {
        typeRaw("guabeh")
        moveCaretSteps(right = false, count = 3)
        val prefixWords = fetchCandidates()
        val gua = findHanji(prefixWords, "我")
        val outcome = commitCandidate(gua)
        moveCaretSteps(right = false, count = 3)
        rule.runOnIdle {
            assertEquals(ContinuousCommitOutcome.Nailed, outcome)
            assertEquals("beh", composingManager.rawInput.value)
            assertEquals("我beh", composingManager.displayText.value)
            assertEquals(0, composingManager.rawCaretBytes)
            assertEquals(1, composingManager.engineCaretUtf16)
            assertEquals(1, editText.selectionStart)
        }
    }

    private fun typeRaw(text: String) {
        rule.runOnIdle {
            text.forEachIndexed { index, ch ->
                if (index == 0) {
                    composingManager.startComposing(ch.toString(), ic)
                } else {
                    composingManager.appendCharacter(ch.toString(), ic)
                }
            }
        }
    }

    private fun moveCaretSteps(
        right: Boolean,
        count: Int,
    ) {
        rule.runOnIdle {
            repeat(count) {
                composingManager.moveCaret(ic, right = right)
            }
        }
    }

    private fun fetchCandidates(): List<TaigiWord> =
        runBlocking {
            autocompleteService.autocomplete(
                rawInput = composingManager.rawInput.value,
                isComposing = composingManager.isComposing(),
            )
        }

    private fun commitCandidate(word: TaigiWord): ContinuousCommitOutcome {
        val pick = checkNotNull(continuousPick(word)) { "missing continuous metadata for $word" }
        return rule.runOnIdle { composingManager.commitContinuous(pick, ic) }
    }

    private fun updateAndCapture(
        stepLabel: String,
        candidates: List<TaigiWord>,
        fileName: String,
        outputDir: File,
    ) {
        rule.runOnIdle {
            val isComposing = composingManager.isComposing()
            val raw = composingManager.rawInput.value
            val spaceLegend = goodTaigiSpaceLegend(raw = raw, composing = isComposing)
            captureState =
                CaptureUiState(
                    stepLabel = stepLabel,
                    editorText = editText.text.toString(),
                    editorCaret = editText.selectionStart.coerceAtLeast(0),
                    rawInput = raw,
                    displayText = composingManager.displayText.value,
                    isComposing = isComposing,
                    rawCaretBytes = composingManager.rawCaretBytes,
                    engineCaretUtf16 = composingManager.engineCaretUtf16,
                    composingCaretUtf16 = composingManager.composingCaretUtf16,
                    candidates = candidates,
                    spaceLegend = spaceLegend,
                    updateSeq = captureState.updateSeq + 1L,
                )
        }
        rule.waitForIdle()
        if (shouldSaveScreenshots) {
            val bitmap = rule.onNodeWithTag(CAPTURE_TAG).captureToImage().asAndroidBitmap()
            writePng(bitmap, File(outputDir, fileName))
        }
    }

    private fun goodTaigiSpaceLegend(
        raw: String,
        composing: Boolean,
    ): String {
        val stroke =
            GoodTaigiStroke
                .newBuilder()
                .setMode("tl")
                .setKey(-1)
                .setRaw(raw)
                .setComposing(composing)
                .build()
        return checkNotNull(RustEngineBridge.goodTaigi(stroke)?.labelsList?.getOrNull(SPACE_KEY_INDEX * 9)) {
            "missing GoodTaigi space key legend"
        }
    }

    private fun goodTaigiSpaceStroke(path: List<Int>): GoodTaigiResult? {
        val stroke =
            GoodTaigiStroke
                .newBuilder()
                .setMode("tl")
                .setKey(SPACE_KEY_INDEX)
                .setRaw("")
                .setComposing(true)
                .addAllPath(path)
                .build()
        return RustEngineBridge.goodTaigi(stroke)
    }

    private fun resetLearningStores() {
        val reset =
            checkNotNull(
                RustEngineBridge.userDataReset(
                    ResetUserData
                        .newBuilder()
                        .setFrequency(true)
                        .setAssociation(true)
                        .setLearnedPhrases(true)
                        .build(),
                ),
            ) { "Failed to reset learning stores" }
        assertTrue("Learning store reset reported failures: ${reset.failuresList}", reset.failuresList.isEmpty())
    }

    private fun findHanji(
        words: List<TaigiWord>,
        hanji: String,
    ): TaigiWord =
        checkNotNull(words.firstOrNull { it.hanji == hanji }) {
            "expected hanji '$hanji' in candidates ${words.hanjiList()}"
        }

    private fun TaigiWord.listingToken(): Long? = additionalInfo[TaigiWord.MetadataKeys.LISTING_TOKEN]?.toLongOrNull()

    private fun List<TaigiWord>.hanjiList(): List<String> = mapNotNull { it.hanji }

    private fun writePng(
        bitmap: Bitmap,
        file: File,
    ) {
        file.parentFile?.mkdirs()
        file.outputStream().use { check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) { "PNG encode failed: $file" } }
    }

    private companion object {
        const val SCREENSHOT_ARG = "caret_e2e_screenshots"
        const val OUTPUT_DIRECTORY = "caret_e2e_screenshots"
        const val SPACE_KEY_INDEX = 14

        // Standard GoodTaigi grid on with hints on, matching factory defaults.
        const val DEFAULT_GOOD_TAIGI_CONFIG = "11000\u001e1000\u001e\u001e0100"
    }
}

private const val CAPTURE_TAG = "caretScopedCaptureRoot"

private object TestEngineSettings : EngineSettings {
    override val inputMode: String = "tl"
    override val candidateDisplayMode: CandidateDisplayMode = CandidateDisplayMode.SIDE_BY_SIDE
    override val isHanjiFirst: Boolean = true
    override val isOutputBothScripts: Boolean = false
    override val isLiteralRomanCandidateEnabled: Boolean = true
    override val syllableSeparator: SyllableSeparator = SyllableSeparator.HYPHEN
    override val isKhinsiannInHanjiEnabled: Boolean = false
    override val isHanLoMixedEnabled: Boolean = false
    override val isAutoSpaceEnabled: Boolean = false
    override val isHanLoAutoSpaceEnabled: Boolean = false
    override val isHanLoInWordHyphenEnabled: Boolean = false
    override val pojMarkerOptions: PojMarkerOptions = PojMarkerOptions(false, false, false)
    override val isCustomDictEnabled: Boolean = false
    override val isTpsOrMappedToER: Boolean = false
    override val isMoeDictEnabled: Boolean = true
    override val isNewwordDictEnabled: Boolean = true
    override val isKunggeDictEnabled: Boolean = true
    override val isITaigiDictEnabled: Boolean = false
    override val isTaiwanJapanDictEnabled: Boolean = false
    override val isTaiHuaDictEnabled: Boolean = false
    override val isTaiwanPlantDictEnabled: Boolean = false
    override val isSttiDictEnabled: Boolean = true
    override val isKhpooDictEnabled: Boolean = true
    override val isVariantEnabled: Boolean = false
    override val isKhiinEnabled: Boolean = false
    override val isLkkDictEnabled: Boolean = true
    override val isDevDictEnabled: Boolean = true
    override val isKautianAccentLukangEnabled: Boolean = true
    override val isKautianAccentSansiaEnabled: Boolean = true
    override val isKautianAccentTaipakEnabled: Boolean = true
    override val isKautianAccentGilanEnabled: Boolean = true
    override val isKautianAccentTainanEnabled: Boolean = true
    override val isKautianAccentKaohsiungEnabled: Boolean = true
    override val isKautianAccentKinmenEnabled: Boolean = true
    override val isKautianAccentMakungEnabled: Boolean = true
    override val isKautianAccentSintikEnabled: Boolean = true
    override val isKautianAccentTaichungEnabled: Boolean = true
    override val isKautianNameAppendixEnabled: Boolean = true
    override val isKautianAltReadingEnabled: Boolean = true
}

private data class CaptureUiState(
    val stepLabel: String = "",
    val editorText: String = "",
    val editorCaret: Int = 0,
    val rawInput: String = "",
    val displayText: String = "",
    val isComposing: Boolean = false,
    val rawCaretBytes: Int = 0,
    val engineCaretUtf16: Int = 0,
    val composingCaretUtf16: Int = 0,
    val candidates: List<TaigiWord> = emptyList(),
    val spaceLegend: String = "␣",
    val updateSeq: Long = 0L,
)

@Composable
private fun CaptureRoot(
    state: CaptureUiState,
    gridSettings: GridSettings,
    themedContext: Context,
    colorSettings: KeyboardColorSettings,
    candidateTextSizeScale: Float,
    keyHeightScale: Float,
    keyFontSizeScale: Float,
    keyCornerRadius: Float,
    keyBorderWidth: Float,
    keyShadowIntensity: Float,
    onEditTextCreated: (EditText) -> Unit,
) {
    val resources = LocalResources.current
    val density = LocalDensity.current
    val configuration = LocalConfiguration.current
    val rootWidthDp = 412.dp
    val rootWidthPx = with(density) { rootWidthDp.roundToPx() }
    val dimensions =
        remember(rootWidthPx, configuration, keyHeightScale, candidateTextSizeScale) {
            KeyboardLayoutSolver.solveKeyDimensions(
                KeyDimensionsInput(
                    containerWidth = rootWidthPx,
                    keyMarginH = resources.getDimensionPixelSize(R.dimen.key_marginH),
                    keyMarginV = resources.getDimensionPixelSize(R.dimen.key_marginV),
                    baseKeyHeight = resources.getDimension(R.dimen.key_height),
                    isLandscape = false,
                    keyHeightScale = keyHeightScale,
                    candidateTextSizeScale = candidateTextSizeScale,
                    compactLandscapeHeight = false,
                ),
            )
        }
    val smartbarHeightPx =
        remember(dimensions) {
            (resources.getDimension(R.dimen.smartbar_height) * dimensions.smartbarHeightFactor).toInt()
        }
    val gridHeight =
        remember(dimensions) {
            goodTaigiGridHeight(rowCount = 4, dimensions = dimensions)
        }
    val typeface = remember(themedContext) { TypefaceLoader.getTypefaceByType(PrefHelper.DEFAULT_FONT_TYPE, themedContext) }
    val smartbarBg = remember(themedContext) { Color(getColorFromAttr(themedContext, R.attr.smartbar_bgColor)) }
    val iconTint = remember(themedContext) { Color(getColorFromAttr(themedContext, R.attr.smartbar_fgColor)) }
    val titleColor = remember(themedContext) { getColorFromAttr(themedContext, R.attr.smartbar_candidate_fgColor) }
    val subtitleColor = remember(themedContext) { getColorFromAttr(themedContext, R.attr.smartbar_candidate_subtitle_fgColor) }
    val keyBgColor = remember(themedContext) { getColorFromAttr(themedContext, R.attr.key_bgColor) }
    val pressedColor = remember(themedContext) { getColorFromAttr(themedContext, R.attr.semiTransparentColor) }

    val display =
        CandidateDisplayParams(
            isHanjiFirst = true,
            candidateDisplayMode = CandidateDisplayMode.SIDE_BY_SIDE,
            fontType = PrefHelper.DEFAULT_FONT_TYPE,
            layoutType = "phahTaigi",
            textSizeScale = candidateTextSizeScale,
            candidateTextColor = colorSettings.candidateTextColor,
            themeTitleColor = titleColor,
            themeSubtitleColor = subtitleColor,
            themeKeyBgColor = keyBgColor,
            themePressedHighlightColor = pressedColor,
            smartbarHeightPx = smartbarHeightPx,
        )
    val appearance =
        KeyboardAppearance(
            keyboardLayoutType = "phahTaigi",
            inputMode = "tl",
            caps = false,
            capsLock = false,
            isNasalMarkerUppercaseEnabled = false,
            isComposing = state.isComposing,
            isFullWidthPunctuation = true,
            isScriptToggleAvailable = true,
            imeOptions = EditorInfo.IME_ACTION_NONE,
            confirmKeyLabel = KeyboardAppearance.confirmKeyLabel("tl", isHanjiFirst = true),
            colorSettings = colorSettings,
            typeface = typeface,
            keyFontSizeScale = keyFontSizeScale,
            keyCornerRadius = keyCornerRadius,
            keyBorderWidth = keyBorderWidth,
            keyShadowIntensity = keyShadowIntensity,
            keyHeightScale = keyHeightScale,
            candidateTextSizeScale = candidateTextSizeScale,
            goodTaigiWheelStyle = GoodTaigiWheelStyle.CIRCLE,
        )
    val goodTaigiRequest =
        remember(gridSettings, state.rawInput, state.isComposing) {
            gridSettings.request(
                mode = "tl",
                raw = state.rawInput,
                isFullWidth = true,
                left = false,
                letterCase = LetterCase.LOWERCASED,
                isNasalMarkerUppercaseEnabled = false,
                composing = state.isComposing,
            )
        }
    val safeCaret = state.editorCaret.coerceIn(0, state.editorText.length)
    val caretPreview =
        buildAnnotatedString {
            append(state.editorText.substring(0, safeCaret))
            withStyle(SpanStyle(color = Color(0xFF1565C0), fontWeight = FontWeight.Bold)) {
                append("|")
            }
            append(state.editorText.substring(safeCaret))
        }

    Column(
        modifier =
            Modifier
                .width(rootWidthDp)
                .background(Color(0xFFF5F6F8))
                .testTag(CAPTURE_TAG),
    ) {
        // Header: state label, synchronized caret preview, metadata badges, and real EditText.
        Column(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .background(Color.White)
                    .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                BasicText(
                    text = state.stepLabel.ifEmpty { "Caret-scoped candidates" },
                    style =
                        TextStyle(
                            color = Color(0xFF1C1E21),
                            fontSize = 15.sp,
                            fontWeight = FontWeight.SemiBold,
                            fontFamily = FontFamily.SansSerif,
                        ),
                )
                BasicText(
                    text = "space: ${state.spaceLegend}",
                    style =
                        TextStyle(
                            color = if (state.spaceLegend == "⇥") Color(0xFF1565C0) else Color(0xFF5F6368),
                            fontSize = 12.sp,
                            fontWeight = FontWeight.Medium,
                            fontFamily = FontFamily.Monospace,
                        ),
                )
            }

            Box(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(8.dp))
                        .background(Color(0xFFF8F9FA))
                        .border(1.dp, Color(0xFFDADCE0), RoundedCornerShape(8.dp))
                        .padding(horizontal = 12.dp, vertical = 8.dp),
            ) {
                BasicText(
                    text = caretPreview,
                    style =
                        TextStyle(
                            color = Color(0xFF111315),
                            fontSize = 24.sp,
                            fontWeight = FontWeight.Medium,
                            fontFamily = FontFamily.SansSerif,
                        ),
                )
            }

            BasicText(
                text =
                    "composing=${state.isComposing}  raw=\"${state.rawInput}\"  " +
                        "rawCaret=${state.rawCaretBytes}  utf16Caret=${state.engineCaretUtf16}  " +
                        "candidates=${state.candidates.size}",
                style =
                    TextStyle(
                        color = Color(0xFF4A4E54),
                        fontSize = 11.sp,
                        fontFamily = FontFamily.Monospace,
                    ),
            )

            AndroidView(
                factory = { ctx ->
                    EditText(ctx).apply {
                        isFocusable = true
                        isFocusableInTouchMode = true
                        isSingleLine = true
                        maxLines = 1
                        textSize = 16f
                        setTextColor(0xFF1C1E21.toInt())
                        setBackgroundColor(0xFFF0F2F5.toInt())
                        setPadding(24, 12, 24, 12)
                        onEditTextCreated(this)
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            )
        }

        Box(
            modifier =
                Modifier
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(Color(0xFFDADCE0)),
        )

        // Production TaigiCandidateStrip inside KeyboardTheme context.
        CompositionLocalProvider(LocalContext provides themedContext) {
            Row(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        .height(with(density) { smartbarHeightPx.toDp() })
                        .background(smartbarBg),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    painter = painterResource(R.drawable.ic_add),
                    contentDescription = null,
                    modifier = Modifier.padding(start = 2.dp).size(36.dp).padding(6.dp),
                    tint = iconTint,
                )
                Box(modifier = Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    TaigiCandidateStrip(
                        state =
                            CandidateStripState(
                                mode = CandidateMode.Taigi(state.candidates),
                                display = display,
                                updateSeq = state.updateSeq,
                            ),
                        onCandidateClick = { _, _ -> },
                        modifier = Modifier.fillMaxWidth(),
                    )
                    if (state.candidates.isEmpty()) {
                        BasicText(
                            text = "(no candidates)",
                            style =
                                TextStyle(
                                    color = Color(0xFF80868B),
                                    fontSize = 13.sp,
                                    fontFamily = FontFamily.SansSerif,
                                ),
                            modifier = Modifier.padding(start = 8.dp),
                        )
                    }
                }
                Box(
                    modifier =
                        Modifier
                            .width(1.dp)
                            .height(32.dp)
                            .background(iconTint.copy(alpha = 0.3f)),
                )
                Icon(
                    painter = painterResource(R.drawable.ic_keyboard_arrow_down),
                    contentDescription = null,
                    modifier = Modifier.padding(end = 4.dp).size(48.dp).padding(2.dp),
                    tint = iconTint,
                )
            }

            // Production GoodTaigiKeys grid.
            GoodTaigiKeys(
                request = goodTaigiRequest,
                settings = gridSettings,
                appearance = appearance,
                dimensions = dimensions,
                gridHeight = gridHeight,
                isPreview = true,
            )
        }

        Spacer(Modifier.height(4.dp).fillMaxWidth().background(Color(0xFFECEFF1)))
    }
}
