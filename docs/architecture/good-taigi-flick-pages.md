# GoodTaigi English and number flick pages

> **Status**: Design accepted (maintainer, 2026-12-23). Implementation starts on a new branch after #1403 merges, as one pull request.

With a [GoodTaigi](good-taigi.md) card selected, `ABC` and `123` leave the flick grid today for the QWERTY English rows and the ordinary symbol rows. Both become flick pages of the same grid. The frame is GoodTaigi's; the twelve middle keys follow azooKey (`references/azooKey/AzooKeyCore/Sources/KeyboardViews/Custard/FlickEnglishCustard.swift`, `FlickNumberSymbolsCustard.swift`, checked at `e5c31f1e`).

## Decisions

- English is always flick while GoodTaigi is selected, also from the toolbar's `EN` chip. No setting turns this off. (azooKey does have a separate English layout setting, `EnglishKeyboardLayout`.)
- The 漢 / lô key does nothing in English, so on that page it joins the space key below it as one space key two cells high.
- There is no third flick page for the `#+=` symbols. The toolbar's symbol panel covers them.
- On Android a field that takes no composition (a password) keeps the ordinary key rows, as on the Taigi page.

## Shared frame

Key numbers are the engine's, row-major, 0–19. The left-hand dock mirrors the outer columns as it does now.

| Key | Taigi | English | Number |
|---|---|---|---|
| 0 | `ABC` | `台` (back to Taigi) | `ABC` |
| 5 | `123` | `123` | `台` (back to Taigi) |
| 10 | Shift | Shift | Shift |
| 15 | emoji | emoji | emoji |
| 4 | Delete | Delete | Delete |
| 9 | 漢 / lô | Space (joined with 14) | 漢 / lô |
| 14 | Space / next candidate | Space | Space / next candidate |
| 19 | Return | Return | Return |

`台` returns to the last Taigi script (`lastTaigiInputMode`). The letter and digit flicks a user can switch on for keys 0 and 5 of the Taigi page stay; holding the key opens the page, as now.

## Middle keys

Each cell reads tap, ← left, ↑ up, → right, ↓ down. A dash means no character.

| English key | Tap | ← | ↑ | → | ↓ |
|---|---|---|---|---|---|
| 1 | `@` | `#` | `/` | `&` | `_` |
| 2 | `a` | `b` | `c` | – | – |
| 3 | `d` | `e` | `f` | – | – |
| 6 | `g` | `h` | `i` | – | – |
| 7 | `j` | `k` | `l` | – | – |
| 8 | `m` | `n` | `o` | – | – |
| 11 | `p` | `q` | `r` | `s` | – |
| 12 | `t` | `u` | `v` | – | – |
| 13 | `w` | `x` | `y` | `z` | – |
| 16 | `-` | `:` | `;` | `~` | – |
| 17 | `'` | `"` | `(` | `)` | – |
| 18 | `.` | `-` | `?` | `!` | `,` |

| Number key | Tap | ← | ↑ | → | ↓ |
|---|---|---|---|---|---|
| 1 | `1` | `/` | `:` | `@` | `_` |
| 2 | `2` | `¥` | `$` | `€` | – |
| 3 | `3` | `%` | `°` | `#` | – |
| 6 | `4` | `*` | `&` | `‧` | – |
| 7 | `5` | `+` | `×` | `÷` | – |
| 8 | `6` | `<` | `=` | `>` | – |
| 11 | `7` | `「` | `『` | `」` | `』` |
| 12 | `8` | `《` | `〈` | `》` | `〉` |
| 13 | `9` | `^` | `\|` | `\` | – |
| 16 | `(` | `)` | `[` | `]` | – |
| 17 | `0` | `~` | `…` | `—` | – |
| 18 | `.` | `-` | `?` | `!` | `,` |

- Letters keep azooKey's keys and directions. azooKey's a/A key is not needed because Shift has its own key; key 16 takes `-` `:` `;` `~` instead.
- The number page replaces azooKey's Japanese symbols (`☆ ♪ 〒 々 〆`) with ones Taigi text uses.
- Key 18 matches the Taigi page's default punctuation key for `?`, `!` and `,`; only `.` and `-` trade places.
- Punctuation on the number page follows 漢 / lô for half or full width, by the rule the Taigi page's punctuation key uses. English is always half width.

## Behaviour to build

1. **Empty directions.** `nearest` in `engine/phonetics/src/good_taigi.rs` picks the closest filled direction, so a right flick on `a b c` would type `c`. On the two new pages a flick towards an empty direction counts as a tap, as in azooKey (`isFlickAble`). The Taigi page keeps its rule.
2. **Delete repeats while held**, on all three pages. Today both platforms delete once, on release (`apply` in `GoodTaigiGrid.swift` and `GoodTaigiGrid.kt`).
3. **Digits are literal text.** They commit the pending composition and never act as tone numbers.
4. **English goes through the ordinary English key path**, so capitalization and word suggestions keep working.

## Where the code goes

- Engine: `GoodTaigiStroke` gains a `page` field. Key tables and flick decoding for the two pages live in Rust, shared by both platforms, and return before the syllable tracing.
- iOS and Android: show the grid on the two pages too (`isGoodTaigiGridUp`, `showsGoodTaigiGrid`), switch pages, and draw the joined space key. Theme, font, hints and wheel are the existing ones.

## Symbols added to the panel

The symbol panel (`SymbolData.swift`, `SymbolData.kt`) lacks 16 characters of the current symbol rows: `※ § † ¶ ‰ ℃ ℉ © ® ™ • ± ≠ ≈ ∞ √`. A GoodTaigi user could no longer type them without changing layout, so the same pull request adds them to the panel on both platforms (maintainer, 2026-12-23). The panel is shared, so every other layout gets them too.
