package com.siansiansu.taigikeyboard.ui.tabs.layout

import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.annotation.DrawableRes
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.siansiansu.taigikeyboard.i18n.LocalStringResolver
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.i18n.generated.commonDuplicateName
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayoutLink
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayoutTables
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOption
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOptions
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutKeyGrid
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import com.siansiansu.taigikeyboard.settings.GoodTaigiEditorActivity
import com.siansiansu.taigikeyboard.settings.LayoutEditorActivity
import com.siansiansu.taigikeyboard.ui.components.GalleryActionMenu
import com.siansiansu.taigikeyboard.ui.components.GalleryCard
import com.siansiansu.taigikeyboard.ui.components.GalleryCardAction
import com.siansiansu.taigikeyboard.ui.components.GalleryCardMenu
import com.siansiansu.taigikeyboard.ui.components.GalleryCreateCard
import com.siansiansu.taigikeyboard.ui.components.GalleryScreenshot
import com.siansiansu.taigikeyboard.ui.components.GalleryShelf
import com.siansiansu.taigikeyboard.ui.components.NameDialog
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

// Layout tab main screen: shelves of layout cards (shared gallery chrome with the Theme tab) —
// Custom Layouts (a create card whose menu picks a regular keyboard or a GoodTaigi one and whose dialog
// names the layout and picks where it shows, then opens LayoutEditorActivity / GoodTaigiEditorActivity; then the user's layouts with an
// apply / edit / share / duplicate / delete menu; a link pasted into the create dialog adds the layout
// it carries instead, whichever kind the dialog is for), Universal (one key table for both scripts),
// Tâi-lô and Pe̍h-ōe-jī (the layouts whose POJ keys differ, once per script), Phonetic Symbols; each script shelf ends
// with its GoodTaigi card.
// A Tâi-lô / Pe̍h-ōe-jī card applies its layout and switches the input mode to that script.
// Mirrors iOS LayoutTab.

// One Layout-tab card: a layout plus, on the Tâi-lô / Pe̍h-ōe-jī shelves, the script it applies
// (null: the card writes the layout only).
internal data class LayoutChoice(
    val option: KeyboardLayoutOption,
    val script: LayoutScript?,
) {
    @get:DrawableRes
    val previewRes: Int
        get() = option.previewRes(script?.inputMode ?: LayoutScript.TL.inputMode)

    // A script card is selected only in its own input mode (English or TPS selects neither);
    // a layout-only card follows the stored layout.
    fun isSelected(
        layout: String,
        inputMode: String,
    ): Boolean = layout == option.key && (script == null || inputMode == script.inputMode)
}

internal data class LayoutShelf(
    val titleKey: StringKey,
    val choices: List<LayoutChoice>,
    // The input mode of the GoodTaigi card that ends the shelf; null on the Universal shelf.
    val goodTaigiMode: String? = null,
)

internal val layoutShelves: List<LayoutShelf> =
    KeyboardLayoutOptions.romanization.partition { it.sharesTableAcrossScripts }.let { (universal, perScript) ->
        listOf(
            LayoutShelf(StringKey.LAYOUT_COMMON_LAYOUTS_SECTION, universal.map { LayoutChoice(it, null) }),
            LayoutShelf(StringKey.LAYOUT_TL_LAYOUTS_SECTION, perScript.map { LayoutChoice(it, LayoutScript.TL) }, goodTaigiMode = "tl"),
            LayoutShelf(StringKey.LAYOUT_POJ_LAYOUTS_SECTION, perScript.map { LayoutChoice(it, LayoutScript.POJ) }, goodTaigiMode = "poj"),
            LayoutShelf(StringKey.LAYOUT_TPS_LAYOUTS_SECTION, KeyboardLayoutOptions.phonetic.map { LayoutChoice(it, null) }, goodTaigiMode = "tps"),
        )
    }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LayoutScreen(
    prefs: PrefHelper,
    tables: CustomLayoutTables,
) {
    val grid by remember(prefs) { prefs.observeGoodTaigi() }.collectAsStateWithLifecycle(initialValue = prefs.goodTaigi)
    val gridActive = grid.startsWith("1")
    val selectedLayout by prefs
        .observeKeyboardLayoutType()
        .collectAsStateWithLifecycle(initialValue = prefs.keyboardLayoutType)
    val inputMode by prefs
        .observeInputMode()
        .collectAsStateWithLifecycle(initialValue = prefs.inputMode)
    val activeCustomLayout by remember(prefs) { prefs.observeActiveCustomLayout() }
        .collectAsStateWithLifecycle(initialValue = remember(prefs) { prefs.activeCustomLayout })
    val customLayouts by remember(prefs) { prefs.observeCustomLayouts() }
        .collectAsStateWithLifecycle(initialValue = remember(prefs) { prefs.loadCustomLayouts() })
    val goodTaigiLayouts by remember(prefs) { prefs.observeGoodTaigiLayouts() }
        .collectAsStateWithLifecycle(initialValue = remember(prefs) { prefs.loadGoodTaigiLayouts() })
    val activeGoodTaigiLayout by remember(prefs) { prefs.observeActiveGoodTaigiLayout() }
        .collectAsStateWithLifecycle(initialValue = remember(prefs) { prefs.activeGoodTaigiLayout })
    val context = LocalContext.current
    val stringResolver = LocalStringResolver.current
    val isDark = isSystemInDarkTheme()
    var showCreateMenu by remember { mutableStateOf(false) }
    // The create dialog names a GoodTaigi layout, not a regular one.
    var createsGoodTaigi by rememberSaveable { mutableStateOf(false) }
    var showCreateDialog by rememberSaveable { mutableStateOf(false) }
    // Where the new layout shows, picked in the create dialog; starts from the new draft's each time it opens.
    var createUse by rememberSaveable { mutableStateOf(LayoutUse.UNIVERSAL) }
    // A shared layout link pasted into the create dialog; when set, OK imports it instead of creating.
    var createLink by rememberSaveable { mutableStateOf("") }
    // Each kind has its own cap.
    val canCreateLayout = customLayouts.size < CustomLayout.MAX_CUSTOM_LAYOUTS
    val canCreateGoodTaigiLayout = goodTaigiLayouts.size < GoodTaigiCustomLayout.MAX_LAYOUTS
    val startCreating: (Boolean, LayoutUse) -> Unit = { goodTaigi, use ->
        createsGoodTaigi = goodTaigi
        createUse = use
        createLink = ""
        showCreateDialog = true
    }
    // A built-in card is selected only while no custom layout is (iOS LayoutTab), so tapping the
    // base of the active custom layout selects the built-in one.
    val isChoiceSelected: (LayoutChoice) -> Boolean = { choice ->
        !gridActive && activeCustomLayout == null && choice.isSelected(selectedLayout, inputMode)
    }

    val selectChoice: (LayoutChoice) -> Unit = { choice ->
        if (!isChoiceSelected(choice)) {
            val script = choice.script
            if (script == null) {
                prefs.keyboardLayoutType = choice.option.key
            } else {
                prefs.setKeyboardLayoutAndInputMode(choice.option.key, script.inputMode)
            }
        }
    }

    val scrollBehavior = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()

    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
        topBar = {
            LargeTopAppBar(
                title = {
                    Text(
                        text = L10n.navTabLayout,
                        style = MaterialTheme.typography.headlineLarge,
                    )
                },
                expandedHeight = AppStyle.largeTopAppBarExpandedHeight,
                colors =
                    TopAppBarDefaults.topAppBarColors(
                        containerColor = MaterialTheme.colorScheme.surfaceContainer,
                        scrolledContainerColor = MaterialTheme.colorScheme.surfaceContainer,
                    ),
                scrollBehavior = scrollBehavior,
            )
        },
    ) { innerPadding ->
        Column(
            modifier =
                Modifier
                    .fillMaxSize()
                    .padding(innerPadding)
                    .verticalScroll(rememberScrollState())
                    .padding(bottom = AppStyle.scrollContentBottomPadding),
            verticalArrangement = Arrangement.spacedBy(AppStyle.sectionSpacing),
        ) {
            GalleryShelf(L10n.layoutCustomLayoutsSection) {
                // Create-new card leads the shelf, hidden once both caps are reached (mirrors iOS).
                if (canCreateLayout || canCreateGoodTaigiLayout) {
                    GalleryCreateCard(
                        title = L10n.layoutCreateNewLayout,
                        onClick = { showCreateMenu = true },
                        menu = {
                            GalleryActionMenu(
                                expanded = showCreateMenu,
                                onDismiss = { showCreateMenu = false },
                                actions =
                                    listOf(
                                        GalleryCardAction(L10n.layoutRegularKeyboard, isEnabled = canCreateLayout) {
                                            startCreating(false, LayoutEditorActivity.newDraft(prefs, tables).use)
                                        },
                                        GalleryCardAction(L10n.layoutGoodTaigi, isEnabled = canCreateGoodTaigiLayout) {
                                            startCreating(true, if (inputMode == "tps") LayoutUse.TPS else LayoutUse.UNIVERSAL)
                                        },
                                    ),
                            )
                        },
                    )
                }
                customLayouts.forEach { layout ->
                    GalleryCard(
                        title = layout.name,
                        isSelected = !gridActive && activeCustomLayout?.id == layout.id,
                        onClick = { prefs.applyCustomLayout(layout) },
                        preview = {
                            LayoutKeyGrid(
                                rows = tables.previewRows(layout),
                                base = layout.base,
                                isDark = isDark,
                                modifier = Modifier.fillMaxSize().semantics { contentDescription = layout.name },
                            )
                        },
                        accessory = {
                            GalleryCardMenu(
                                contentDescription = layout.name,
                                actions =
                                    buildList {
                                        add(GalleryCardAction(L10n.themeCardMenuApply) { prefs.applyCustomLayout(layout) })
                                        add(
                                            GalleryCardAction(L10n.commonEdit) {
                                                context.startActivity(LayoutEditorActivity.editIntent(context, layout.id))
                                            },
                                        )
                                        // Text only, like the menu's other items (ui-style-guide § External links exception).
                                        add(
                                            GalleryCardAction(L10n.layoutShare) {
                                                shareLayoutLink(context, CustomLayoutLink.text(layout))
                                            },
                                        )
                                        // A new layout, so hidden at the cap like the create card (mirrors iOS).
                                        if (canCreateLayout) {
                                            add(GalleryCardAction(L10n.commonDuplicate) { prefs.duplicateCustomLayout(layout, stringResolver.commonDuplicateName(layout.name)) })
                                        }
                                        add(GalleryCardAction(L10n.commonDelete, isDestructive = true) { prefs.deleteCustomLayout(layout.id) })
                                    },
                            )
                        },
                    )
                }
                goodTaigiLayouts.forEach { layout ->
                    GalleryCard(
                        title = layout.name,
                        isSelected = activeGoodTaigiLayout?.id == layout.id,
                        onClick = { prefs.applyGoodTaigiLayout(layout) },
                        preview = {
                            GalleryScreenshot(
                                previewRes = KeyboardLayoutOptions.goodTaigiPreviews.getValue(layout.use.cardMode(inputMode)),
                                title = layout.name,
                            )
                        },
                        accessory = {
                            GalleryCardMenu(
                                contentDescription = layout.name,
                                actions =
                                    buildList {
                                        add(GalleryCardAction(L10n.themeCardMenuApply) { prefs.applyGoodTaigiLayout(layout) })
                                        add(
                                            GalleryCardAction(L10n.commonEdit) {
                                                context.startActivity(GoodTaigiEditorActivity.editIntent(context, layout.id))
                                            },
                                        )
                                        add(
                                            GalleryCardAction(L10n.layoutShare) {
                                                shareLayoutLink(context, CustomLayoutLink.text(layout))
                                            },
                                        )
                                        if (canCreateGoodTaigiLayout) {
                                            add(GalleryCardAction(L10n.commonDuplicate) { prefs.duplicateGoodTaigiLayout(layout, stringResolver.commonDuplicateName(layout.name)) })
                                        }
                                        add(GalleryCardAction(L10n.commonDelete, isDestructive = true) { prefs.deleteGoodTaigiLayout(layout.id) })
                                    },
                            )
                        },
                    )
                }
            }

            layoutShelves.forEach { shelf ->
                GalleryShelf(stringRes(shelf.titleKey)) {
                    shelf.choices.forEach { choice ->
                        val title = stringRes(choice.option.labelKey)
                        GalleryCard(
                            title = title,
                            isSelected = isChoiceSelected(choice),
                            onClick = { selectChoice(choice) },
                            preview = { GalleryScreenshot(previewRes = choice.previewRes, title = title) },
                        )
                    }
                    shelf.goodTaigiMode?.let { mode ->
                        val title = L10n.layoutGoodTaigi
                        GalleryCard(
                            title = title,
                            isSelected = gridActive && activeGoodTaigiLayout == null && inputMode == mode,
                            onClick = { prefs.selectGoodTaigi(mode) },
                            preview = { GalleryScreenshot(previewRes = KeyboardLayoutOptions.goodTaigiPreviews.getValue(mode), title = title) },
                        )
                    }
                }
            }
        }
    }

    if (showCreateDialog) {
        NameDialog(
            title = L10n.layoutNameHeader,
            placeholder = L10n.layoutEditorTitleNew,
            initialName = "",
            confirmLabel = L10n.commonOk,
            onConfirm = { entered ->
                showCreateDialog = false
                val defaultName = stringResolver.resolve(StringKey.LAYOUT_EDITOR_TITLE_NEW)
                val link = createLink.trim()
                if (link.isEmpty()) {
                    val name = entered.trim().ifEmpty { defaultName }
                    context.startActivity(
                        if (createsGoodTaigi) {
                            GoodTaigiEditorActivity.createIntent(context, name, createUse)
                        } else {
                            LayoutEditorActivity.createIntent(context, name, createUse)
                        },
                    )
                } else {
                    // The link says which kind it is, and carries its own name and use; the name field is for a new layout only.
                    val isImported =
                        CustomLayoutLink.layout(link, tables)?.let { prefs.importCustomLayout(it.copy(name = it.name.trim().ifEmpty { defaultName })) }
                            ?: CustomLayoutLink.goodTaigiLayout(link, GridSettings::defaultSlots)?.let { prefs.importGoodTaigiLayout(it.copy(name = it.name.trim().ifEmpty { defaultName })) }
                            ?: false
                    if (!isImported) {
                        Toast.makeText(context, stringResolver.resolve(StringKey.COMMON_IMPORT_FAILED), Toast.LENGTH_SHORT).show()
                    }
                }
            },
            onDismiss = { showCreateDialog = false },
        ) {
            UseMenu(uses = LayoutUse.entries, selected = createUse, onSelect = { createUse = it })
            OutlinedTextField(
                value = createLink,
                // Longer text never holds a link the reader accepts; the cap keeps saved state small.
                onValueChange = { if (it.length <= CustomLayoutLink.MAX_LENGTH) createLink = it },
                singleLine = true,
                placeholder = { Text(L10n.layoutImportLayout) },
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii, autoCorrectEnabled = false),
            )
        }
    }
}

/** Opens the system chooser with [link] as plain text; copy, mail and chat apps come from it. */
private fun shareLayoutLink(
    context: Context,
    link: String,
) {
    val send =
        Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, link)
        }
    context.startActivity(Intent.createChooser(send, null))
}
