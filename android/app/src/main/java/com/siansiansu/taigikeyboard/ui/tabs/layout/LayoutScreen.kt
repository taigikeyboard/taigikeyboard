package com.siansiansu.taigikeyboard.ui.tabs.layout

import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.annotation.DrawableRes
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.MaterialTheme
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
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.siansiansu.taigikeyboard.i18n.LocalStringResolver
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.i18n.generated.commonDuplicateName
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayoutLink
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayoutTables
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOption
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOptions
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutKeyGrid
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import com.siansiansu.taigikeyboard.settings.LayoutEditorActivity
import com.siansiansu.taigikeyboard.ui.components.FileDownload
import com.siansiansu.taigikeyboard.ui.components.GalleryCard
import com.siansiansu.taigikeyboard.ui.components.GalleryCardAction
import com.siansiansu.taigikeyboard.ui.components.GalleryCardMenu
import com.siansiansu.taigikeyboard.ui.components.GalleryCreateCard
import com.siansiansu.taigikeyboard.ui.components.GalleryScreenshot
import com.siansiansu.taigikeyboard.ui.components.GalleryShelf
import com.siansiansu.taigikeyboard.ui.components.NameDialog
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

// Layout tab main screen: shelves of layout cards (shared gallery chrome with the Theme tab) —
// Custom Layouts (a create card whose dialog names the layout and picks where it shows, then opens
// LayoutEditorActivity; then the user's layouts with an
// apply / edit / share / duplicate / delete menu; the top bar's Import Layout adds the layout a copied
// link carries), Universal (one key table for both scripts),
// Tâi-lô and Pe̍h-ōe-jī (the layouts whose POJ keys differ, once per script), Phonetic Symbols.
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
)

internal val layoutShelves: List<LayoutShelf> =
    KeyboardLayoutOptions.romanization.partition { it.sharesTableAcrossScripts }.let { (universal, perScript) ->
        listOf(
            LayoutShelf(StringKey.LAYOUT_COMMON_LAYOUTS_SECTION, universal.map { LayoutChoice(it, null) }),
            LayoutShelf(StringKey.SETTINGS_TL_MODE, perScript.map { LayoutChoice(it, LayoutScript.TL) }),
            LayoutShelf(StringKey.SETTINGS_POJ_MODE, perScript.map { LayoutChoice(it, LayoutScript.POJ) }),
            LayoutShelf(StringKey.SETTINGS_TPS_MODE, KeyboardLayoutOptions.phonetic.map { LayoutChoice(it, null) }),
        )
    }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LayoutScreen(
    prefs: PrefHelper,
    tables: CustomLayoutTables,
) {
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
    val context = LocalContext.current
    val stringResolver = LocalStringResolver.current
    val isDark = isSystemInDarkTheme()
    var showCreateDialog by rememberSaveable { mutableStateOf(false) }
    // Where the new layout shows, picked in the create dialog; starts from the new draft's each time it opens.
    var createUse by rememberSaveable { mutableStateOf(LayoutUse.UNIVERSAL) }
    // The pasted text whose layout waits for its name; saved as text, so the name dialog survives rotation.
    var importText by rememberSaveable { mutableStateOf<String?>(null) }
    val importedLayout = remember(importText, tables) { importText?.let { CustomLayoutLink.layout(it, tables) } }
    val canCreateLayout = customLayouts.size < CustomLayout.MAX_CUSTOM_LAYOUTS
    val showImportFailed = { Toast.makeText(context, stringResolver.resolve(StringKey.COMMON_IMPORT_FAILED), Toast.LENGTH_SHORT).show() }
    // A built-in card is selected only while no custom layout is (iOS LayoutTab), so tapping the
    // base of the active custom layout selects the built-in one.
    val isChoiceSelected: (LayoutChoice) -> Boolean = { choice ->
        activeCustomLayout == null && choice.isSelected(selectedLayout, inputMode)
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
                actions = {
                    // A new layout, so hidden at the cap like the create card (mirrors iOS).
                    if (canCreateLayout) {
                        IconButton(onClick = {
                            val text = clipboardText(context)
                            if (text?.let { CustomLayoutLink.layout(it, tables) } == null) showImportFailed() else importText = text
                        }) {
                            Icon(Icons.Outlined.FileDownload, contentDescription = L10n.layoutImportLayout)
                        }
                    }
                },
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
                // Create-new card leads the shelf, hidden once the cap is reached (mirrors iOS).
                if (canCreateLayout) {
                    GalleryCreateCard(
                        title = L10n.layoutCreateNewLayout,
                        onClick = {
                            createUse = LayoutEditorActivity.newDraft(prefs, tables).use
                            showCreateDialog = true
                        },
                    )
                }
                customLayouts.forEach { layout ->
                    GalleryCard(
                        title = layout.name,
                        isSelected = activeCustomLayout?.id == layout.id,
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
                                        // The chooser leaves the app: the one link icon (ui-style-guide § External links).
                                        add(
                                            GalleryCardAction(L10n.layoutShare, isExternal = true) {
                                                shareLayoutLink(context, CustomLayoutLink.url(layout))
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
                val name = entered.trim().ifEmpty { stringResolver.resolve(StringKey.LAYOUT_EDITOR_TITLE_NEW) }
                context.startActivity(LayoutEditorActivity.createIntent(context, name, createUse))
            },
            onDismiss = { showCreateDialog = false },
        ) {
            UseMenu(uses = LayoutUse.entries, selected = createUse, onSelect = { createUse = it })
        }
    }

    // Names the imported layout over a preview of its keys; its use comes with the link (mirrors iOS).
    importedLayout?.let { layout ->
        val previewRows = remember(layout) { tables.previewRows(layout) }
        NameDialog(
            title = L10n.layoutNameHeader,
            placeholder = L10n.layoutEditorTitleNew,
            initialName = layout.name,
            confirmLabel = L10n.commonOk,
            onConfirm = { entered ->
                importText = null
                val name = entered.trim().ifEmpty { stringResolver.resolve(StringKey.LAYOUT_EDITOR_TITLE_NEW) }
                if (!prefs.importCustomLayout(layout.copy(name = name))) showImportFailed()
            },
            onDismiss = { importText = null },
        ) {
            LayoutKeyGrid(
                rows = previewRows,
                base = layout.base,
                isDark = isDark,
                modifier = Modifier.fillMaxWidth().aspectRatio(LAYOUT_PREVIEW_ASPECT_RATIO),
            )
        }
    }
}

// Width / height of the import dialog's key preview: a phone keyboard's letter rows.
private const val LAYOUT_PREVIEW_ASPECT_RATIO = 2f

/**
 * The clipboard's text, or null. Read only on the user's tap: the clipboard returns a clip only to the
 * app in focus. Only the clip's text is read (iOS `UIPasteboard.string`); `coerceToText` would read a
 * copied file's whole content on the main thread.
 */
private fun clipboardText(context: Context): String? {
    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
    return clipboard.primaryClip
        ?.takeIf { it.itemCount > 0 }
        ?.getItemAt(0)
        ?.text
        ?.toString()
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
