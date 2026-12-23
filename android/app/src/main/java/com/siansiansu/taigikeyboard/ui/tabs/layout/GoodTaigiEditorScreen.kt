package com.siansiansu.taigikeyboard.ui.tabs.layout

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiPage
import com.siansiansu.taigikeyboard.i18n.LocalStringResolver
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.text.keyboard.EMOJI_KEY
import com.siansiansu.taigikeyboard.ime.text.keyboard.GOOD_TAIGI_COLUMNS
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.layout.FunctionKey
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiArrangement
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import com.siansiansu.taigikeyboard.ime.text.layout.GridKey
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import com.siansiansu.taigikeyboard.ime.text.layout.accessibilityName
import com.siansiansu.taigikeyboard.ime.text.layout.layoutBoardColor
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyColor
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyTextColor
import com.siansiansu.taigikeyboard.ui.components.GALLERY_PREVIEW_ASPECT
import com.siansiansu.taigikeyboard.ui.components.NameDialog
import com.siansiansu.taigikeyboard.ui.components.SegmentedChoiceRow
import java.util.Collections

// Custom GoodTaigi layout editor, worked like LayoutEditorScreen: the keyboard, the open key's flick slots in the
// bubble below it, then the tray, all by taps. The shortcut key is open from the start, so the bubble is never
// empty; a key with two sets of slots has a chip for each, and one layer of a set shows at a time. Tap a key and a
// second one, then the swap button to swap them (GoodTaigiArrangement.canSwap); the same for two slots; a slot and
// a tray key, then the swap button to assign it; a slot or the emoji key, then the trash to empty or remove it. The
// keys that build syllables and the function keys only move, so their slots are there to read. The undo button
// steps back one edit at a time. Nothing is stored until Save; Back discards the draft. An edit's Save opens the
// name dialog first. Mirrors iOS GoodTaigiEditorView.

/** A tray key. The typed-text ones follow the text field, so they mark a place, not a value. */
private sealed interface GoodTaigiSpare {
    data class Value(
        val value: String,
    ) : GoodTaigiSpare

    data object Text : GoodTaigiSpare

    /** Tone banks only: the text typed as a shortcut. */
    data object Shortcut : GoodTaigiSpare
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
internal fun GoodTaigiEditorScreen(
    initial: GoodTaigiCustomLayout,
    isEditing: Boolean,
    /** The grid's switches; the banks they carry are not used. */
    grid: GridSettings,
    /** The script in use, which a universal layout's board pictures. */
    inputMode: String,
    allowsScriptToggle: Boolean,
    onSave: (GoodTaigiCustomLayout) -> Unit,
    onNavigateBack: () -> Unit,
) {
    var draft by rememberSaveable(saver = DRAFT_SAVER) { mutableStateOf(initial) }
    // The open key, by its engine number: it stays open where a swap moves it.
    var openKey by rememberSaveable { mutableIntStateOf(GoodTaigiSlotBank.QUICK.key) }
    // The key tapped before [openKey], marked with it for the swap button.
    var partnerKey by remember { mutableStateOf<Int?>(null) }
    // The open key's bank; null for a key that only moves.
    var bank by rememberSaveable { mutableStateOf<GoodTaigiSlotBank?>(GoodTaigiSlotBank.QUICK) }
    var layer by rememberSaveable { mutableIntStateOf(0) }
    // A slot of the bank, counted over its layers.
    var selected by remember { mutableStateOf<Int?>(null) }
    // The slot tapped before [selected], marked with it for the swap button.
    var partner by remember { mutableStateOf<Int?>(null) }
    var marked by remember { mutableStateOf<GoodTaigiSpare?>(null) }
    var input by rememberSaveable { mutableStateOf("") }
    // The state before each edit, oldest first.
    val history = remember { mutableStateListOf<GoodTaigiEdit>() }
    var showNameDialog by rememberSaveable { mutableStateOf(false) }
    var pendingUse by rememberSaveable { mutableStateOf(LayoutUse.UNIVERSAL) }
    val view = LocalView.current
    val stringResolver by rememberUpdatedState(LocalStringResolver.current)

    // The handlers below call this, so two taps before a redraw both see the current draft.
    fun values(of: GoodTaigiSlotBank): List<String> = draft.slots[of] ?: GridSettings.defaultSlots(of)

    fun clearMarks() {
        partnerKey = null
        selected = null
        partner = null
        marked = null
    }

    fun show(
        key: Int,
        next: GoodTaigiSlotBank?,
        nextLayer: Int = 0,
    ) {
        openKey = key
        bank = next
        layer = nextLayer
        clearMarks()
    }

    // The tone wheel takes the place of the shortcut wheel, whose slots then type nothing.
    val banks = remember(grid) { GoodTaigiSlotBank.entries.filter { it != GoodTaigiSlotBank.RING || !grid.hasToneRing } }

    // Opens [key] on its first bank. A tap never edits: a key that can swap with the open one marks the pair for
    // the swap button, and a tap after a pair starts over. The open key stays as it is.
    fun tapKey(key: Int) {
        val previous = openKey
        if (key == previous) {
            partnerKey = null
            return
        }
        val isPairing = partnerKey == null && GoodTaigiArrangement.canSwap(previous, key)
        show(key, banks.firstOrNull { it.key == key })
        partnerKey = previous.takeIf { isPairing }
    }

    fun changeDraft(next: GoodTaigiCustomLayout) {
        if (next != draft) {
            history.add(GoodTaigiEdit(draft, openKey, bank, layer))
            draft = next
            view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
        }
        clearMarks()
    }

    fun edit(change: (MutableList<String>) -> Unit) {
        val edited = bank ?: return
        changeDraft(draft.with(edited, values(edited).toMutableList().also(change), GridSettings.defaultSlots(edited)))
    }

    fun rearrange(next: GoodTaigiArrangement) = changeDraft(draft.copy(arrangement = next))

    fun undo() {
        val previous = history.removeLastOrNull() ?: return
        draft = previous.draft
        show(previous.key, previous.bank, previous.layer)
    }

    // A tap never edits. A second slot marks the pair for the swap button, and a tap after a pair starts over;
    // with a tray key marked it only moves the selection.
    fun tap(slot: Int) {
        partnerKey = null
        val current = selected
        val isPairing = partner == null && marked == null && current != null && current != slot
        val isDeselecting = partner == null && current == slot
        partner = current.takeIf { isPairing }
        selected = slot.takeUnless { isDeselecting }
    }

    // Marks [spare] for the swap button, clearing any pair; tapping the marked spare clears it.
    fun mark(spare: GoodTaigiSpare) {
        partnerKey = null
        partner = null
        marked = spare.takeIf { it != marked }
    }

    // Typing readies the text for the swap button; a marked shortcut stays one.
    fun type(next: String) {
        val text = next.filter { it >= ' ' }
        // A longer paste is refused whole, so no character is cut in half.
        if (text.length > MAX_TEXT_LENGTH) return
        input = text
        partnerKey = null
        partner = null
        marked =
            when {
                text.isEmpty() -> null
                marked == GoodTaigiSpare.Shortcut -> marked
                else -> GoodTaigiSpare.Text
            }
    }

    // Swaps the marked keys, else assigns the marked spare to the selected slot, else swaps the marked slots.
    fun swapMarked() {
        partnerKey?.let {
            rearrange(draft.arrangement.swapped(it, openKey))
            return
        }
        val slot = selected ?: return
        val spare = marked
        val other = partner
        when {
            spare != null -> {
                val value =
                    when (spare) {
                        is GoodTaigiSpare.Value -> spare.value
                        GoodTaigiSpare.Text -> if (bank?.isTone == true) GoodTaigiSlotBank.TEXT_PREFIX + input else input
                        GoodTaigiSpare.Shortcut -> GoodTaigiSlotBank.SHORTCUT_PREFIX + input
                    }
                edit { it[slot] = value }
            }
            other != null -> edit { Collections.swap(it, other, slot) }
        }
    }

    fun reset(only: Int?) {
        if (only != null) layer = only
        val defaults = GridSettings.defaultSlots(bank ?: return)
        edit { values -> values.indices.forEach { if (only == null || it / GoodTaigiSlotBank.LAYER_SLOTS == only) values[it] = defaults[it] } }
    }

    val nothingDimmed = { _: String -> false }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
        topBar = {
            TopAppBar(
                title = { Text(draft.name) },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = L10n.commonBack)
                    }
                },
                actions = {
                    TextButton(onClick = {
                        if (isEditing) {
                            pendingUse = draft.use
                            showNameDialog = true
                        } else {
                            onSave(draft)
                        }
                    }) { Text(L10n.commonSave) }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
            )
        },
    ) { innerPadding ->
        BoxWithConstraints(
            Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .consumeWindowInsets(innerPadding)
                .padding(top = 8.dp),
        ) {
            // As in LayoutEditorScreen. Measured without the system keyboard, so the board keeps its size.
            val boardWidth = min(maxWidth - LAYOUT_EDITOR_PADDING * 2, maxHeight * 0.5f * GALLERY_PREVIEW_ASPECT)
            // Below the board the bubble, buttons and gaps (375) and some tray (95) need this much. With less,
            // the board scrolls with the tray: a small or landscape screen, or the system keyboard up.
            val scrollsWhole = maxHeight - boardWidth / GALLERY_PREVIEW_ASPECT < 470.dp || WindowInsets.isImeVisible
            val mode = draft.use.cardMode(inputMode)
            // Each engine key's labels as the draft makes them.
            val labels =
                remember(draft, bank, grid, mode) {
                    // The tone key shows the bank being edited.
                    val tones = if (bank == GoodTaigiSlotBank.STOPPED_TONES) GoodTaigiSlotBank.STOPPED_TONES else GoodTaigiSlotBank.OPEN_TONES
                    val request =
                        GridSettings(grid.encodeWith(draft.slots + (GoodTaigiSlotBank.OPEN_TONES to values(tones))))
                            .request(GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI, mode, raw = "", isFullWidth = true, left = false)
                    RustEngineBridge
                        .goodTaigi(request)
                        ?.labelsList
                        .orEmpty()
                        .chunked(GoodTaigiSlotBank.LAYER_SLOTS)
                }
            val shownBank = bank
            val slots = if (shownBank != null) values(shownBank) else labels.getOrNull(openKey).orEmpty()
            val layerTitles = listOf(L10n.layoutGridFlick, L10n.layoutGridHoldFlick)
            val header: @Composable () -> Unit = {
                Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
                    GoodTaigiEditorBoard(
                        arrangement = draft.arrangement,
                        labels = labels,
                        bank = shownBank,
                        selected = openKey,
                        partner = partnerKey,
                        isScriptToggleAvailable = allowsScriptToggle && mode != LayoutUse.TPS.storageValue,
                        onTap = ::tapKey,
                        modifier = Modifier.width(boardWidth).aspectRatio(GALLERY_PREVIEW_ASPECT).clip(RoundedCornerShape(10.dp)),
                    )

                    Column(
                        Modifier
                            .padding(horizontal = LAYOUT_EDITOR_PADDING)
                            .fillMaxWidth()
                            .calloutBubble(layoutKeyColor(isSystemInDarkTheme())) {
                                val column = draft.arrangement.placeOf(openKey) % GOOD_TAIGI_COLUMNS + 0.5f
                                size.width / 2 + boardWidth.toPx() * (column / GOOD_TAIGI_COLUMNS - 0.5f)
                            },
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        // A key without a bank keeps the chips' place, so the bubble has one height.
                        Box(if (shownBank == null) Modifier.alpha(0f).clearAndSetSemantics {} else Modifier) {
                            val chipBank = shownBank ?: GoodTaigiSlotBank.QUICK
                            LayoutEditorChips(
                                items = banks.filter { it.key == chipBank.key }.map { it to it.titleKey },
                                selected = chipBank,
                                onSelect = { if (bank != null && it != bank) show(openKey, it) },
                                // Seen on the bubble, which is white in light mode.
                                unselectedColor = layoutBoardColor(isSystemInDarkTheme()),
                                edgePadding = 0.dp,
                            )
                        }
                        Text(
                            stringRes(shownBank?.noteKey ?: StringKey.LAYOUT_GRID_MOVE_NOTE),
                            style = MaterialTheme.typography.bodySmall,
                            color = layoutKeyTextColor(isSystemInDarkTheme()),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        // The layers by the gesture that reaches them. The shortcut wheel has the first alone, and a
                        // key that only moves none to pick, so the control stays in place, disabled.
                        SegmentedChoiceRow(
                            labels = layerTitles,
                            selectedIndex = layer,
                            onSelect = { if (it != layer) show(openKey, bank, it) },
                            enabled = shownBank != null && shownBank.layers > 1,
                        )
                        GoodTaigiSlotBoard(bank = shownBank, layer = layer, values = slots, selected = selected, partner = partner, onTap = ::tap)
                    }

                    LayoutEditorActions(
                        onSwap = ::swapMarked,
                        canSwap = partnerKey != null || selected != null && (partner != null || marked != null),
                        onUndo = ::undo,
                        canUndo = history.isNotEmpty(),
                        onRemove = {
                            val slot = selected
                            if (slot != null) edit { it[slot] = "" } else rearrange(draft.arrangement.copy(hasEmojiKey = false))
                        },
                        canRemove =
                            partnerKey == null &&
                                (selected?.let { partner == null && slots[it].isNotEmpty() } ?: (openKey == EMOJI_KEY && draft.arrangement.hasEmojiKey)),
                        modifier = Modifier.width(boardWidth),
                    )
                }
            }
            Column(Modifier.fillMaxSize().imePadding(), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                if (!scrollsWhole) header()
                // The tray stays the same node either way, so its text field keeps the focus that raised the keyboard.
                Column(
                    Modifier.weight(1f).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    if (scrollsWhole) header()
                    Column(
                        Modifier.padding(horizontal = LAYOUT_EDITOR_PADDING, vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(28.dp),
                    ) {
                        val markedValue = (marked as? GoodTaigiSpare.Value)?.value

                        if (!draft.arrangement.hasEmojiKey) {
                            // Tap restores the emoji key at once.
                            LayoutSpareGrid(
                                emptyList(),
                                onTap = {},
                                isDimmed = nothingDimmed,
                                marked = null,
                                leading = { modifier ->
                                    LayoutTrayChip(
                                        onClick = { rearrange(draft.arrangement.copy(hasEmojiKey = true)) },
                                        description = accessibilityName(GridKey.Face.Function(FunctionKey.EMOJI)),
                                        modifier = modifier,
                                    ) {
                                        Icon(painterResource(R.drawable.ic_sentiment_satisfied), contentDescription = null)
                                    }
                                },
                            )
                        }
                        val isTone = shownBank?.isTone == true
                        if (isTone) {
                            LayoutTraySection(L10n.layoutTrayTones) {
                                LayoutSpareGrid(TONE_CODES, onTap = { mark(GoodTaigiSpare.Value(it)) }, isDimmed = nothingDimmed, marked = markedValue)
                            }
                        }
                        if (shownBank == GoodTaigiSlotBank.MARKS) {
                            LayoutTraySection(L10n.layoutGridMarks) {
                                LayoutSpareGrid(PUNCTUATION, onTap = { mark(GoodTaigiSpare.Value(it)) }, isDimmed = nothingDimmed, marked = markedValue)
                            }
                        } else if (shownBank != null) {
                            // The text field, then the tray key that carries what it holds.
                            LayoutTraySection(L10n.layoutGridCustom) {
                                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                    OutlinedTextField(
                                        value = input,
                                        onValueChange = ::type,
                                        singleLine = true,
                                        placeholder = { Text(L10n.layoutGridCustom) },
                                        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
                                        modifier = Modifier.fillMaxWidth(),
                                    )
                                    TextChip(input, marked == GoodTaigiSpare.Text, { mark(GoodTaigiSpare.Text) }, Modifier.fillMaxWidth())
                                }
                            }
                        }
                        if (shownBank == GoodTaigiSlotBank.QUICK || isTone) {
                            LayoutTraySection(L10n.layoutGridQuick) {
                                val prefix = if (isTone) GoodTaigiSlotBank.SHORTCUT_PREFIX else ""
                                val shortcutChip: (@Composable (Modifier) -> Unit)? =
                                    if (isTone) {
                                        { modifier -> TextChip(input, marked == GoodTaigiSpare.Shortcut, { mark(GoodTaigiSpare.Shortcut) }, modifier) }
                                    } else {
                                        null
                                    }
                                LayoutSpareGrid(
                                    COMMANDS,
                                    onTap = { mark(GoodTaigiSpare.Value(prefix + it)) },
                                    isDimmed = nothingDimmed,
                                    marked = markedValue?.removePrefix(prefix),
                                    minChipWidth = WIDE_CHIP_WIDTH,
                                    leading = shortcutChip,
                                )
                            }
                        }
                        LayoutTraySection(L10n.layoutGridReset) {
                            // One per layer, then the whole bank; for a key that only moves, where all keys sit.
                            val layers = if (shownBank != null && shownBank.layers > 1) layerTitles.map { "↺ $it" } else emptyList()
                            LayoutSpareGrid(
                                layers + "↺",
                                onTap = { label ->
                                    if (bank == null) rearrange(GoodTaigiArrangement.STANDARD) else reset(layers.indexOf(label).takeIf { it >= 0 })
                                },
                                isDimmed = nothingDimmed,
                                marked = null,
                                // One column on a phone: the gesture names are long in the romanizations and Japanese.
                                minChipWidth = 200.dp,
                            )
                        }
                    }
                }
            }
        }

        if (showNameDialog) {
            NameDialog(
                title = L10n.layoutNameHeader,
                placeholder = L10n.layoutEditorTitleNew,
                initialName = draft.name,
                onConfirm = { entered ->
                    showNameDialog = false
                    val name = entered.trim().ifEmpty { stringResolver.resolve(StringKey.LAYOUT_EDITOR_TITLE_NEW) }
                    onSave(draft.copy(name = name, use = pendingUse))
                },
                onDismiss = { showNameDialog = false },
            ) {
                UseMenu(uses = LayoutUse.entries, selected = pendingUse, onSelect = { pendingUse = it })
            }
        }
    }
}

/** An edited draft and the key, bank and layer it was edited in, so undo shows what it changed. */
private class GoodTaigiEdit(
    val draft: GoodTaigiCustomLayout,
    val key: Int,
    val bank: GoodTaigiSlotBank?,
    val layer: Int,
)

/** The tray key that carries the typed [text]; inert while there is none. */
@Composable
private fun TextChip(
    text: String,
    isMarked: Boolean,
    onTap: () -> Unit,
    modifier: Modifier,
) {
    LayoutTrayChip(onClick = onTap, description = text, enabled = text.isNotEmpty(), isSelected = isMarked, modifier = modifier) {
        Text(text, style = MaterialTheme.typography.bodyLarge, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 8.dp))
    }
}

// A saved draft that no longer decodes restores nothing, so the draft starts again from the initial one.
private val DRAFT_SAVER =
    Saver<MutableState<GoodTaigiCustomLayout>, String>(
        save = { GoodTaigiCustomLayout.encodeList(listOf(it.value)) },
        restore = { saved -> GoodTaigiCustomLayout.decodeList(saved).firstOrNull()?.let(::mutableStateOf) },
    )

private val PUNCTUATION = "-!?,.、：；…—「」『』（）《》〈〉～".map(Char::toString)
private val TONE_CODES = listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "--", "␣")
private val COMMANDS = listOf("斷候選", "↻")
private const val MAX_TEXT_LENGTH = 32
private val WIDE_CHIP_WIDTH = 88.dp
