package com.siansiansu.taigikeyboard.ui.tabs.layout

import android.content.Context
import android.content.Intent
import android.widget.Toast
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
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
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
import com.siansiansu.taigikeyboard.ui.components.GalleryActionMenu
import com.siansiansu.taigikeyboard.ui.components.GalleryCard
import com.siansiansu.taigikeyboard.ui.components.GalleryCardAction
import com.siansiansu.taigikeyboard.ui.components.GalleryCardMenu
import com.siansiansu.taigikeyboard.ui.components.GalleryCreateCard
import com.siansiansu.taigikeyboard.ui.components.GalleryScreenshot
import com.siansiansu.taigikeyboard.ui.components.GalleryShelf
import com.siansiansu.taigikeyboard.ui.components.NameDialog
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

// Layout tab main screen: shelves of layout cards (shared gallery chrome with the Theme tab), in two parts.
//
// Custom Layouts manages the user's layouts on four shelves, one per use (LayoutUse). Every shelf is always there and
// starts with a create card, so adding or deleting a layout only changes how far a shelf scrolls, never the height of
// the page. The create card's menu picks a regular keyboard or a GoodTaigi one; a dialog then names it, starting from
// the shelf's use, and opens LayoutEditorActivity / GoodTaigiEditorActivity (a link pasted into the dialog adds the
// layout it carries instead, whichever kind the dialog is for). The shelf's layouts follow, GoodTaigi ones last; a card
// opens the editor and has an edit / share / duplicate / delete menu. Nothing here changes the layout in use.
//
// Input Mode has one shelf per script — Tâi-lô, Pe̍h-ōe-jī, Phonetic Symbols — to choose that script's layout: the
// custom layouts that show in it, every built-in one, the GoodTaigi card last. Each script has its own
// layout, so each shelf checks one card, and a layout for both romanizations is on both shelves. A card changes its
// shelf's script only and leaves the input mode alone. Mirrors iOS LayoutTab.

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
    // The create dialog names a GoodTaigi layout, not a regular one.
    var createsGoodTaigi by rememberSaveable { mutableStateOf(false) }
    var showCreateDialog by rememberSaveable { mutableStateOf(false) }
    // Where the new layout shows, picked in the create dialog; starts from the use of the shelf whose create card opened it.
    var createUse by rememberSaveable { mutableStateOf(LayoutUse.TL) }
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
            PartHeading(L10n.layoutCustomLayoutsSection)
            LayoutUse.entries.forEach { use ->
                GalleryShelf(stringRes(use.labelKey)) {
                    CreateLayoutCard(
                        canCreateLayout = canCreateLayout,
                        canCreateGoodTaigiLayout = canCreateGoodTaigiLayout,
                        onCreate = { goodTaigi -> startCreating(goodTaigi, use) },
                    )
                    customLayouts.filter { it.use == use }.forEach { layout ->
                        GalleryCard(
                            title = layout.name,
                            isSelected = false,
                            onClick = { context.startActivity(LayoutEditorActivity.editIntent(context, layout.id)) },
                            preview = { CustomLayoutPreview(layout, tables) },
                            accessory = {
                                GalleryCardMenu(
                                    contentDescription = layout.name,
                                    actions =
                                        buildList {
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
                                            // A new layout, so hidden at the cap (mirrors iOS).
                                            if (canCreateLayout) {
                                                add(GalleryCardAction(L10n.commonDuplicate) { prefs.duplicateCustomLayout(layout, stringResolver.commonDuplicateName(layout.name)) })
                                            }
                                            add(GalleryCardAction(L10n.commonDelete, isDestructive = true) { prefs.deleteCustomLayout(layout.id) })
                                        },
                                )
                            },
                        )
                    }
                    goodTaigiLayouts.filter { it.use == use }.forEach { layout ->
                        GalleryCard(
                            title = layout.name,
                            isSelected = false,
                            onClick = { context.startActivity(GoodTaigiEditorActivity.editIntent(context, layout.id)) },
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
            }

            PartHeading(L10n.settingsInputMode)
            layoutShelves.forEach { shelf ->
                val choiceCard: @Composable (String, ShownLayout, @Composable () -> Unit) -> Unit = { title, choice, preview ->
                    GalleryCard(
                        title = title,
                        isSelected = shownLayouts[shelf.inputMode] == choice,
                        onClick = { prefs.chooseLayout(choice, shelf.inputMode) },
                        preview = preview,
                    )
                }
                GalleryShelf(stringRes(shelf.titleKey)) {
                    customLayouts.filter { it.use.showsIn(shelf.inputMode) }.forEach { layout ->
                        choiceCard(layout.name, ShownLayout.Custom(layout.id)) { CustomLayoutPreview(layout, tables) }
                    }
                    goodTaigiLayouts.filter { it.use.showsIn(shelf.inputMode) }.forEach { layout ->
                        choiceCard(layout.name, ShownLayout.GoodTaigi(layout.id)) {
                            GalleryScreenshot(previewRes = KeyboardLayoutOptions.goodTaigiPreviews.getValue(shelf.inputMode), title = layout.name)
                        }
                    }
                    shelf.options.forEach { option ->
                        val title = stringRes(option.labelKey)
                        choiceCard(title, ShownLayout.BuiltIn(option.key)) {
                            GalleryScreenshot(previewRes = option.previewRes(shelf.inputMode), title = title)
                        }
                    }
                    val title = L10n.layoutGoodTaigi
                    choiceCard(title, ShownLayout.GoodTaigi("")) {
                        GalleryScreenshot(previewRes = KeyboardLayoutOptions.goodTaigiPreviews.getValue(shelf.inputMode), title = title)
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
                        CustomLayoutLink.layout(link, tables)?.let { prefs.saveCustomLayout(it.copy(name = it.name.trim().ifEmpty { defaultName })) }
                            ?: CustomLayoutLink.goodTaigiLayout(link, GridSettings::defaultSlots)?.let { prefs.saveGoodTaigiLayout(it.copy(name = it.name.trim().ifEmpty { defaultName })) }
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

/** The title of one of the page's two parts, above its shelves. */
@Composable
private fun PartHeading(title: String) {
    Text(
        text = title,
        modifier = Modifier.padding(start = 16.dp).semantics { heading() },
        color = MaterialTheme.colorScheme.onSurface,
        fontWeight = FontWeight.Bold,
        style = MaterialTheme.typography.titleMedium,
    )
}

/** Leads each Custom Layouts shelf. It stays at the caps, with its items disabled. */
@Composable
private fun CreateLayoutCard(
    canCreateLayout: Boolean,
    canCreateGoodTaigiLayout: Boolean,
    onCreate: (goodTaigi: Boolean) -> Unit,
) {
    var showMenu by remember { mutableStateOf(false) }
    GalleryCreateCard(
        title = L10n.layoutCreateNewLayout,
        onClick = { showMenu = true },
        menu = {
            GalleryActionMenu(
                expanded = showMenu,
                onDismiss = { showMenu = false },
                actions =
                    listOf(
                        GalleryCardAction(L10n.layoutRegularKeyboard, isEnabled = canCreateLayout) { onCreate(false) },
                        GalleryCardAction(L10n.layoutGoodTaigi, isEnabled = canCreateGoodTaigiLayout) { onCreate(true) },
                    ),
            )
        },
    )
}
