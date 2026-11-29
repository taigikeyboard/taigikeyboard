package com.siansiansu.taigikeyboard.settings

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.core.net.toUri
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ui.setTaigiContent
import com.siansiansu.taigikeyboard.ui.tabs.home.ContributorsScreen

// GitHub contributors avatar grid
class ContributorsActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        setTaigiContent(PrefHelper(this)) {
            ContributorsScreen(
                onUrlClick = { url ->
                    try {
                        startActivity(Intent(Intent.ACTION_VIEW, url.toUri()))
                    } catch (_: Exception) {
                        // No browser available to handle the URL
                    }
                },
                onNavigateBack = {
                    onBackPressedDispatcher.onBackPressed()
                },
            )
        }
    }
}
