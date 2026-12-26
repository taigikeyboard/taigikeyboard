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
import com.siansiansu.taigikeyboard.ime.settings.ShownLayout
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayoutLink
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayoutTables
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOption
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOptions
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutKeyGrid
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import com.siansiansu.taigikeyboard.settings.GoodTaigiEditorActivity
import com.siansiansu.taigikeyboard.settings.LayoutEditorActivity
import com.siansiansu.taigikeyboard.ui.components.GalleryCard
import com.siansiansu.taigikeyboard.ui.components.GalleryCardAction
import com.siansiansu.taigikeyboard.ui.components.GalleryCardMenu
import com.siansiansu.taigikeyboard.ui.components.GalleryCreateCard
import com.siansiansu.taigikeyboard.ui.components.GalleryScreenshot
import com.siansiansu.taigikeyboard.ui.components.GalleryShelf
import com.siansiansu.taigikeyboard.ui.components.NameDialog
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

// Layout tab main screen: shelves of layout cards that work as the Theme tab's do. A tap on a card applies it, its menu
// does the rest, and one create card leads the Custom Layouts shelf. No shelf is ever empty, so adding or deleting a
// layout only changes how far one scrolls, never the page's height.
//
// - Custom Layouts: the user's layouts, regular and GoodTaigi, grouped by where they show (LayoutUse, the line under the
//   name). A card applies its layout to every script it shows in and is checked while any script has it. Its menu
//   applies, edits, shares, duplicates or deletes. The create card (hidden once both kinds are at their cap) asks the
//   name, the kind and the use, then opens LayoutEditorActivity / GoodTaigiEditorActivity; a link pasted there adds the
//   layout it carries instead.
// - Tâi-lô / Pe̍h-ōe-jī / Phonetic Symbols: the built-in layouts, GoodTaigi last. A card applies to its shelf's script
//   only; Customize starts a new layout from it.
//
// Each script has its own layout, and no card changes the input mode. Mirrors iOS LayoutTab.

/** One script's shelf: the input mode its cards set the layout of and the built-in layouts it offers. */
internal data class LayoutShelf(
    val inputMode: String,
    val titleKey: StringKey,
    val options: List<KeyboardLayoutOption>,
)

internal val layoutShelves: List<LayoutShelf> =
    listOf(
        LayoutShelf("tl", StringKey.SETTINGS_TL_MODE, KeyboardLayoutOptions.romanization),
        LayoutShelf("poj", StringKey.SETTINGS_POJ_MODE, KeyboardLayoutOptions.romanization),
        LayoutShelf("tps", StringKey.SETTINGS_TPS_MODE, KeyboardLayoutOptions.phonetic),
    )

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LayoutScreen(
    prefs: PrefHelper,
    tables: CustomLayoutTables,
) {
    val shownLayouts by remember(prefs) { prefs.observeShownLayouts() }
        .collectAsStateWithLifecycle(initialValue = remember(prefs) { prefs.shownLayouts })
    val inputMode by prefs
        .observeInputMode()
        .collectAsStateWithLifecycle(initialValue = prefs.inputMode)
    val customLayouts by remember(prefs) { prefs.observeCustomLayouts() }
        .collectAsStateWithLifecycle(initialValue = remember(prefs) { prefs.loadCustomLayouts() })
    val goodTaigiLayouts by remember(prefs) { prefs.observeGoodTaigiLayouts() }
        .collectAsStateWithLifecycle(initialValue = remember(prefs) { prefs.loadGoodTaigiLayouts() })
    val context = LocalContext.current
    val stringResolver = LocalStringResolver.current
    var createKind by rememberSaveable { mutableStateOf(LayoutKind.REGULAR) }
    // The built-in card a new layout is customized from: its shelf's mode, and its layout (null for the grid). No mode
    // = the create card.
    var customizedMode by rememberSaveable { mutableStateOf<String?>(null) }
    var customizedBase by rememberSaveable { mutableStateOf<String?>(null) }
    var createName by rememberSaveable { mutableStateOf("") }
    var showCreateDialog by rememberSaveable { mutableStateOf(false) }
    // Where the new layout shows, picked in the create dialog.
    var createUse by rememberSaveable { mutableStateOf(LayoutUse.UNIVERSAL) }
    // A shared layout link pasted into the create dialog; when set, OK imports it instead of creating.
    var createLink by rememberSaveable { mutableStateOf("") }
    // Each kind has its own cap.
    val canCreateLayout = customLayouts.size < CustomLayout.MAX_CUSTOM_LAYOUTS
    val canCreateGoodTaigiLayout = goodTaigiLayouts.size < GoodTaigiCustomLayout.MAX_LAYOUTS
    val kindsBelowCap = LayoutKind.entries.filter { if (it == LayoutKind.GOOD_TAIGI) canCreateGoodTaigiLayout else canCreateLayout }
    val startCreating: () -> Unit = {
        createKind = kindsBelowCap.first()
        createName = ""
        createUse = if (inputMode == "tps") LayoutUse.TPS else LayoutUse.UNIVERSAL
        if (createKind == LayoutKind.GOOD_TAIGI) createUse = createUse.goodTaigiUse(prefs.layoutScriptOwner.inputMode)
        customizedMode = null
        customizedBase = null
        createLink = ""
        showCreateDialog = true
    }
    // [base] is null for the grid.
    val customize: (String, String?, String) -> Unit = { title, base, mode ->
        createKind = if (base == null) LayoutKind.GOOD_TAIGI else LayoutKind.REGULAR
        createName = title
        createUse = LayoutUse.entries.first { it.storageValue == mode }
        customizedMode = mode
        customizedBase = base
        createLink = ""
        showCreateDialog = true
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
                // Hidden once both caps are reached, as on the Theme tab.
                if (kindsBelowCap.isNotEmpty()) {
                    GalleryCreateCard(title = L10n.layoutCreateNewLayout, onClick = startCreating, reservesSubtitle = true)
                }
                LayoutUse.entries.forEach { use ->
                    customLayouts.filter { it.use == use }.forEach { layout ->
                        CustomCard(
                            name = layout.name,
                            use = use,
                            isSelected = ShownLayout.Custom(layout.id) in shownLayouts.values,
                            onApply = { prefs.chooseLayout(ShownLayout.Custom(layout.id), use.inputModes) },
                            onEdit = { context.startActivity(LayoutEditorActivity.editIntent(context, layout.id)) },
                            onShare = { shareLayoutLink(context, CustomLayoutLink.text(layout)) },
                            onDuplicate = { prefs.duplicateCustomLayout(layout, stringResolver.commonDuplicateName(layout.name)) }.takeIf { canCreateLayout },
                            onDelete = { prefs.deleteCustomLayout(layout.id) },
                        ) { CustomLayoutPreview(layout, tables) }
                    }
                    goodTaigiLayouts.filter { it.use == use }.forEach { layout ->
                        CustomCard(
                            name = layout.name,
                            use = use,
                            isSelected = ShownLayout.GoodTaigi(layout.id) in shownLayouts.values,
                            onApply = { prefs.chooseLayout(ShownLayout.GoodTaigi(layout.id), use.inputModes) },
                            onEdit = { context.startActivity(GoodTaigiEditorActivity.editIntent(context, layout.id)) },
                            onShare = { shareLayoutLink(context, CustomLayoutLink.text(layout)) },
                            onDuplicate = { prefs.duplicateGoodTaigiLayout(layout, stringResolver.commonDuplicateName(layout.name)) }.takeIf { canCreateGoodTaigiLayout },
                            onDelete = { prefs.deleteGoodTaigiLayout(layout.id) },
                        ) {
                            GalleryScreenshot(
                                previewRes = KeyboardLayoutOptions.goodTaigiPreviews.getValue(use.cardMode(inputMode)),
                                title = layout.name,
                            )
                        }
                    }
                }
            }

            layoutShelves.forEach { shelf ->
                val mode = shelf.inputMode
                GalleryShelf(stringRes(shelf.titleKey)) {
                    shelf.options.forEach { option ->
                        val title = stringRes(option.labelKey)
                        val choice = ShownLayout.BuiltIn(option.key)
                        BuiltInCard(
                            title = title,
                            previewRes = option.previewRes(mode),
                            isSelected = shownLayouts[mode] == choice,
                            onApply = { prefs.chooseLayout(choice, listOf(mode)) },
                            onCustomize = { customize(title, option.key, mode) }.takeIf { canCreateLayout },
                        )
                    }
                    val title = L10n.layoutGoodTaigi
                    val choice = ShownLayout.GoodTaigi("")
                    BuiltInCard(
                        title = title,
                        previewRes = KeyboardLayoutOptions.goodTaigiPreviews.getValue(mode),
                        isSelected = shownLayouts[mode] == choice,
                        onApply = { prefs.chooseLayout(choice, listOf(mode)) },
                        onCustomize = { customize(title, null, mode) }.takeIf { canCreateGoodTaigiLayout },
                    )
                }
            }
        }
    }

    if (showCreateDialog) {
        NameDialog(
            title = L10n.layoutNameHeader,
            placeholder = L10n.layoutEditorTitleNew,
            initialName = createName,
            confirmLabel = L10n.commonOk,
            onConfirm = { entered ->
                showCreateDialog = false
                val defaultName = stringResolver.resolve(StringKey.LAYOUT_EDITOR_TITLE_NEW)
                val link = createLink.trim()
                if (link.isEmpty()) {
                    val name = entered.trim().ifEmpty { defaultName }
                    context.startActivity(
                        if (createKind == LayoutKind.GOOD_TAIGI) {
                            GoodTaigiEditorActivity.createIntent(context, name, createUse)
                        } else {
                            LayoutEditorActivity.createIntent(context, name, createUse, customizedBase, customizedMode)
                        },
                    )
                } else {
                    // The link says which kind it is, and carries its own name and use (one script for a universal GoodTaigi layout); the name field is for a new layout only.
                    val isImported =
                        CustomLayoutLink.layout(link, tables)?.let { prefs.importCustomLayout(it.copy(name = it.name.trim().ifEmpty { defaultName })) }
                            ?: CustomLayoutLink.goodTaigiLayout(link, GridSettings::defaultSlots)?.let { prefs.importGoodTaigiLayout(it.copy(name = it.name.trim().ifEmpty { defaultName }, use = it.use.goodTaigiUse(prefs.layoutScriptOwner.inputMode))) }
                            ?: false
                    if (!isImported) {
                        Toast.makeText(context, stringResolver.resolve(StringKey.COMMON_IMPORT_FAILED), Toast.LENGTH_SHORT).show()
                    }
                }
            },
            onDismiss = { showCreateDialog = false },
        ) {
            val isBlank = customizedMode == null
            if (isBlank) {
                OptionMenu(L10n.settingsKeyboardLayout, kindsBelowCap, createKind, { stringRes(it.labelKey) }, onSelect = {
                    createKind = it
                    if (it == LayoutKind.GOOD_TAIGI) createUse = createUse.goodTaigiUse(prefs.layoutScriptOwner.inputMode)
                })
            }
            // A regular layout keeps to the uses its base table serves.
            val uses =
                when {
                    createKind == LayoutKind.GOOD_TAIGI -> LayoutUse.goodTaigi
                    customizedBase == null -> LayoutUse.entries
                    customizedMode == "tps" -> listOf(LayoutUse.TPS)
                    else -> LayoutUse.romanization
                }
            if (uses.size > 1) UseMenu(uses = uses, selected = createUse, onSelect = { createUse = it })
            if (isBlank) {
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
}

/** The keyboard a custom layout is for. Mirrors iOS `LayoutKind`. */
private enum class LayoutKind(
    val labelKey: StringKey,
) {
    REGULAR(StringKey.LAYOUT_REGULAR_KEYBOARD),
    GOOD_TAIGI(StringKey.LAYOUT_GOOD_TAIGI),
}

/** A saved layout's card, with [use] under its name. [onDuplicate] is null at the cap. */
@Composable
private fun CustomCard(
    name: String,
    use: LayoutUse,
    isSelected: Boolean,
    onApply: () -> Unit,
    onEdit: () -> Unit,
    onShare: () -> Unit,
    onDuplicate: (() -> Unit)?,
    onDelete: () -> Unit,
    preview: @Composable () -> Unit,
) {
    GalleryCard(
        title = name,
        subtitle = stringRes(use.labelKey),
        isSelected = isSelected,
        onClick = onApply,
        preview = preview,
        accessory = {
            GalleryCardMenu(
                contentDescription = name,
                actions =
                    buildList {
                        add(GalleryCardAction(L10n.themeCardMenuApply, onClick = onApply))
                        add(GalleryCardAction(L10n.commonEdit, onClick = onEdit))
                        // Text only, like the menu's other items (ui-style-guide § External links exception).
                        add(GalleryCardAction(L10n.layoutShare, onClick = onShare))
                        onDuplicate?.let { add(GalleryCardAction(L10n.commonDuplicate, onClick = it)) }
                        add(GalleryCardAction(L10n.commonDelete, isDestructive = true, onClick = onDelete))
                    },
            )
        },
    )
}

/**
 * A built-in layout or grid on a script's shelf. No menu once its kind is at the cap ([onCustomize] null), where Apply
 * alone would only repeat a tap on the card.
 */
@Composable
private fun BuiltInCard(
    title: String,
    @DrawableRes previewRes: Int,
    isSelected: Boolean,
    onApply: () -> Unit,
    onCustomize: (() -> Unit)?,
) {
    GalleryCard(
        title = title,
        isSelected = isSelected,
        onClick = onApply,
        preview = { GalleryScreenshot(previewRes = previewRes, title = title) },
        accessory = {
            onCustomize?.let {
                GalleryCardMenu(
                    contentDescription = title,
                    actions =
                        listOf(
                            GalleryCardAction(L10n.themeCardMenuApply, onClick = onApply),
                            GalleryCardAction(L10n.themeCardMenuCustomize, onClick = it),
                        ),
                )
            }
        },
    )
}

/** A custom layout's keys, filling a card. */
@Composable
private fun CustomLayoutPreview(
    layout: CustomLayout,
    tables: CustomLayoutTables,
) {
    LayoutKeyGrid(
        rows = tables.previewRows(layout),
        base = layout.base,
        isDark = isSystemInDarkTheme(),
        modifier = Modifier.fillMaxSize().semantics { contentDescription = layout.name },
    )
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
