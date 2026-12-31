# Platform Design Guidelines

Every UI / UX change — app screens, settings pages, controls, buttons, dialogs, menus, the keyboard and the candidate window — follows the platform's own published design guideline. The guideline's text decides, not memory, taste, or another platform's convention.

## The rule

1. **Find the page.** Before choosing a control, a layout, a default or a behavior, open the guideline page for that component on the target platform ([Sources](#sources)). Read the page itself — not a summary, not memory.
2. **Follow it, and cite it.** Where the page defines the case, implement what it says. Cite the page URL and the verbatim sentence in the PR body, and in the code comment or roadmap line where the decision lives. Add the definition to [Cited definitions](#cited-definitions) the first time it is applied.
3. **Where it is silent, say so.** A guideline that does not cover the case is written as `Guideline silent: searched <pages>`. Only then does the decision fall to the codebase's existing convention (`ui-style-guide.md` for the mobile apps), and failing that to the maintainer. Never fill a gap with a guess, and never borrow another platform's guideline (an Apple HIG sentence does not decide a Windows control).
4. **A conflict is raised, not resolved silently.** When an existing documented choice (an entry in `ui-style-guide.md`, a named divergence in a platform guide) contradicts the guideline, report it with both texts; the maintainer decides whether to change it.

Out of scope: wording, Taigi naming and i18n copy (`i18n.md`; the maintainer decides) and which features exist. The guideline decides how a feature is presented and behaves, not whether it ships.

## Sources

| Platform / surface | Guideline | Notes |
|---|---|---|
| iOS, iPadOS, macOS (app, settings, keyboard, candidate window) | [Apple Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines) | Keyboard extension: [Virtual keyboards](https://developer.apple.com/design/human-interface-guidelines/virtual-keyboards) |
| Android (app, settings, IME) | [Material Design 3](https://m3.material.io/) · [Android design](https://developer.android.com/design) | The app's Material 3 components (`ui-style-guide.md`) |
| Windows (settings app, TSF candidate window) | [Design Windows apps](https://learn.microsoft.com/en-us/windows/apps/design/) (Fluent Design) · [Controls](https://learn.microsoft.com/en-us/windows/apps/design/controls/) | WinUI 3 settings app |
| Linux settings (GTK 4 + libadwaita) | [GNOME Human Interface Guidelines](https://developer.gnome.org/hig/) | Adwaita style |
| Linux, KDE Plasma integration | [KDE Human Interface Guidelines](https://develop.kde.org/hig/) | Only for Plasma-specific behavior |
| Fcitx5 / IBus candidate window | none found (checked 2026-12-03: the Fcitx 5 wiki and KDE HIG have no candidate-window guideline) | Silent path (rule 3) |
| Web page, browser extension | no platform guideline | Silent path (rule 3) |

### Reading the text

- **Apple HIG** pages render with JavaScript, so a plain fetch returns only the title. The same content is served as JSON: `https://developer.apple.com/tutorials/data/design/human-interface-guidelines/<page>.json` (`<page>` = the last URL segment, e.g. `dark-mode`). The prose is under `primaryContentSections[].content` — paragraphs and list items carry `inlineContent` arrays of `text` runs.
- **Material Design 3** (`m3.material.io`) also renders with JavaScript; read it in a browser, or use the component's page on `developer.android.com` (Compose Material 3).
- **Microsoft Learn**, **GNOME HIG** and **KDE HIG** are static HTML.

## Cited definitions

Verbatim text, copied from the page on the date shown. A row is added when a definition is first applied; re-check the page when touching the decision again — guidelines change between OS releases.

| Platform | Page | Definition (verbatim) | Applied to | Checked |
|---|---|---|---|---|
| Apple | [Segmented controls](https://developer.apple.com/design/human-interface-guidelines/segmented-controls) | "A segmented control is a linear set of two or more segments, each of which functions as a button." · "A segmented control can be useful as a way to quickly switch between related subviews." | iOS GoodTaigi layout editor: the layer shown (Flick / Hold, then flick) | 2026-12-23 |
| Android | [Segmented buttons](https://m3.material.io/components/segmented-buttons/guidelines) | "Segmented buttons help people select options, switch views, or sort elements." · "Segmented buttons can have 2-5 segments." | Android GoodTaigi layout editor: the same layer choice (`SegmentedChoiceRow`) | 2026-12-23 |
| Apple | [Layout](https://developer.apple.com/design/human-interface-guidelines/layout) | "Group related items to clearly express related information or functions. For example, you might use negative space, container shapes, or separator lines to show which elements are related and which are unrelated." | iOS theme editor: the separator line above the preview | 2026-12-26 |
| Apple | [Tab bars](https://developer.apple.com/design/human-interface-guidelines/tab-bars) | "Make sure the tab bar is visible when people navigate to different sections of your app." | iOS theme editor: the tab bar stays while the preview is up | 2026-12-23 |
| Apple | [Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons) | "Depending on the platform, a button can contain a symbol (or icon), a text label, or both to help people understand what it does." | iOS theme editor: the round button in the preview that switches the keyboard shown | 2026-12-26 |
| Apple | [Toggles](https://developer.apple.com/design/human-interface-guidelines/toggles) | "A toggle lets people choose between a pair of opposing states, like on and off, using a different appearance to indicate each state." | iOS Settings tab, GoodTaigi section: key hints, wheel and flick options | 2026-12-20 |
| Apple | [Dark Mode](https://developer.apple.com/design/human-interface-guidelines/dark-mode) | "Avoid offering an app-specific appearance setting. An app-specific appearance mode option creates more work for people because they have to adjust more than one setting to get the appearance they want. Worse, they may think your app is broken because it doesn’t respond to their systemwide appearance choice." | macOS settings: no light / dark row (`docs/architecture/macos-roadmap.md`) | 2026-12-03 |
| Apple | [Color › App accent colors](https://developer.apple.com/design/human-interface-guidelines/color) | "If people set their accent color setting to a value other than multicolor, the system applies their chosen color to the relevant items throughout your app, replacing your accent color." | macOS candidate window: system accent, no app accent picker (`docs/architecture/macos-roadmap.md`) | 2026-12-03 |
| Apple | [Pop-up buttons](https://developer.apple.com/design/human-interface-guidelines/pop-up-buttons) | "Use a pop-up button to present a flat list of mutually exclusive options or states." · "Provide a useful default selection." · "If necessary, include a Custom option in a pop-up button’s menu to provide additional items that are useful in some situations." | macOS Appearance pane: Highlight Fill (Default + steps), Color Theme (Default / Custom) | 2026-12-03 |
| Apple | [Settings](https://developer.apple.com/design/human-interface-guidelines/settings) | "Dim a settings window’s minimize and maximize buttons." | Not applied yet — the macOS settings window keeps minimize enabled (raised 2026-12-03, open) | 2026-12-03 |
| Apple | [Toggles](https://developer.apple.com/design/human-interface-guidelines/toggles) | "Use a toggle to help people choose between two opposing values that affect the state of content or a view." · "Use switches, checkboxes, and radio buttons in the window body, not the window frame." | macOS General pane: Phonetic Symbol Correction switch row (`macos/Sources/TaigiInputMethodCore/Settings/GeneralSettingsView.swift`) | 2026-12-09 |
| Apple | [Windows](https://developer.apple.com/design/human-interface-guidelines/windows) | "People can move a window by dragging the frame and can often resize the window by dragging its edges." | macOS mini keyboard: a drag off the caps moves it, the bottom right corner resizes it (`TpsKeyboardPanel.swift`) | 2026-12-23 |
| Apple | [Panels](https://developer.apple.com/design/human-interface-guidelines/panels) | "When your app is inactive, hide all of its panels." | macOS mini keyboard: down while no field has this input method (`TaigiInputController.swift` `syncTpsKeyboard`). The same page asks for a title bar "so people can position it where they want"; the panel, on the HUD chrome of the other input-method panels, is dragged by its margins instead | 2026-12-23 |
| Apple | [Menus](https://developer.apple.com/design/human-interface-guidelines/menus) | "Consider using a changeable label that describes an item’s current state." · "Include a verb if a changeable label isn’t clear enough." | macOS input-source menu: Pause Learning (30 min) / Resume Learning (N min left) (`macos/Sources/TaigiInputMethodCore/Controller/TaigiInputController+Menu.swift`) | 2026-12-31 |
| Windows | [Color in Windows](https://learn.microsoft.com/en-us/windows/apps/design/style/color) | "By default, your Windows app's theme is the user's theme preference from Windows Settings or the device's default theme." | Windows settings app: the light / dark row defaults to Auto (`taigi-desktop-core` `keys::APPEARANCE_MODE`) | 2026-12-03 |
| Windows | [Toggle switches](https://learn.microsoft.com/en-us/windows/apps/design/controls/toggles) | "Use toggle switch controls to present users with two mutually exclusive options (such as on/off), where choosing an option provides immediate results." | Windows General pane: Phonetic Symbol Correction switch row (`windows/crates/taigi-windows-settings/src/winui/pages/general.rs`) | 2026-12-09 |
| GNOME | [UI Styling](https://developer.gnome.org/hig/guidelines/ui-styling.html) | "Apps that use the light UI by default style are encouraged to follow the system style setting." | Linux settings: the Default color theme follows the desktop's color scheme; no light / dark row (`linux/crates/taigikeyboard-settings/src/pages/appearance.rs`) | 2026-12-03 |
| GNOME | [Switches](https://developer.gnome.org/hig/patterns/controls/switches.html) | "Switches can be used for controlling features, settings or hardware that have a clear on/off logic." | Linux General pane: Phonetic Symbol Correction switch row (`linux/crates/taigikeyboard-settings/src/pages/general.rs`) | 2026-12-09 |
