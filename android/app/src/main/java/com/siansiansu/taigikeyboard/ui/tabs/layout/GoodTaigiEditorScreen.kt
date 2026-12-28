package com.siansiansu.taigikeyboard.ui.tabs.layout

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.i18n.LocalStringResolver
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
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
import com.siansiansu.taigikeyboard.ui.components.GALLERY_PREVIEW_ASPECT
import com.siansiansu.taigikeyboard.ui.components.NameDialog
import com.siansiansu.taigikeyboard.ui.components.SegmentedChoiceRow
import com.siansiansu.taigikeyboard.ui.theme.AppStyle
import java.util.Collections

// Custom GoodTaigi layout editor, worked like LayoutEditorScreen: the keyboard, the open key's flick slots in the
// bubble below it, then the tray, all by taps. No key is open at first;
// a key with two sets of slots has a chip for each, and one layer of a set shows at a time. Tap a key and a
// second one, then the swap button to swap them (GoodTaigiArrangement.canSwap); the same for two slots; a slot and
// a tray key, then the swap button to assign it; a slot or the emoji key, then the trash to empty or remove it. The
// keys that build syllables and the function keys only move, so their slots are there to read. The undo button
// steps back one edit at a time. Nothing is stored until Save; Back discards the draft. An edit's Save opens the
// name dialog first. Mirrors iOS GoodTaigiEditorView.

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun GoodTaigiEditorScreen(
    initial: GoodTaigiCustomLayout,
    isEditing: Boolean,
    /** The grid's switches; the banks they carry are not used. */
    grid: GridSettings,
    fullWidth: Boolean,
    /** The romanization script used last, which a universal layout's board pictures and its edit is saved for. */
    romanizationMode: String,
    allowsScriptToggle: Boolean,
    onSave: (GoodTaigiCustomLayout) -> Unit,
    onNavigateBack: () -> Unit,
) {
    var draft by rememberSaveable(saver = DRAFT_SAVER) { mutableStateOf(initial) }
    // The open key, by its engine number; null until one is tapped.
    var openKey by rememberSaveable { mutableStateOf<Int?>(null) }
    // The key tapped before [openKey], marked with it for the swap button.
    var partnerKey by remember { mutableStateOf<Int?>(null) }
    // The open key's bank; null for a key that only moves, or none.
    var bank by rememberSaveable { mutableStateOf<GoodTaigiSlotBank?>(null) }
    var layer by rememberSaveable { mutableIntStateOf(0) }
    // A slot of the bank, counted over its layers.
    var selected by remember { mutableStateOf<Int?>(null) }
    // The slot tapped before [selected], marked with it for the swap button.
    var partner by remember { mutableStateOf<Int?>(null) }
    // The marked tray key, as a slot stores it.
    var marked by remember { mutableStateOf<String?>(null) }
    // The state before each edit, oldest first.
    val history = remember { mutableStateListOf<GoodTaigiEdit>() }
    var showNameDialog by rememberSaveable { mutableStateOf(false) }
    var pendingUse by rememberSaveable { mutableStateOf(initial.use) }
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
        key: Int?,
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
    // the swap button, and a tap after a pair starts over. Tapping the open key closes it.
    fun tapKey(key: Int) {
        val previous = openKey
        val isPairing = partnerKey == null && previous != null && GoodTaigiArrangement.canSwap(previous, key)
        if (partnerKey == null && key == previous) show(null, null) else show(key, banks.firstOrNull { it.key == key })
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

    // The slot stays selected, for another try.
    fun fill(
        slot: Int,
        value: String,
    ) {
        edit { it[slot] = value }
        selected = slot
    }

    fun rearrange(next: GoodTaigiArrangement) {
        changeDraft(draft.copy(arrangement = next))
        show(null, null)
    }

    fun undo() {
        val previous = history.removeLastOrNull() ?: return
        draft = previous.draft
        show(previous.key, previous.bank, previous.layer)
    }

    // A tap never edits. A second slot with other contents marks the pair for the swap button, and a tap after a pair starts over;
    // with a tray key marked it only moves the selection.
    fun tap(slot: Int) {
        partnerKey = null
        val current = selected
        val held = bank?.let(::values).orEmpty()
        val isPairing = partner == null && marked == null && current != null && held[current] != held[slot]
        val isDeselecting = partner == null && current == slot
        partner = current.takeIf { isPairing }
        selected = slot.takeUnless { isDeselecting }
    }

    // Marks [spare] for the swap button, clearing any pair; tapping the marked spare clears it.
    fun mark(spare: String) {
        partnerKey = null
        partner = null
        marked = spare.takeIf { it != marked }
    }

    // Swaps the marked keys, else assigns the marked spare to the selected slot, else swaps the marked slots.
    fun swapMarked() {
        val first = partnerKey
        val second = openKey
        if (first != null && second != null) {
            rearrange(draft.arrangement.swapped(first, second))
            return
        }
        val slot = selected ?: return
        val spare = marked
        val other = partner
        when {
            spare != null -> fill(slot, spare)
            other != null -> edit { Collections.swap(it, other, slot) }
        }
    }

    // Every key and slot back as built in; the name and use stay, as in LayoutEditorScreen.
    fun restart() {
        changeDraft(draft.copy(slots = emptyMap(), arrangement = GoodTaigiArrangement.STANDARD))
        show(null, null)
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
                            pendingUse = draft.use.goodTaigiUse(romanizationMode)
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
            // As in LayoutEditorScreen.
            val boardWidth = min(maxWidth - LAYOUT_EDITOR_PADDING * 2, maxHeight * 0.5f * GALLERY_PREVIEW_ASPECT)
            // Besides the board the base chip, bubble, buttons and gaps (400) and some tray (95) need this much. With less,
            // the board scrolls with the tray: a small or landscape screen.
            val scrollsWhole = maxHeight - boardWidth / GALLERY_PREVIEW_ASPECT < 495.dp
            val mode = draft.use.cardMode(romanizationMode)
            // Each engine key's labels as the draft makes them.
            val wide = mode == "tps" || fullWidth
            val labels =
                remember(draft, bank, grid, mode, wide) {
                    // The tone key shows the bank being edited.
                    val tones = if (bank == GoodTaigiSlotBank.STOPPED_TONES) GoodTaigiSlotBank.STOPPED_TONES else GoodTaigiSlotBank.OPEN_TONES
                    val request =
                        GridSettings(grid.encodeWith(draft.slots + (GoodTaigiSlotBank.OPEN_TONES to values(tones))))
                            .request(mode, raw = "", isFullWidth = wide, left = false)
                    RustEngineBridge
                        .goodTaigi(request)
                        ?.labelsList
                        .orEmpty()
                        .chunked(GoodTaigiSlotBank.LAYER_SLOTS)
                }
            val shownBank = bank
            // The key the bubble is about: the open one, unless it is the place of the removed emoji key.
            val shownKey = openKey.takeUnless { it == EMOJI_KEY && !draft.arrangement.hasEmojiKey }
            // Ask the same decoder that draws the keys. Retain the canonical values for edits:
            // the two Roman & labels have different Hanji counterparts.
            val marks = GoodTaigiSlotBank.MARKS
            val display = remember(draft, shownBank, mode, wide, grid) {
                if (shownBank != marks) {
                    emptyMap()
                } else {
                    val entries = (values(marks) + GoodTaigiSlotBank.PUNCTUATION).distinct()
                    val request = grid.request(mode, raw = "", isFullWidth = wide, left = false)
                    entries
                        .chunked(GoodTaigiSlotBank.LAYER_SLOTS)
                        .flatMap { row ->
                            val result = RustEngineBridge.goodTaigi(
                                request
                                    .toBuilder()
                                    .clearMarks()
                                    .addAllMarks(row + List(marks.slotCount - row.size) { "" })
                                    .build(),
                            )
                            row.zip(result?.labelsList.orEmpty().drop(marks.key * GoodTaigiSlotBank.LAYER_SLOTS))
                        }.toMap()
                }
            }
            val slots = if (shownBank != null) values(shownBank).map { display[it] ?: it } else shownKey?.let(labels::getOrNull).orEmpty()
            val layerTitles = listOf(L10n.layoutGridFlick, L10n.layoutGridHoldFlick)
            val header: @Composable () -> Unit = {
                Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp), Alignment.CenterHorizontally) {
                    // The one base; tapping it starts the board over, as in LayoutEditorScreen.
                    Box(Modifier.fillMaxWidth()) {
                        LayoutEditorChips(items = listOf(Unit to StringKey.LAYOUT_GOOD_TAIGI), selected = Unit, onSelect = { restart() })
                    }

                    GoodTaigiEditorBoard(
                        arrangement = draft.arrangement,
                        labels = labels,
                        bank = shownBank,
                        // Only what the next action works on is lit: the bubble's tail still names the key.
                        selected = openKey.takeIf { selected == null },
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
                                shownKey?.let {
                                    val column = draft.arrangement.placeOf(it) % GOOD_TAIGI_COLUMNS + 0.5f
                                    size.width / 2 + boardWidth.toPx() * (column / GOOD_TAIGI_COLUMNS - 0.5f)
                                }
                            },
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        // A key without a bank keeps the chips' place, so the bubble has one height.
                        // Its slots are fixed: a lock says so there.
                        Box(contentAlignment = Alignment.CenterStart) {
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
                            if (shownKey != null && shownBank == null) {
                                Icon(Icons.Filled.Lock, contentDescription = null, tint = AppStyle.secondaryLabel(isSystemInDarkTheme()))
                            }
                        }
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
                        canSwap = partnerKey != null || selected?.let { partner != null || marked != null && marked != slots[it] } == true,
                        onUndo = ::undo,
                        canUndo = history.isNotEmpty(),
                        onRemove = {
                            val slot = selected
                            if (slot != null) fill(slot, "") else rearrange(draft.arrangement.copy(hasEmojiKey = false))
                        },
                        canRemove =
                            partnerKey == null &&
                                (selected?.let { partner == null && slots[it].isNotEmpty() } ?: (openKey == EMOJI_KEY && draft.arrangement.hasEmojiKey)),
                        modifier = Modifier.width(boardWidth),
                    )
                }
            }
            Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                if (!scrollsWhole) header()
                Column(
                    Modifier.weight(1f).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    if (scrollsWhole) header()
                    Column(
                        Modifier.padding(horizontal = LAYOUT_EDITOR_PADDING, vertical = 8.dp),
                        verticalArrangement = Arrangement.spacedBy(28.dp),
                    ) {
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
                                LayoutSpareGrid(GoodTaigiSlotBank.TONE_CODES, onTap = ::mark, isDimmed = nothingDimmed, marked = marked)
                            }
                        }
                        if (shownBank == GoodTaigiSlotBank.MARKS) {
                            LayoutTraySection(L10n.layoutGridMarks) {
                                LayoutSpareGrid(GoodTaigiSlotBank.PUNCTUATION, onTap = ::mark, isDimmed = nothingDimmed, marked = marked, labels = display)
                            }
                        }
                        if (shownBank == GoodTaigiSlotBank.QUICK || isTone) {
                            LayoutTraySection(L10n.layoutGridQuick) {
                                val prefix = if (isTone) GoodTaigiSlotBank.SHORTCUT_PREFIX else ""
                                LayoutSpareGrid(
                                    GoodTaigiSlotBank.COMMANDS,
                                    onTap = { mark(prefix + it) },
                                    isDimmed = nothingDimmed,
                                    marked = marked?.removePrefix(prefix),
                                    minChipWidth = WIDE_CHIP_WIDTH,
                                )
                            }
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
                UseMenu(uses = LayoutUse.goodTaigi, selected = pendingUse, onSelect = { pendingUse = it })
            }
        }
    }
}

/** An edited draft and the key, bank and layer it was edited in, so undo shows what it changed. */
private class GoodTaigiEdit(
    val draft: GoodTaigiCustomLayout,
    val key: Int?,
    val bank: GoodTaigiSlotBank?,
    val layer: Int,
)

// A saved draft that no longer decodes restores nothing, so the draft starts again from the initial one.
private val DRAFT_SAVER =
    Saver<MutableState<GoodTaigiCustomLayout>, String>(
        save = { GoodTaigiCustomLayout.encodeList(listOf(it.value)) },
        restore = { saved -> GoodTaigiCustomLayout.decodeList(saved).firstOrNull()?.let(::mutableStateOf) },
    )

private val WIDE_CHIP_WIDTH = 88.dp
