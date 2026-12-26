package com.siansiansu.taigikeyboard.ui.tabs.layout

import android.view.HapticFeedbackConstants
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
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
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.i18n.LocalStringResolver
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayoutTables
import com.siansiansu.taigikeyboard.ime.text.layout.FunctionKey
import com.siansiansu.taigikeyboard.ime.text.layout.GridKey
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutKeyGrid
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutKeyGridInteraction
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutPlace
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import com.siansiansu.taigikeyboard.ime.text.layout.accessibilityName
import com.siansiansu.taigikeyboard.ime.text.layout.isFullWidthSymbol
import com.siansiansu.taigikeyboard.ui.components.GALLERY_PREVIEW_ASPECT
import com.siansiansu.taigikeyboard.ui.components.NameDialog
import java.util.Collections

// Custom-layout editor: base chips, the board (fixed) and the spare tray (scrolling), all by taps.
// Tap a key to select it, then a spare and the swap button to replace it, or the trash to remove it. Tap a second key to
// mark both, then the swap button below the board to swap them (function keys within their row). The selected character key's
// long-press list sits in LayoutCalloutStrip below the board: tap two slots and the swap button to
// swap or move, a slot, a tray character and the swap button to fill it, a slot then the trash to empty it. The undo
// button steps back one edit at a time. Nothing is stored until Save; Back discards the draft. A new
// layout arrives named, its use (LayoutUse) chosen on the Layout tab, and Save stores it;
// an edit's Save opens the name dialog to rename it or change its use first. Mirrors iOS LayoutEditorView.

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LayoutEditorScreen(
    tables: CustomLayoutTables,
    initial: CustomLayout,
    isEditing: Boolean,
    onSave: (CustomLayout) -> Unit,
    onNavigateBack: () -> Unit,
) {
    // A saved draft that no longer decodes restores nothing, so the draft starts again from [initial].
    val draftSaver =
        remember(tables) {
            Saver<MutableState<CustomLayout>, String>(
                save = { CustomLayout.encodeList(listOf(it.value)) },
                restore = { saved -> CustomLayout.decodeList(saved, tables).firstOrNull()?.let(::mutableStateOf) },
            )
        }
    var draft by rememberSaveable(saver = draftSaver) { mutableStateOf(initial) }
    var selected by remember { mutableStateOf<LayoutPlace?>(null) }
    // The selected slot of the selected key's long-press list (past its end = an empty slot).
    var selectedCallout by remember { mutableStateOf<Int?>(null) }
    // The key tapped before [selected], marked with it for the swap button; null unless the two can swap.
    var swapPartner by remember { mutableStateOf<LayoutPlace?>(null) }
    // The slot tapped before [selectedCallout], marked with it for the swap button.
    var calloutPartner by remember { mutableStateOf<Int?>(null) }
    // The tray character marked with the selected slot or key for the swap button.
    var markedSpare by remember { mutableStateOf<String?>(null) }
    // The draft before each edit, oldest first.
    val history = remember { mutableStateListOf<CustomLayout>() }
    var selectedKeyCenterX by remember { mutableStateOf<Float?>(null) }
    var showNameDialog by rememberSaveable { mutableStateOf(false) }
    // Where the layout shows, picked in the name dialog; starts from the draft's each time it opens.
    var pendingUse by rememberSaveable { mutableStateOf(LayoutUse.UNIVERSAL) }
    val table = checkNotNull(tables.baseTable(draft.base, draft.script)) { "no ${draft.base} table" }
    val isDark = isSystemInDarkTheme()
    val view = LocalView.current
    // Resolver captured for the name-dialog callback (runs outside composition), so the blank-name
    // fallback resolves under the live display language at save time.
    val stringResolver by rememberUpdatedState(LocalStringResolver.current)

    // The label of the selected character key; null for a function key, a removed key or none. The
    // handlers below call these instead of reading values captured at composition, so two taps before
    // a redraw both see the current draft.
    fun selectedLabel(): String? = (selected as? LayoutPlace.Key)?.let { draft.keys[it.index] }

    // The selected key's long-press list as shown; empty while no character key is selected.
    fun selectedCallouts(): List<String> = selectedLabel()?.let { tables.callouts(draft, it) }.orEmpty()

    // The selected key's list spelled as the tray's chips are.
    val heldChips = remember(draft, selected) { tables.trayForms(selectedCallouts()) }

    fun changeDraft(next: CustomLayout) {
        if (next != draft) {
            history.add(draft)
            draft = next
            swapPartner = null
            calloutPartner = null
            markedSpare = null
            view.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
        }
    }

    fun select(place: LayoutPlace?) {
        selected = place
        selectedCallout = null
        swapPartner = null
        calloutPartner = null
        markedSpare = null
        // The new key reports its centre once laid out; until then the bubble shows no tail.
        selectedKeyCenterX = null
    }

    fun edit(next: CustomLayout) {
        changeDraft(next)
        select(null)
    }

    // A tap never edits, so looking at another key's long-press list changes nothing. A second key that
    // can swap with the selected one (CustomLayout.canSwap: character keys anywhere, function keys within
    // their row) marks the pair for the swap button; a tap after a pair starts over.
    fun tap(place: LayoutPlace) {
        val current = selected
        val isPairing = swapPartner == null && current != null && draft.canSwap(current, place, table)
        select(if (swapPartner == null && current == place) null else place)
        if (isPairing) swapPartner = current
    }

    fun undo() {
        draft = history.removeLastOrNull() ?: return
        select(null)
    }

    // Applies [change] to the selected key's list, then selects slot [nextSlot] (clamped to the first
    // empty slot, or the last one once the list is full), or no slot when null. Filling and removing
    // keep a slot selected: with none, the next tray tap would replace the key itself and drop its list.
    fun editCallouts(
        nextSlot: Int?,
        change: (MutableList<String>) -> Unit,
    ) {
        val label = selectedLabel() ?: return
        changeDraft(tables.withCallouts(draft, label, selectedCallouts().toMutableList().also(change)))
        // Read from the edited draft: a dropped repeat can leave the list unchanged or shorter.
        selectedCallout = nextSlot?.let { minOf(it, selectedCallouts().size, CustomLayout.MAX_CALLOUTS - 1) }
    }

    // A second slot marks the pair for the swap button when either holds an entry, and a tap after a
    // pair starts over. Tapping the selected slot clears it.
    fun tapCallout(index: Int) {
        swapPartner = null
        markedSpare = null
        val current = selectedCallout
        val filled = selectedCallouts().indices
        val isPairing = calloutPartner == null && current != null && current != index && (current in filled || index in filled)
        selectedCallout = if (calloutPartner == null && current == index) null else index
        calloutPartner = if (isPairing) current else null
    }

    // Two entries swap; an entry paired with an empty slot moves to the list's end (entries stay packed
    // at the front).
    fun swapCallouts(
        first: Int,
        second: Int,
    ) {
        // Cleared here too: an entry already last leaves the draft unchanged.
        calloutPartner = null
        val filled = selectedCallouts().indices
        editCallouts(null) {
            if (first in filled && second in filled) {
                Collections.swap(it, first, second)
            } else {
                it.add(it.removeAt(if (first in filled) first else second))
            }
        }
    }

    // Whether [spare] can go on the selected slot (the key's list does not hold it yet; ↻ never), else the selected key.
    fun canPlace(spare: String): Boolean =
        if (selectedCallout != null) {
            spare != CustomLayout.CYCLE_KEY && spare !in heldChips
        } else {
            selected?.let { tables.canReplace(draft, it, spare) } == true
        }

    // A spare that cannot go on the selected key or slot stays in place, dimmed, so the rows keep their columns.
    fun isDimmed(spare: String): Boolean = selected != null && !canPlace(spare)

    // Marks [spare] for the swap button, clearing any pair; tapping the marked spare clears it.
    fun markSpare(spare: String) {
        if (!canPlace(spare)) return
        swapPartner = null
        calloutPartner = null
        markedSpare = spare.takeIf { it != markedSpare }
    }

    // Puts [spare] in slot [index]: replaces an entry (which stays selected), or adds one in an empty
    // slot and moves the selection to the next empty slot, so several characters go in without picking each slot.
    fun fillCallout(
        index: Int,
        spare: String,
    ) {
        val isAdding = index !in selectedCallouts().indices
        editCallouts(if (isAdding) CustomLayout.MAX_CALLOUTS else index) { if (isAdding) it.add(spare) else it[index] = spare }
    }

    // A spare fills the selected long-press slot, else replaces the selected key.
    fun replaceSelected(spare: String) {
        val slot = selectedCallout
        when {
            slot != null -> fillCallout(slot, spare)
            canPlace(spare) -> selected?.let { edit(draft.replaced(it, spare)) }
        }
    }

    // Places the marked spare, else swaps the marked long-press slots, else the marked keys.
    fun swapMarked() {
        val spare = markedSpare
        if (spare != null) {
            markedSpare = null
            replaceSelected(spare)
            return
        }
        val firstSlot = calloutPartner
        val secondSlot = selectedCallout
        if (firstSlot != null && secondSlot != null) {
            swapCallouts(firstSlot, secondSlot)
            return
        }
        val first = swapPartner ?: return
        val second = selected ?: return
        edit(draft.swapped(first, second, table))
    }

    fun removeSelected() {
        val slot = selectedCallout
        if (slot != null) {
            if (slot in selectedCallouts().indices) editCallouts(slot) { it.removeAt(slot) }
            return
        }
        selected?.let { edit(draft.removed(it)) }
    }

    fun restart(base: String) {
        // Keeps the use chosen when the layout was created (iOS `CustomLayout.reset(to:)`).
        tables.fresh(draft.id, draft.name, base, draft.script)?.let { changeDraft(it.copy(isUniversal = draft.isUniversal)) }
        select(null)
    }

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
                .padding(top = 8.dp),
        ) {
            // At most half the height, so a short (landscape) screen still shows a usable board.
            val boardWidth = min(maxWidth - LAYOUT_EDITOR_PADDING * 2, maxHeight * 0.5f * GALLERY_PREVIEW_ASPECT)
            // Below Material 3's compact-height breakpoint (480dp, a phone in landscape) the board and
            // bubble leave the tray no height, so the whole editor scrolls instead of the tray alone.
            val scrollsWhole = maxHeight < 480.dp
            val scrollState = rememberScrollState()
            val label = selectedLabel()
            val callouts = selectedCallouts()
            Column(
                Modifier
                    .fillMaxSize()
                    .then(if (scrollsWhole) Modifier.verticalScroll(scrollState) else Modifier),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                LayoutEditorChips(items = draft.editorBases.map { it.key to it.labelKey }, selected = draft.base, onSelect = ::restart)

                LayoutKeyGrid(
                    rows = remember(draft) { tables.editorRows(draft) },
                    base = draft.base,
                    isDark = isDark,
                    interaction =
                        LayoutKeyGridInteraction(
                            selected = selected,
                            // Only what the next action works on is lit: the bubble's tail still names the key.
                            isSelectionMuted = selectedCallout != null,
                            swapPartner = swapPartner,
                            removedPlaceLabel = L10n.settingsSyllableSeparatorNone,
                            onTap = ::tap,
                            onSelectedKeyCenterX = { selectedKeyCenterX = it },
                        ),
                    modifier =
                        Modifier
                            .align(Alignment.CenterHorizontally)
                            .width(boardWidth)
                            .aspectRatio(GALLERY_PREVIEW_ASPECT)
                            .clip(RoundedCornerShape(10.dp)),
                )

                // Always in place, so the tray never moves: empty slots until a character key is selected.
                val entries = label?.takeIf(CustomLayout::takesCallouts)?.let { callouts }
                LayoutCalloutStrip(
                    entries = entries,
                    isLocked = entries == null && selected?.let { it !in draft.removedPlaces } == true,
                    selectedSlot = selectedCallout,
                    partnerSlot = calloutPartner,
                    tailX = selectedKeyCenterX.takeIf { selected != null },
                    isDark = isDark,
                    onTapSlot = ::tapCallout,
                    modifier = Modifier.padding(horizontal = LAYOUT_EDITOR_PADDING).fillMaxWidth(),
                )

                // Fixed between the bubble and the tray, in thumb reach and always in view.
                LayoutEditorActions(
                    onSwap = ::swapMarked,
                    canSwap = swapPartner != null || calloutPartner != null || markedSpare != null,
                    onUndo = ::undo,
                    canUndo = history.isNotEmpty(),
                    onRemove = ::removeSelected,
                    canRemove = selectedCallout?.let { it in callouts.indices } ?: (selected?.let(draft::canRemove) == true),
                    modifier = Modifier.align(Alignment.CenterHorizontally).width(boardWidth),
                )

                Column(
                    (if (scrollsWhole) Modifier else Modifier.weight(1f))
                        .fillMaxWidth()
                        .then(if (scrollsWhole) Modifier else Modifier.verticalScroll(scrollState))
                        .padding(horizontal = LAYOUT_EDITOR_PADDING, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(28.dp),
                ) {
                    val letters = remember(draft) { tables.trayLetters(draft) }
                    val (halfWidth, fullWidth) = remember(draft) { tables.traySymbols(draft).partition { !isFullWidthSymbol(it) } }
                    if (!draft.hasEmojiKey || letters.isNotEmpty()) {
                        // Tap restores the emoji key at once.
                        val emojiChip: (@Composable (Modifier) -> Unit)? =
                            if (draft.hasEmojiKey) {
                                null
                            } else {
                                { modifier ->
                                    LayoutTrayChip(
                                        onClick = { edit(draft.restoreEmojiKey()) },
                                        description = accessibilityName(GridKey.Face.Function(FunctionKey.EMOJI)),
                                        modifier = modifier,
                                    ) {
                                        Icon(painterResource(R.drawable.ic_sentiment_satisfied), contentDescription = null)
                                    }
                                }
                            }
                        LayoutSpareGrid(letters, onTap = ::markSpare, isDimmed = ::isDimmed, marked = markedSpare, leading = emojiChip)
                    }
                    if (draft.isTps) {
                        // The board's glyphs and the digits, for long-press lists (the spare glyphs show with the letters).
                        val tpsCallouts = remember(draft) { tables.trayTpsCallouts(draft) }
                        LayoutTraySection(L10n.settingsTpsMode) { LayoutSpareGrid(tpsCallouts, onTap = ::markSpare, isDimmed = ::isDimmed, marked = markedSpare) }
                    } else {
                        LayoutTraySection(L10n.layoutTrayTones) { ToneGrid(tables.toneRows, isDimmed = ::isDimmed, marked = markedSpare, onTap = ::markSpare) }
                    }
                    LayoutTraySection(L10n.symbolHalfWidth) { LayoutSpareGrid(halfWidth, onTap = ::markSpare, isDimmed = ::isDimmed, marked = markedSpare) }
                    LayoutTraySection(L10n.symbolFullWidth) { LayoutSpareGrid(fullWidth, onTap = ::markSpare, isDimmed = ::isDimmed, marked = markedSpare) }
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
                    // A copy, so a failed save leaves the draft as it was.
                    onSave(tables.withUse(draft.copy(name = name), pendingUse))
                },
                onDismiss = { showNameDialog = false },
            ) {
                // A TPS layout stays TPS: no menu.
                if (draft.editorUses.size > 1) {
                    UseMenu(uses = draft.editorUses, selected = pendingUse, onSelect = { pendingUse = it })
                }
            }
        }
    }
}

/**
 * Where the layout shows, among [uses] (every use when creating, a romanization layout's three when editing):
 * a dropdown under the name field. Mirrors the iOS details sheet's menu picker.
 */
@Composable
internal fun UseMenu(
    uses: List<LayoutUse>,
    selected: LayoutUse,
    onSelect: (LayoutUse) -> Unit,
) = OptionMenu(L10n.settingsInputMode, uses, selected, { stringRes(it.labelKey) }, onSelect)

/** A dropdown field of the layout dialogs: [label], and one of [options] picked. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun <T> OptionMenu(
    label: String,
    options: List<T>,
    selected: T,
    title: @Composable (T) -> String,
    onSelect: (T) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    ExposedDropdownMenuBox(expanded = expanded, onExpandedChange = { expanded = it }) {
        OutlinedTextField(
            value = title(selected),
            onValueChange = {},
            readOnly = true,
            singleLine = true,
            label = { Text(label) },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded = expanded) },
            modifier = Modifier.menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable),
        )
        ExposedDropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            options.forEach { option ->
                DropdownMenuItem(
                    text = { Text(title(option)) },
                    onClick = {
                        onSelect(option)
                        expanded = false
                    },
                )
            }
        }
    }
}

/** Tone-marked letters, one row per base, columns aligned. */
@Composable
private fun ToneGrid(
    rows: List<List<String>>,
    isDimmed: (String) -> Boolean,
    marked: String?,
    onTap: (String) -> Unit,
) {
    val columns = rows.maxOfOrNull { it.size } ?: 0
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        rows.forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                repeat(columns) { column ->
                    val char = row.getOrNull(column)
                    if (char == null) {
                        Spacer(Modifier.weight(1f))
                    } else {
                        LayoutSpareChip(char, onTap, isDimmed(char), char == marked, Modifier.weight(1f))
                    }
                }
            }
        }
    }
}
