package com.siansiansu.taigikeyboard.ui.tabs.home

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.content.ContentType
import com.siansiansu.taigikeyboard.content.FeatureContent
import com.siansiansu.taigikeyboard.content.FeatureContentLoader
import com.siansiansu.taigikeyboard.i18n.LocalDisplayLanguage
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ui.components.NavigationRow
import com.siansiansu.taigikeyboard.ui.components.OpenInNew
import com.siansiansu.taigikeyboard.ui.components.SettingsCard
import com.siansiansu.taigikeyboard.ui.components.SettingsDivider
import com.siansiansu.taigikeyboard.ui.components.resolveDrawableResId
import com.siansiansu.taigikeyboard.ui.theme.AppStyle
import com.siansiansu.taigikeyboard.ui.theme.SectionHeader

private val chevronRight = Icons.AutoMirrored.Filled.KeyboardArrowRight

// Home tab screen: setup guide, features, links, FAQ sections
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HomeScreen(
    versionName: String,
    onSetupGuide: () -> Unit,
    onFeatureClick: (titleKey: String, contentType: String, contentKeys: Array<String>) -> Unit,
    onUrlClick: (String) -> Unit,
    onCopyright: () -> Unit,
    onAboutDeveloper: () -> Unit,
    onContributors: () -> Unit,
    onFaqClick: (titleKey: String, contentKeys: Array<String>) -> Unit,
) {
    val featureIconTint = AppStyle.warningOrange()

    val scrollBehavior = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()

    Scaffold(
        modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
        topBar = {
            LargeTopAppBar(
                title = {
                    Text(
                        text = L10n.homeAppHeaderTitle,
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
                    .padding(horizontal = 20.dp)
                    .padding(bottom = AppStyle.scrollContentBottomPadding),
        ) {
            SectionHeader(L10n.homeSetupKeyboard)
            Spacer(Modifier.height(8.dp))

            SettingsCard {
                NavigationRow(
                    icon = painterResource(R.drawable.keyboard_24),
                    label = L10n.homeSetupGuide,
                    trailingIcon = chevronRight,
                    onClick = onSetupGuide,
                )
            }

            Spacer(Modifier.height(AppStyle.sectionSpacing))

            val context = LocalContext.current
            val features = remember { FeatureContentLoader.loadFeatures(context) }
            val typingGuideFeatures = features.take(6)
            val settingsFeatures = features.drop(6)

            SectionHeader(L10n.homeTypingGuide)
            Spacer(Modifier.height(8.dp))

            SettingsCard {
                FeatureList(
                    features = typingGuideFeatures,
                    context = context,
                    onFeatureClick = onFeatureClick,
                    iconTint = featureIconTint,
                )
            }

            Spacer(Modifier.height(AppStyle.sectionSpacing))

            SectionHeader(L10n.homeNewFeatures)
            Spacer(Modifier.height(8.dp))

            SettingsCard {
                FeatureList(
                    features = settingsFeatures,
                    context = context,
                    onFeatureClick = onFeatureClick,
                )
            }

            Spacer(Modifier.height(AppStyle.sectionSpacing))

            // Section 4: Resources & links
            val linkBlue = MaterialTheme.colorScheme.primary
            SettingsCard {
                NavigationRow(
                    icon = painterResource(R.drawable.ic_open_in_new),
                    label = L10n.homePrivacyPolicy,
                    labelColor = linkBlue,
                    onClick = { onUrlClick("https://taigikeyboard.tw/privacypolicy.html") },
                )
                SettingsDivider(Modifier.padding(horizontal = 16.dp))
                NavigationRow(
                    icon = painterResource(R.drawable.ic_open_in_new),
                    label = L10n.homeRateUs,
                    labelColor = linkBlue,
                    onClick = {
                        onUrlClick(
                            "https://play.google.com/store/apps/details?id=com.siansiansu.taigikeyboard",
                        )
                    },
                )
                SettingsDivider(Modifier.padding(horizontal = 16.dp))
                NavigationRow(
                    icon = painterResource(R.drawable.ic_document),
                    label = L10n.homeCopyrightNotice,
                    trailingIcon = chevronRight,
                    onClick = onCopyright,
                )
                SettingsDivider(Modifier.padding(horizontal = 16.dp))
                NavigationRow(
                    icon = painterResource(R.drawable.ic_info),
                    label = L10n.homeAboutKeyboard,
                    trailingIcon = chevronRight,
                    onClick = onAboutDeveloper,
                )
                SettingsDivider(Modifier.padding(horizontal = 16.dp))
                NavigationRow(
                    icon = painterResource(R.drawable.ic_favorite),
                    label = L10n.homeContributors,
                    trailingIcon = chevronRight,
                    onClick = onContributors,
                )
                SettingsDivider(Modifier.padding(horizontal = 16.dp))

                Row(
                    modifier =
                        Modifier
                            .fillMaxWidth()
                            .padding(16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        painter = painterResource(R.drawable.ic_info),
                        contentDescription = null,
                        modifier = Modifier.size(24.dp),
                        tint = MaterialTheme.colorScheme.primary,
                    )
                    Spacer(Modifier.width(12.dp))
                    Text(
                        text = L10n.homeVersion,
                        modifier = Modifier.weight(1f),
                        color = MaterialTheme.colorScheme.onSurface,
                        style = MaterialTheme.typography.bodyLarge,
                    )
                    Text(
                        text = versionName,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        style = MaterialTheme.typography.labelLarge,
                    )
                }
            }

            Spacer(Modifier.height(AppStyle.sectionSpacing))

            // Sibling-site links of the web and kautian-mirror sidebars (each
            // omits itself) minus the app-store links
            SectionHeader(L10n.webOtherResources)
            Spacer(Modifier.height(8.dp))

            val otherResources = otherResources()
            SettingsCard {
                otherResources.forEachIndexed { index, (label, url) ->
                    NavigationRow(
                        icon = painterResource(R.drawable.ic_globe),
                        label = label,
                        trailingIcon = Icons.AutoMirrored.Outlined.OpenInNew,
                        trailingIconSize = AppStyle.smallIconSize,
                        onClick = { onUrlClick(url) },
                    )
                    if (index < otherResources.lastIndex) {
                        SettingsDivider(Modifier.padding(horizontal = 16.dp))
                    }
                }
            }

            Spacer(Modifier.height(AppStyle.sectionSpacing))

            SectionHeader(L10n.commonOther)
            Spacer(Modifier.height(8.dp))

            val faqs = remember { FeatureContentLoader.loadFAQs(context) }
            val language = LocalDisplayLanguage.current

            SettingsCard {
                faqs.forEach { faq ->
                    NavigationRow(
                        icon = painterResource(resolveDrawableResId(context, faq.icon.android, R.drawable.keyboard_24)),
                        label = faq.title.resolve(language),
                        trailingIcon = chevronRight,
                        onClick = {
                            onFaqClick(faq.id, arrayOf(faq.id))
                        },
                    )
                    SettingsDivider(Modifier.padding(horizontal = 16.dp))
                }
                // Last, for a question the FAQ does not answer; About lists
                // it too, among six other links.
                NavigationRow(
                    icon = painterResource(R.drawable.ic_open_in_new),
                    label = L10n.homeDiscordCommunity,
                    labelColor = linkBlue,
                    onClick = { onUrlClick("https://discord.gg/UFn9RdynPu") },
                )
            }
        }
    }
}

// (label, URL) pairs; L10n getters are composable, so this is too
@Composable
private fun otherResources(): List<Pair<String, String>> =
    listOf(
        L10n.webDesktopApp to "https://taigikeyboard.tw/",
        L10n.webNotepad to "https://taigikeyboard.tw/web/",
        L10n.webConverter to "https://taigikeyboard.tw/taigi-converter/",
        L10n.webKautianMirror to "https://taigikeyboard.tw/kautian-mirror/",
        L10n.webKautianSearchExtension to
            "https://chromewebstore.google.com/detail/%E6%95%99%E5%85%B8%E9%AC%A5%E6%90%9C%E6%8F%A3/ioagpnnbmmpmbdndjloaadpocgfolpjj",
        L10n.webCommunityDictionary to "https://taigikeyboard.tw/community-dictionary/",
        L10n.webTranslateProject to "https://taigikeyboard.tw/translate/",
    )

@Composable
private fun FeatureList(
    features: List<FeatureContent>,
    context: android.content.Context,
    onFeatureClick: (String, String, Array<String>) -> Unit,
    iconTint: Color = MaterialTheme.colorScheme.primary,
) {
    val language = LocalDisplayLanguage.current
    features.forEachIndexed { index, feature ->
        NavigationRow(
            icon = painterResource(resolveDrawableResId(context, feature.icon.android, R.drawable.lightbulb_24)),
            label = feature.title.resolve(language),
            trailingIcon = chevronRight,
            iconTint = iconTint,
            onClick = { onFeatureClick(feature.id, ContentType.FEATURE, arrayOf(feature.id)) },
        )
        if (index < features.lastIndex) {
            SettingsDivider(Modifier.padding(horizontal = 16.dp))
        }
    }
}
