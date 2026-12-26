// Which layout each script (Tâi-lô, Pe̍h-ōe-jī, TPS) has, and the DataStore writes that entering an input
// mode or picking a layout makes. Mirrors iOS SharedSettings § TPS state machine.

package com.siansiansu.taigikeyboard.ime.settings

import androidx.datastore.preferences.core.Preferences
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript

/** The layout chosen for one script: what a card is checked against. Mirrors iOS `ShownLayout`. */
sealed interface ShownLayout {
    data class BuiltIn(
        val key: String,
    ) : ShownLayout

    data class Custom(
        val id: String,
    ) : ShownLayout

    /** The GoodTaigi grid with a custom layout's id; "" for the built-in grid. */
    data class GoodTaigi(
        val layoutId: String,
    ) : ShownLayout
}

/**
 * The layout settings in [stored], changed in memory by the calls below; [writes] is what [PrefHelper] then
 * commits in one transaction. Pure: no DataStore, no cache.
 *
 * The keyboard reads the live values: `INPUT_MODE`, `KEYBOARD_LAYOUT_TYPE` ("tps" exactly while the mode is
 * TPS), the custom layout ids and the grid switch in `GOOD_TAIGI`. Each script's own choice is
 * - Tâi-lô / Pe̍h-ōe-jī: the live romanization selection for the script in `LAYOUT_SCRIPT_OWNER`, the
 *   remembered one ([LayoutScriptMemory]) for the other;
 * - TPS: `TPS_CUSTOM_LAYOUT_ID`;
 * - over both, the GoodTaigi grid for the scripts in `GOOD_TAIGI_SCRIPTS`.
 */
internal class LayoutPicks(
    private val stored: Preferences,
    private val customLayouts: () -> List<CustomLayout>,
) {
    private val prefs = stored.toMutablePreferences()

    val writes: Map<Preferences.Key<*>, Any>
        get() = prefs.asMap().filter { (key, value) -> stored.asMap()[key] != value }

    private val inputMode: String
        get() = prefs[PreferenceKeys.INPUT_MODE] ?: LayoutScript.TL.inputMode

    private val layoutType: String
        get() = prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] ?: DEFAULT_LAYOUT

    private val layoutBeforeTps: String
        get() = prefs[PreferenceKeys.LAYOUT_BEFORE_TPS] ?: DEFAULT_LAYOUT

    private val customLayoutId: String
        get() = prefs[PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID] ?: ""

    private val gridConfig: String
        get() = prefs[PreferenceKeys.GOOD_TAIGI] ?: GoodTaigiLayoutSelection.DEFAULT_CONFIG

    /**
     * The input mode after picking a romanization layout: the live mode, or — while the layout is TPS — the
     * one TPS was entered from. Any mode, English included. Mirrors iOS `romanizationInputMode`.
     */
    val romanizationInputMode: String
        get() = if (layoutType == TPS) prefs[PreferenceKeys.INPUT_MODE_BEFORE_TPS] ?: LayoutScript.TL.inputMode else inputMode

    /** The script a romanization layout picked now is for: [romanizationInputMode]'s, or in English the one used last. */
    val romanizationScript: LayoutScript
        get() = LayoutScript.fromStorage(romanizationInputMode) ?: scriptOwner

    /** The script the live romanization selection belongs to: the live mode's; in English and TPS the one used last. */
    val scriptOwner: LayoutScript
        get() =
            LayoutScript.fromStorage(inputMode)
                ?: LayoutScript.fromStorage(prefs[PreferenceKeys.LAYOUT_SCRIPT_OWNER] ?: "")
                ?: LayoutScript.fromStorage(romanizationInputMode)
                ?: LayoutScript.TL

    /**
     * Enters [mode]. Entering TPS saves the mode and layout to come back to (coming back from an English
     * entered from TPS keeps the saved mode); leaving it restores the layout;
     * entering the other romanization script swaps in its remembered layout. A Taigi mode shows the grid
     * exactly when that script's layout is the grid; English keeps what it was entered from.
     */
    fun enterMode(mode: String) {
        val oldMode = inputMode
        // The live romanization mode owns the live layout, whatever an older version stored.
        LayoutScript.fromStorage(oldMode)?.let { prefs[PreferenceKeys.LAYOUT_SCRIPT_OWNER] = it.inputMode }
        prefs[PreferenceKeys.INPUT_MODE] = mode
        if (mode == ENGLISH && oldMode != ENGLISH) prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] = oldMode
        if (mode == TPS && oldMode != TPS) {
            if (oldMode != ENGLISH || prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] != TPS) prefs[PreferenceKeys.INPUT_MODE_BEFORE_TPS] = oldMode
            if (layoutType != TPS) {
                prefs[PreferenceKeys.LAYOUT_BEFORE_TPS] = layoutType
                prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] = TPS
            }
        } else if (mode != TPS && oldMode == TPS && layoutType == TPS) {
            prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] = layoutBeforeTps
        }
        LayoutScript.fromStorage(mode)?.let(::enterScript)
        if (mode != ENGLISH) showGrid(mode in gridModes)
    }

    private fun enterScript(script: LayoutScript) {
        val owner = LayoutScript.fromStorage(prefs[PreferenceKeys.LAYOUT_SCRIPT_OWNER] ?: "") ?: LayoutScript.TL
        prefs[PreferenceKeys.LAYOUT_SCRIPT_OWNER] = script.inputMode
        if (script == owner) return
        val live = LayoutSelection(layoutType, customLayoutId)
        val next = LayoutScriptMemory.selection(script, remembered(script), live, customLayouts())
        prefs[LayoutScriptMemory.selectionKey(owner)] = live.storage
        prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] = next.base
        prefs[PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID] = next.customId
    }

    private fun remembered(script: LayoutScript): LayoutSelection? = LayoutSelection.fromStorage(prefs[LayoutScriptMemory.selectionKey(script)] ?: "")

    // The romanization layout [script] shows, or will show once entered.
    private fun selection(script: LayoutScript): LayoutSelection {
        val live = LayoutSelection(if (layoutType == TPS) layoutBeforeTps else layoutType, customLayoutId)
        return LayoutScriptMemory.selection(script, if (script == scriptOwner) null else remembered(script), live, customLayouts())
    }

    /**
     * Chooses the built-in [layout] for the script it belongs to: TPS for "tps", else the romanization script
     * in use. The mode moves with it: into TPS, or out of it to the mode TPS was entered from. The choice ends
     * that script's custom layout and grid only.
     */
    fun pickBuiltIn(layout: String) {
        if (layout == TPS) {
            enterMode(TPS)
            prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] = TPS
            prefs[PreferenceKeys.TPS_CUSTOM_LAYOUT_ID] = ""
            chooseGrid(false, TPS)
            return
        }
        if (layoutType == TPS) enterMode(romanizationInputMode)
        keepOtherScriptLayout()
        prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] = layout
        prefs[PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID] = ""
        chooseGrid(false, scriptOwner.inputMode)
    }

    // Before a pick for the owner script: a script without a memory of its own shows the live selection, so
    // what it shows now is stored, or the pick would change it too.
    private fun keepOtherScriptLayout() {
        val owner = scriptOwner
        val other = if (owner == LayoutScript.TL) LayoutScript.POJ else LayoutScript.TL
        if (remembered(other) != null) return
        prefs[LayoutScriptMemory.selectionKey(other)] = selection(other).storage
        prefs[PreferenceKeys.LAYOUT_SCRIPT_OWNER] = owner.inputMode
    }

    /**
     * Selects [layout] for the script it shows in: a TPS one enters TPS, a one-script one its script, a
     * universal one keeps the romanization script in use.
     */
    fun pickCustom(layout: CustomLayout) {
        if (!layout.isTps && !layout.isUniversal) enterMode(layout.script.inputMode)
        pickBuiltIn(layout.base)
        prefs[if (layout.isTps) PreferenceKeys.TPS_CUSTOM_LAYOUT_ID else PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID] = layout.id
    }

    /** Makes the GoodTaigi grid the layout of [mode] and enters it, with the custom layout [layoutId] ("" for the built-in grid). */
    fun pickGoodTaigi(
        mode: String,
        layoutId: String,
    ) {
        enterMode(mode)
        chooseGrid(true, mode)
        prefs[GoodTaigiLayoutSelection.idKey(prefs, mode)] = layoutId
    }

    /**
     * Makes [choice] the layout of [mode] ("tl", "poj" or "tps") and of no other, leaving the input mode alone:
     * what a card on the Layout tab does. The keyboard's own picks above also enter a mode. Mirrors iOS
     * `chooseLayout`.
     */
    fun choose(
        choice: ShownLayout,
        mode: String,
    ) {
        when (choice) {
            is ShownLayout.GoodTaigi -> {
                markGrid(true, mode)
                prefs[GoodTaigiLayoutSelection.idKey(prefs, mode)] = choice.layoutId
            }

            is ShownLayout.BuiltIn -> {
                setSelection(LayoutSelection(choice.key, ""), mode)
                markGrid(false, mode)
            }

            is ShownLayout.Custom -> {
                chooseCustom(customLayouts().firstOrNull { it.id == choice.id } ?: return, mode)
                return
            }
        }
        showGridIfLive(mode)
    }

    private fun chooseCustom(
        layout: CustomLayout,
        mode: String,
    ) {
        setSelection(LayoutSelection(layout.base, layout.id), mode)
        markGrid(false, mode)
        showGridIfLive(mode)
    }

    // After a choice for [mode]: the keyboard's grid switch follows it when [mode] is what shows now.
    private fun showGridIfLive(mode: String) {
        // English shows the layout of the mode it was entered from.
        val shownMode = if (inputMode == ENGLISH) prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] ?: LayoutScript.TL.inputMode else inputMode
        if (mode == shownMode) showGrid(mode in gridModes)
    }

    /**
     * Makes [layout], being saved, the layout of every script it shows in, leaving the input mode alone. Called
     * before it replaces its saved version: a script that had it and that the edit takes it from keeps the base it had.
     * Mirrors iOS `saveCustomLayout`.
     */
    fun chooseSaved(layout: CustomLayout) {
        // Read first: storing one script's layout can store the other's too ([keepOtherScriptLayout]).
        val left =
            LayoutScript.entries
                .associateWith(::selection)
                .filter { (script, old) -> old.customId == layout.id && !layout.use.showsIn(script.inputMode) }
        for ((script, old) in left) setSelection(LayoutSelection(old.base, ""), script.inputMode)
        for (mode in layout.use.inputModes) chooseCustom(layout, mode)
    }

    // Stores [mode]'s layout below the grid: the live pair for the script that owns it (its base waits in
    // LAYOUT_BEFORE_TPS during TPS), the remembered selection for the other, the TPS slot for TPS.
    private fun setSelection(
        selection: LayoutSelection,
        mode: String,
    ) {
        val script = LayoutScript.fromStorage(mode)
        if (script == null) {
            prefs[PreferenceKeys.TPS_CUSTOM_LAYOUT_ID] = selection.customId
            return
        }
        val owner = scriptOwner
        if (script == owner) {
            keepOtherScriptLayout()
            prefs[if (inputMode == TPS) PreferenceKeys.LAYOUT_BEFORE_TPS else PreferenceKeys.KEYBOARD_LAYOUT_TYPE] = selection.base
            prefs[PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID] = selection.customId
        } else {
            prefs[LayoutScriptMemory.selectionKey(script)] = selection.storage
        }
        prefs[PreferenceKeys.LAYOUT_SCRIPT_OWNER] = owner.inputMode
    }

    private val gridModes: Set<String>
        get() = GoodTaigiLayoutSelection.gridModes(prefs)

    // Makes the grid the layout of [mode], or not, and shows the choice; the other scripts keep theirs.
    private fun chooseGrid(
        isChosen: Boolean,
        mode: String,
    ) {
        markGrid(isChosen, mode)
        showGrid(isChosen)
    }

    // Stores whether the grid is the layout of [mode]; what the keyboard shows now is [showGrid].
    private fun markGrid(
        isChosen: Boolean,
        mode: String,
    ) {
        val modes = if (isChosen) gridModes + mode else gridModes - mode
        if (PreferenceKeys.GOOD_TAIGI_SCRIPTS !in prefs) {
            // From here on Pe̍h-ōe-jī reads its own id; until now it showed the shared one.
            prefs[PreferenceKeys.POJ_GOOD_TAIGI_LAYOUT_ID] = prefs[PreferenceKeys.GOOD_TAIGI_LAYOUT_ID] ?: ""
        }
        prefs[PreferenceKeys.GOOD_TAIGI_SCRIPTS] = modes.sorted().joinToString(",")
    }

    // The config's first flag is what the keyboard shows now, English included.
    private fun showGrid(isShown: Boolean) {
        if (GoodTaigiLayoutSelection.isGridOn(gridConfig) != isShown) prefs[PreferenceKeys.GOOD_TAIGI] = (if (isShown) "1" else "0") + gridConfig.drop(1)
    }

    /** The layout chosen for [mode] ("tl", "poj" or "tps"), whichever mode is live. */
    fun shownLayout(mode: String): ShownLayout {
        if (mode in gridModes) {
            val layouts = GoodTaigiCustomLayout.decodeList(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] ?: GoodTaigiLayoutSelection.DEFAULT_LAYOUTS)
            val selectedId = prefs[GoodTaigiLayoutSelection.idKey(prefs, mode)] ?: ""
            return ShownLayout.GoodTaigi(GoodTaigiCustomLayout.active(layouts, selectedId, mode)?.id ?: "")
        }
        val selection =
            LayoutScript.fromStorage(mode)?.let(::selection)
                ?: LayoutSelection(TPS, CustomLayout.active(customLayouts(), prefs[PreferenceKeys.TPS_CUSTOM_LAYOUT_ID] ?: "", TPS)?.id ?: "")
        return if (selection.customId.isEmpty()) ShownLayout.BuiltIn(selection.base) else ShownLayout.Custom(selection.customId)
    }

    private companion object {
        const val TPS = CustomLayout.TPS_BASE
        const val ENGLISH = "english"
        const val DEFAULT_LAYOUT = "phahTaigi"
    }
}
