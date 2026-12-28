package com.siansiansu.taigikeyboard.settings

import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import com.siansiansu.taigikeyboard.ui.setTaigiContent
import com.siansiansu.taigikeyboard.ui.tabs.layout.GoodTaigiEditorScreen
import java.util.UUID

// Hosts the custom GoodTaigi layout editor (create or edit), launched from the Layout tab like
// LayoutEditorActivity. Save stores the layout (PrefHelper.saveGoodTaigiLayout).
class GoodTaigiEditorActivity : ComponentActivity() {
    companion object {
        private const val EXTRA_LAYOUT_ID = "layout_id"
        private const val EXTRA_NAME = "name"
        private const val EXTRA_USE = "use"

        /** Edits the layout [layoutId]. */
        fun editIntent(
            context: Context,
            layoutId: String,
        ): Intent = Intent(context, GoodTaigiEditorActivity::class.java).putExtra(EXTRA_LAYOUT_ID, layoutId)

        /** A new layout named [name], shown where [use] says, starting from what the built-in grid types. */
        fun createIntent(
            context: Context,
            name: String,
            use: LayoutUse,
        ): Intent =
            Intent(context, GoodTaigiEditorActivity::class.java)
                .putExtra(EXTRA_NAME, name)
                .putExtra(EXTRA_USE, use.name)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val prefs = PrefHelper(this)
        prefs.warmUp()

        // An edit request whose layout no longer exists closes the editor; it never becomes a new layout.
        val requestedEditId = intent.getStringExtra(EXTRA_LAYOUT_ID)
        val editing = requestedEditId?.let { id -> prefs.loadGoodTaigiLayouts().firstOrNull { it.id == id } }
        if (requestedEditId != null && editing == null) {
            finish()
            return
        }

        val initial =
            editing ?: GoodTaigiCustomLayout(
                id = UUID.randomUUID().toString(),
                name = intent.getStringExtra(EXTRA_NAME).orEmpty(),
                use = LayoutUse.valueOf(checkNotNull(intent.getStringExtra(EXTRA_USE)) { "a new layout needs its use" }),
            )
        val grid = GridSettings(prefs.goodTaigi)
        setTaigiContent(prefs) {
            GoodTaigiEditorScreen(
                initial = initial,
                isEditing = editing != null,
                grid = grid,
                fullWidth = prefs.isFullWidthPunctuation,
                romanizationMode = prefs.layoutScriptOwner.inputMode,
                allowsScriptToggle = prefs.candidateDisplayMode.allowsSwapToggle,
                // A failed save (a new layout past the cap) keeps the editor open with the draft.
                onSave = { layout -> if (prefs.saveGoodTaigiLayout(layout)) finish() },
                onNavigateBack = { onBackPressedDispatcher.onBackPressed() },
            )
        }
    }
}
