# Theme & Styling

> **Type**: Feature
> **Keywords**: `Theme`, `Color`, `Style`, `Appearance`, `Font`
> **Related**: app-ui.md, ../contributing/ui-style-guide.md

---

## Summary

- Theme tab (tab order in [app-ui.md](app-ui.md)): built-in theme families + up to 10 saved custom themes
- Keys keep the platform's standard subtle key shadow by default; a custom theme can set its own key-shadow intensity (0 = flat … 4)
- Font is a global keyboard setting (Settings tab), not part of a theme
- Platform-native color systems with custom overrides via `KeyboardColorSettings`, bundled per theme as `ThemeAppearance`

---

## Theme Picker

### Built-in catalog

Three key-style **families** over one shared set of 7 colours (`ios/Sources/TaigiKeyboard/Theme/BuiltInThemes.swift`, Android `ime/theme/BuiltInThemes.kt`):

| Family | Key rendering |
|---|---|
| Filled | filled keys |
| Outlined | transparent keys + 1pt outline |
| Borderless | transparent keys, no outline |

Colours per family: Default (adaptive, follows light/dark), five light-only soft gradients (Sakura / Gold / Sea Breeze / Jade / Wisteria), and Catppuccin (Catppuccin Mocha, dark-only). The active theme paints every keyboard surface (keyboard, candidate strip, expanded candidate overlay, symbol / layout / settings overlays).

### Custom themes

A theme is one look for both keyboards: the key rows and the GoodTaigi grid. It is created as a layout is: `New Theme…` on the custom shelf, or Customize on a built-in card (its name prefilled), asks the name and then opens the editor titled with it; Save stores and applies a new theme without asking again, while an edit's Save asks the name so it can be renamed. A blank name becomes New Theme. Files: the shelf and the name prompt in `App/Tabs/Theme/ThemePickerView.swift` (Android `ui/tabs/theme/ThemePickerScreen.kt`), the editor (`App/Tabs/Theme/ThemeEditorView.swift` + `ThemeEditorViewModel.swift`; Android `ui/tabs/theme/ThemeEditorScreen.kt` hosted by `settings/ThemeEditorActivity.kt`). A custom theme captures one `ThemeAppearance` bundle (`Theme/KeyboardThemeModels.swift`, Android `ime/theme/ThemeAppearance.kt`): the background surface + six role colours (`KeyboardColorSettings`), the five size scalars, `keyShadowIntensity` and `goodTaigiWheelStyle`. Up to `UserThemeStore.maxUserThemes = 10` (`Theme/UserThemeStore.swift`; Android `ime/theme/UserThemeStore.kt` `MAX_USER_THEMES`). A live keyboard preview (`KeyboardPreviewPanel.swift` / `ThemePreviewEnvironment.swift`; Android `ui/tabs/theme/KeyboardPreviewPanel.kt`) is pinned in the editor across the full width with a separator line on top, always rendered light like the user theme on the keyboard. It draws the real keyboard's views at the real keyboard's size, whatever Key Height gives; on Android it also stands where the keyboard does, its theme surface running on under the navigation bar, while on iOS the tab bar stays below it. A pressed key types nothing (over a gradient or photo background a touch sets the direction or position instead). On Android the bar's buttons, Views on the keyboard, are redrawn at the same sizes. It always shows a Taigi keyboard, whole and at full width, never English, split or one-handed. The end of the candidate bar differs from the keyboard: a filled round button (`previewSwitch` / `PreviewSwitch`) stands in the place of the expand chevron and its divider and switches the preview between Regular Keyboard and GoodTaigi (starting on the one in use, changing only the preview); it lies above the gradient and photo gesture overlays. The chevron beside Save folds the preview away or back (accessibility labels Collapse Preview / Expand Preview); on a phone in landscape (on Android, any window under 480 dp high) it starts folded, and the short and the tall window each keep their own state while the editor is open.

**Editor order** (three sections = three surfaces; both platforms):

- **Background** — segmented Solid / Gradient / Photo, then the Keyboard Background colour row, or the Start / End rows, or the Choose Photo / Change Photo row + a Transparency slider.
- **Keys** — segmented Filled / Outlined / Borderless · Key Fill (Filled only) · Key Text · GoodTaigi Highlight · Hint wheel (Circle / Slices / Beads) · Key Corner Radius · Key Border Width (not Borderless) · Key Shadow (Filled only) · Keyboard Height · Key Font Size.
- **Candidate Bar** — Candidate Text · Candidate Highlight · Candidate Text Size. The candidate bar has no colour of its own: it is the same surface as the keyboard.
- Reset to Defaults; the pinned preview below.

A gradient's direction and a photo's position are set by dragging on the preview, not by form rows (§ Background surface).

**Scheme-invariant user themes.** A new custom theme starts from `UserThemeSeed` (background `0xD4D5DD`, key text `0x000000`, key fill `0xFFFFFF`, candidate text `0x000000`; a CROSS-PLATFORM INVARIANT mirrored in Android `UserThemeSeed`), so every role is concrete and the theme renders identically in light and dark mode. `UserThemeStore.load()` (iOS) / `UserTheme.fromJson` (Android) fills any `nil` role of an older saved theme from the same seed (no migration write). **One key fill**: a user theme has a single Key Fill row that writes both `normalKeyFillColor` and `specialKeyFillColor` (iOS `keyFillColor`, Android `withKeyFill`); loading folds an older theme's separate special fill into its letter fill. Built-in themes keep distinct fills. Each colour row's reset arrow restores the seed value; Reset to Defaults restores the whole seed. The `default` theme and built-in themes keep `nil` = adaptive. A look customized on the pre-theme appearance screen (six retired keys, `SharedSettings.retireLegacyAppearance` / Android `LegacyAppearance.retire`) is carried into a user theme once, at launch.

### Background surface

`KeyboardColorSettings.background: ThemeBackground?` is the ONE field that paints the keyboard + candidate-bar surface (`Theme/KeyboardColorSettings.swift`; Android `ime/theme/KeyboardColorSettings.kt` sealed `ThemeBackground`). `nil` = adaptive (KeyboardKit's dynamic background, Liquid Glass eligible; Android `?keyboard_bgColor` — the Filled Default head only).

| Case | JSON | Render (iOS) | Render (Android) |
|---|---|---|---|
| `.solid(color)` | `{"type":"solid","color":{r,g,b,a}}` (Android: `"color":argb`) | root `.background` = the colour; candidate bar `backgroundColor` = the same colour (`TaigiKeyboardView.candidateStyle`) | `KeyboardThemeSurfaceController` paints a `ColorDrawable` on `text_input_content`; smartbar chrome + Compose body transparent |
| `.gradient(ThemeGradient)` | `{"type":"gradient","stops":[…],"angle":180}` | `ThemeBackgroundSurface` paints a `LinearGradient` from `ThemeGradient.unitPoints`; candidate bar `.clear`; expanded overlay repaints the same gradient; panel backdrops pass a `KeyboardSurfaceSlice` so the gradient's points are remapped into panel space (`ThemeGradient.unitPoints(in:)`) | a `PaintDrawable` shader built from the same unit points on `text_input_content`; Compose overlays / preview / card use `Modifier.themeBackground` → `ThemeGradient.brush` (unit points over the full keyboard, shifted by the panel's top inset) |
| `.image(ThemeImageBackground)` | `{"type":"image","file":"<uuid>.jpg","dim":0.35,"focusX":0.5,"focusY":0.5,"zoom":1}` | `ThemeBackgroundSurface` draws the photo in a `Canvas` (aspect-fill × `zoom` over the whole keyboard, offset by `focusX` / `focusY`, `ThemeImageBackground.coverRect`, then the panel's slice), saturation ×0.7, then a tone overlay (white when the key text is dark, black otherwise) at `dim` (0…0.8, default 0; the Transparency slider). Photos live in the App Group `theme_images/<uuid>.jpg` (`ThemeImageStore`: downscaled to a 1280 px long edge, JPEG 0.85, backup-excluded; `SharedSettings.sweepThemeImages` removes files no saved theme references after every theme mutation); the extension decodes through `ThemeImageCache` (NSCache, 3 photos). Picked via `PhotosPicker` (no library permission). | `KeyboardThemeSurfaceController` sets a `ThemeImageDrawable` on `text_input_content`; Compose surfaces draw it through `Modifier.themeBackground` (`ThemeBackgroundModifier.kt`) with the same `ThemeImageBackground.coverRect` math |

**Photo position** (iOS `App/Tabs/Theme/PhotoPositionControl.swift`, Android `ui/tabs/theme/PhotoPositionControl.kt`): while the background kind is Photo, `PhotoPositionOverlay` covers the editor's live preview — one finger drags the photo (sets `focusX` / `focusY`, only overflowing axes move), a pinch sets `zoom` (1…2). A hint pill (Move / Zoom) shows until the first touch; for VoiceOver / TalkBack the overlay is one adjustable element labelled Position.

`ThemeGradient.angle` follows the CSS / Figma convention: `0` = bottom→top, `90` = left→right, `180` = top→bottom (`defaultAngle`, used by every built-in gradient theme), clockwise. `unitPoints` normalises the direction vector by its larger component so the diagonals (the 45° presets) run corner to corner. **Setting the angle** (both platforms; iOS `App/Tabs/Theme/GradientDirectionControl.swift`, Android `ui/tabs/theme/GradientDirectionControl.kt`): while the background kind is Gradient, `GradientDirectionOverlay` covers the editor's live preview: dragging a finger sets the angle to the direction from the preview's centre to the finger (`GradientDirectionDrag.angle`), snapping to the nearest 45° preset (`ThemeGradient.presetStep` / `PRESET_STEP`) within ±6° with a haptic tick, else a whole degree; an 8 pt/dp dead zone at the centre is ignored. The overlay draws the axis + arrowhead (white on a dark halo) and is the whole control — no Direction row; for VoiceOver / TalkBack the overlay is one adjustable element (label Direction, value in degrees) stepping through the presets. The direction math (`direction(degrees:)` / `degrees(of:)`) lives on `ThemeGradient` and is shared with `unitPoints`. Decoding is legacy-compatible: an old `backgroundColor` becomes `.solid`, an old `backgroundGradient` (≥2 stops) becomes `.gradient` at `defaultAngle`, an old `candidateBackgroundColor` is ignored, and an unknown `type` degrades to `nil`. Encoding writes only `background`.

### Key shadow

Slider range 0…4 in 0.5 steps (`App/Tabs/Theme/ThemeControlRows.swift` `ThemeSliderRanges.shadow`). Three-state at render time (`SettingsSnapshot.themeKeyShadow`; the GoodTaigi grid keys follow it too): `nil` (default and built-in themes) leaves KeyboardKit's standard button shadow; `0` renders flat (`.noShadow`); `> 0` renders a `Keyboard.ButtonShadowStyle` of that point size. Android mirrors this in `ime/text/keyboard/KeyContent.kt` (`keyShadowSpec(intensity)` → `null` for 0, a Compose drop shadow otherwise).

### Resolution and storage

| Piece | iOS (`Theme/`) | Android (`ime/theme/`) |
|---|---|---|
| Theme id + selection | `KeyboardThemeModels.swift` `ThemeId` | `ThemeId.kt` |
| Built-in catalog | `BuiltInThemes.swift` | `BuiltInThemes.kt` |
| Resolver (selected id → `ThemeAppearance`) | `ThemeResolver.swift` | `ThemeResolver.kt` (+ `ThemeAppearanceCache.kt`) |
| User themes persistence | `UserThemeStore.swift` (UserDefaults, App Group) | `UserThemeStore.kt` (DataStore) |
| Picker UI | `App/Tabs/Theme/ThemePickerView.swift` | `ui/tabs/theme/ThemePickerScreen.kt` |

---

## Color System

### Default Colors (no user customization)

| Element | iOS | Android |
|---------|-----|---------|
| Keyboard background | `Color.keyboardBackground` (adaptive) | `keyboard_bgColor` theme attr |
| Normal key fill | `Color.keyboardButtonBackground` (adaptive) | `key_bgColor` theme attr |
| Special key fill | `Color.keyboardDarkButtonBackground` (adaptive) | `key_function_bgColor` theme attr |
| Key text | KeyboardKit standard key text (adaptive) | `key_fgColor` → `?android:textColor` |
| Candidate text | `Color(.label)` (system) | `smartbar_candidate_fgColor` theme attr |
| Candidate background | (keyboard background) | `smartbar_bgColor` theme attr (= `?keyboard_bgColor`) |

### Light/Dark Mode

- iOS: `@Environment(\.colorScheme)` + KeyboardKit adaptive colors
- Android: XML theme variants — `values/themes.xml` (light) / `values-night/themes.xml` (dark)
- Custom user colors are **single RGBA/ARGB values** — not mode-aware (same color in both modes); a user theme carries no `nil` role (seeded), so it never follows the scheme

### Color Fallback Chain

1. User custom color (from `KeyboardColorSettings`) → use it
2. Else: platform adaptive color (respects light/dark automatically)

---

## User Customization

### Customizable Properties (per custom theme; `ThemeAppearance`)

| Property | Range | Default |
|----------|-------|---------|
| Key height scale | 0.85–1.40 | 1.0 |
| Key font size scale | 0.85–1.15 | 1.0 |
| Candidate text size scale | 0.85–1.15 | 1.0 |
| Key corner radius | 0–15 pt/dp | 6 |
| Key border width | 0–3 pt/dp | 0 |
| Key shadow intensity | 0–4 pt/dp | 0 (flat) for a new custom theme; built-in themes keep the platform standard shadow |
| GoodTaigi wheel (`goodTaigiWheelStyle`) | `circle` (a disc, a small circle behind the picked letter), `sector` (a disc in eight slices, the picked one filled), `beads` (one small disc per letter) — the same colors in all three | `circle`; an unknown value reads as `circle` |
| Background (keyboard + candidate bar) | `ThemeBackground`: solid RGBA, a 2-stop gradient + angle, or a photo | seed `0xD4D5DD` solid (user theme); adaptive (`default` buffer) |
| Key text color | RGBA | seed `0x000000` (user theme); adaptive (`default` buffer) |
| Normal key fill color | RGBA | seed `0xFFFFFF` (user theme); adaptive (`default` buffer) |
| Special key fill color | RGBA | = normal key fill (user theme); adaptive (`default` buffer) |
| Candidate text color | RGBA | seed `0x000000` (user theme); adaptive (`default` buffer) |
| Candidate highlight color | RGBA | `nil` = auto (gradient first stop lightened, else key fill; `candidateTints`) |
| GoodTaigi highlight color | RGBA | `nil` = blue (iOS system blue, Android `0x007AFF`) with white text; a picked color takes white or black text by its luminance (`goodTaigiHighlight`) |

The candidate bar's height follows the candidate text size scale on both platforms, so the text has room to grow (iOS `CandidateTheme.resolved`, Android `KeyDimensions.smartbarHeightFactor`).

### Custom Theme Color Roles

A user theme renders **light-only**: iOS `ThemeId.forcedColorScheme` / Android `TaigiKeyboard.syncForcedLight` pin the keyboard to light, so no element follows system dark mode. Every keyboard element falls in exactly one tier: USER-adjustable, derived from a USER role, or fixed. No element may paint a system / attr / asset color that ignores the roles. Three rules hold for any new element:

- Adaptive (built-in `default`) themes stay visually unchanged: a derived color applies only when its source role is set.
- Each mirrored derivation carries a `CROSS-PLATFORM INVARIANT` comment citing the other platform.
- Tier 3 fixed colors are not themed; the Android caps-lock accent only stops key text from overriding it.

The English autocorrect highlight is deliberately absent: neither platform emits an autocorrect suggestion (iOS `EnglishAutocompleteService` builds `AutocompleteSuggestion(text:)` only), so there is nothing to theme.

**Tier 1 — USER-adjustable (the six roles above):** background, key fill, key text, candidate text, candidate highlight, GoodTaigi highlight (the wheel's center and picked letter or slice, the bubble, the caret and candidate marks, and at 9 % opacity the switched-on ABC / 123 keys).

**Tier 2 — derived (follows a role, never set on its own):**

| Source role | Elements |
|---|---|
| Callout fill (`calloutFill`: key fill; see-through keys over a solid / gradient → the background, gradient = per-byte midpoint; see-through keys over the adaptive background → adaptive keyboard background, light and dark mode) | key long-press popup + input callout, one-handed menu background, GoodTaigi flick wheel / caret ruler / candidate panel (with the key text; without a callout fill they keep their adaptive look) |
| Key fill | emoji long-press popup, Android settings-panel switch off-track (iOS keeps the native Toggle: SwiftUI exposes no off-track color, `docs/contributing/ui-style-guide.md` § Switch) |
| Key pressed fill (`pressedKeyFill`: dark → lightened 0.25, light → deepened 0.8, translucent → unchanged) | key pressed state, key long-press popup selected cell, Android translate-key active fill, Android emoji ABC / delete pressed |
| Key text | popup / one-handed menu text, emoji category icons + ABC label + delete glyph, Android emoji tab-row divider |
| Candidate text | expanded-grid lines, strip expand-toggle divider, English strip dividers, symbol-panel tab-row divider, toolbar icons |
| Candidate highlight (pressed = highlight deepened, `candidateTints` pressed) | first-candidate box; pressed: candidate cells, expanded-overlay control buttons, Android toolbar buttons |
| Surface tone (`ThemeSurface.dimsTowardWhite`: dark key text ⇒ light palette) | Android navigation-bar icon light / dark (any themed surface, built-in included) |

**Tier 3 — fixed (not themed):** shadows, scrims, photo dim tone; selected-state accent blue + white (mode chip, symbol tab, one-handed selected cell, switch on-track, Open App link); Android caps-lock orange (must not be overridden by key text); layout preview images; system popup menus.

### Font Options (global setting — Settings tab, not per theme)

System default, Open Huninn (粉圓), Iansui (芫荽), GenYoMin (源樣明體), GenYoGothic (源樣烏體) — iOS `FontType` (`Settings/SettingsModels.swift`, registered by `KeyboardExtension/FontRegistration.swift`), Android `TypefaceLoader.FontType` (`typeface/TypefaceLoader.kt`).

---

## Button Styling Providers (iOS)

| Provider | Responsibility |
|----------|---------------|
| `ButtonFontProvider` | Resolves font + scale per action/layout (e.g., MOE2 3-char keys at 75%) |
| `ButtonTextProvider` | Button labels, tone hints, MOE punctuation hints |
| `ButtonImageProvider` | SF Symbols images for special keys |

Applied via KeyboardKit's `keyboardButtonStyle { }` closure (per-action customization).

---

## Liquid Glass (iOS 26+)

When `KeyboardContext.isLiquidGlassEnabled == true` AND `background == nil` (adaptive), `TaigiKeyboardView` leaves the keyboard and candidate bar transparent (`Color.white.opacity(0.001)`) and candidate cells use a translucent pressed / selected fill (`CandidateViewStyle`). A custom background (solid, gradient or photo) paints itself and ignores Liquid Glass.

---

Concept → file map for both platforms: [cross-platform-alignment.md §2](../contributing/cross-platform-alignment.md#2-where-each-concept-lives). App-UI cards, colours and sizes: [ui-style-guide.md](../contributing/ui-style-guide.md).
