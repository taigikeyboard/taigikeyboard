import KeyboardKit
import SwiftUI

/// Home tab.
///
/// Setup guide, typing guides, feature settings, links, and FAQ.
struct HomeTab: View {
    @ObservedObject var viewModel: SetupGuideViewModel
    @Environment(DisplayLanguageStore.self) private var lang

    var body: some View {
        NavigationStack {
            Form {
                // Setup guide
                Section {
                    NavigationLink {
                        SetupGuideView(viewModel: viewModel)
                    } label: {
                        Label(lang.string(.homeSetupGuide), systemImage: "keyboard.badge.ellipsis")
                    }
                } header: {
                    Text(lang.string(.homeSetupKeyboard))
                        .font(AppStyle.sectionHeaderFont)
                }

                Section {
                    NavigationLink {
                        GoodTaigiHelp()
                    } label: {
                        Label(lang.string(.layoutGoodTaigi) + " · " + lang.string(.layoutGridHelp), systemImage: "square.grid.3x3")
                    }
                }
                // Typing guide
                Section {
                    ForEach(Array(FeatureContentLoader.features.prefix(6))) { feature in
                        NavigationLink {
                            FeatureDetailView(feature: feature)
                        } label: {
                            Label {
                                Text(feature.title.resolve(for: lang.language))
                            } icon: {
                                Image(latinSystemName: feature.icon.ios)
                                    .foregroundStyle(AppStyle.warningOrange)
                            }
                        }
                    }
                } header: {
                    Text(lang.string(.homeTypingGuide))
                        .font(AppStyle.sectionHeaderFont)
                }

                // Feature settings
                Section {
                    ForEach(Array(FeatureContentLoader.features.dropFirst(6))) { feature in
                        NavigationLink {
                            FeatureDetailView(feature: feature)
                        } label: {
                            Label {
                                Text(feature.title.resolve(for: lang.language))
                            } icon: {
                                Image(latinSystemName: feature.icon.ios)
                                    .foregroundStyle(AppStyle.accentBlue)
                            }
                        }
                    }
                } header: {
                    Text(lang.string(.homeNewFeatures))
                        .font(AppStyle.sectionHeaderFont)
                }

                // Links and contact
                Section {
                    // External links
                    Link(destination: URL(string: "https://taigikeyboard.tw/privacypolicy")!) {
                        Label(lang.string(.homePrivacyPolicy), systemImage: "arrow.up.right.square")
                    }

                    Link(destination: URL(string: "https://apps.apple.com/app/id6751871806?action=write-review")!) {
                        Label(lang.string(.homeRateUs), systemImage: "arrow.up.right.square")
                    }

                    // In-app navigation
                    NavigationLink {
                        CopyrightView()
                    } label: {
                        Label(lang.string(.homeCopyrightNotice), systemImage: "doc.text")
                    }

                    NavigationLink {
                        AboutKeyboardView()
                    } label: {
                        Label(lang.string(.homeAboutKeyboard), systemImage: "info.circle")
                    }

                    NavigationLink {
                        ContributorsView()
                    } label: {
                        Label(lang.string(.homeContributors), systemImage: "heart")
                    }

                    // Version info
                    HStack {
                        Label(lang.string(.homeVersion), systemImage: "info.circle")
                        Spacer()
                        Text(Bundle.main.shortVersion)
                            .foregroundColor(.secondary)
                    }
                }

                // Sibling-site links of the web and kautian-mirror sidebars
                // (each omits itself) minus the app-store links
                Section {
                    ForEach(Self.otherResources, id: \.key) { resource in
                        Link(destination: resource.url) {
                            Label(lang.string(resource.key), systemImage: "arrow.up.right.square")
                        }
                    }
                } header: {
                    Text(lang.string(.webOtherResources))
                        .font(AppStyle.sectionHeaderFont)
                }

                // FAQ
                Section {
                    ForEach(FeatureContentLoader.faqs) { faq in
                        NavigationLink {
                            FAQDetailView(faq: faq, viewModel: viewModel)
                        } label: {
                            Label {
                                Text(faq.title.resolve(for: lang.language))
                            } icon: {
                                Image(latinSystemName: faq.icon.ios)
                            }
                        }
                    }

                    // Last, for a question the FAQ does not answer; About
                    // lists it too, among six other links.
                    Link(destination: URL(string: "https://discord.gg/UFn9RdynPu")!) {
                        Label(lang.string(.homeDiscordCommunity), systemImage: "arrow.up.right.square")
                    }
                } header: {
                    Text(lang.string(.commonOther))
                        .font(AppStyle.sectionHeaderFont)
                }
            }
            .navigationTitle(lang.string(.homeAppHeaderTitle))
            .navigationBarTitleDisplayMode(.large)
        }
    }

    private static let otherResources: [(key: StringKey, url: URL)] = [
        (.webDesktopApp, URL(string: "https://taigikeyboard.tw/")!),
        (.webNotepad, URL(string: "https://taigikeyboard.tw/web/")!),
        (.webConverter, URL(string: "https://taigikeyboard.tw/taigi-converter/")!),
        (.webKautianMirror, URL(string: "https://taigikeyboard.tw/kautian-mirror/")!),
        (
            .webKautianSearchExtension,
            URL(string: "https://chromewebstore.google.com/detail/%E6%95%99%E5%85%B8%E9%AC%A5%E6%90%9C%E6%8F%A3/ioagpnnbmmpmbdndjloaadpocgfolpjj")!
        ),
        (.webCommunityDictionary, URL(string: "https://taigikeyboard.tw/community-dictionary/")!),
        (.webTranslateProject, URL(string: "https://taigikeyboard.tw/translate/")!),
        (.webLayoutShare, URL(string: "https://taigikeyboard.tw/layout/")!),
    ]
}
