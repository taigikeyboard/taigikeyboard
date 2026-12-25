# GoodTaigi English and number flick pages

> **Status**: Built (design accepted by the maintainer, 2026-12-23). Key tables and decoding: `engine/phonetics/src/good_taigi/pages.rs`.

With a [GoodTaigi](good-taigi.md) card selected, `ABC` and `123` leave the flick grid for the QWERTY English rows and the ordinary symbol rows. With Flick English and numbers on (Settings › GoodTaigi, off by default) both are flick pages of the same grid instead; the rest of this document describes them. The frame is GoodTaigi's; the twelve middle keys follow azooKey (`references/azooKey/AzooKeyCore/Sources/KeyboardViews/Custard/FlickEnglishCustard.swift`, `FlickNumberSymbolsCustard.swift`, checked at `e5c31f1e`).

The tables show the built-in grid. In a custom layout with moved keys the function keys follow its arrangement on these pages too, and unless 文/A sits right above Space the English page has two space keys ([`good-taigi.md`](good-taigi.md) § Custom layouts).

## Decisions

- One switch turns on both pages, and it is off by default (maintainer, 2026-12-25; until then they were always on). It also decides what the toolbar's `EN` chip opens. While it is off, English returns to Taigi as in the other layouts, from the toolbar (on iOS also by a space-bar flick, if that setting is on), and `ABC` on the symbol rows returns to the grid. The symbol page (`123`, not `#+=`) then opens with a digit row, because the grid has no digit row (maintainer, 2026-12-25); English entered from the grid gets the same page; its six rows share the height of the usual five, so the keyboard keeps its size. A split keyboard, and on Android a password field, shows the ordinary letters instead of the grid, so there the symbol page is the ordinary one too, without a digit row (nor do the TPS letters have one). A digit typed while composing is a tone number, as on the other layouts. Storage: iOS `gridPages`, Android the tenth flag of `keyboard__good_taigi`. (azooKey has a separate English layout setting too, `EnglishKeyboardLayout`.)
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

`台` returns to the last Taigi script (`lastTaigiInputMode`). On the number page in a Taigi script it only turns the page, so the composition stays; a change of script commits it first. The letter and digit flicks a user can switch on for keys 0 and 5 of the Taigi page stay; holding the key opens the page, as now.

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

- The key faces read as on azooKey: a key names its characters in one line, letters in capitals (`ABC`, `@#/&_`), and a digit has its flicks in a small line below it (`2` over `¥$€`). The order is tap, left, up, right, down, but brackets read in pairs (`「」『』`) and key 18 reads `.,?!-`. The hints setting hides the small line.
- Letters keep azooKey's keys and directions. azooKey's a/A key is not needed because Shift has its own key; key 16 takes `-` `:` `;` `~` instead.
- The number page replaces azooKey's Japanese symbols (`☆ ♪ 〒 々 〆`) with ones Taigi text uses.
- Key 18 matches the Taigi page's default punctuation key for `?`, `!` and `,`; only `.` and `-` trade places.
- Punctuation on the number page follows 漢 / lô for half or full width, by the rule the Taigi page's punctuation key uses. English is always half width.

## Behaviour

1. **Empty directions.** `nearest` in `engine/phonetics/src/good_taigi.rs` picks the closest filled direction, which on `a b c` would turn a right flick into `c`. On these two pages a flick towards an empty direction counts as a tap, as in azooKey (`isFlickAble`). The Taigi page keeps its rule.
2. **Delete repeats while held**, on all three pages.
3. **Digits are literal text.** They commit the pending composition and never act as tone numbers. No next-word row follows, as after Space.
4. **The touch looks as on azooKey** (`UnifiedFlickSuggestView.swift`), not as on the Taigi page; only four directions carry a character here, so the eight-way wheel has nothing to add (maintainer, 2026-12-23).
   - The key held takes the pressed fill; under a theme with see-through keys it darkens by 35 % black. A tap shows no bubble.
   - A flick opens a pentagon out of the key in its direction, with the character in it. It lies over the neighbouring key, and over the candidate bar from the top row.
   - A key held for 400 ms opens a cross of all its characters around a highlighted center. A flick from there closes the cross into the pentagon. The wheel setting turns the cross off, not the pentagon.
   - The last state stays 70 ms after the release, so that a quick flick is seen.
   - Not taken from azooKey: a held key released in place still types its character (azooKey types nothing), a finger back on the key taps (azooKey keeps the flick), and the flick distance stays the grid's 18 % of a key (azooKey: 25 pt).
   - The bottom row has no room below it, so its downward pentagon and its cross move up to stay on the keyboard.
5. **English goes through the ordinary English key path**, so capitalization and word suggestions keep working. The key labels are always capitals; the Shift key shows the case.

## Where the code goes

- Engine: `GoodTaigiStroke.page` names the page. Key tables and flick decoding for the two pages live in Rust, shared by both platforms, and return before the syllable tracing.
- iOS (`GoodTaigiKeys`) and Android (`goodTaigiPage`): pick the page from the keyboard page and script, switch pages, and draw the joined space key. Theme, font and hints are the existing ones.
- The pentagon and the cross: `GoodTaigiFlickBubble` (`.swift`, `.kt`), the same geometry on both platforms.

## Symbols added to the panel

The symbol panel (`SymbolData.swift`, `SymbolData.kt`) lacked 16 characters of the ordinary symbol rows: `※ § † ¶ ‰ ℃ ℉ © ® ™ • ± ≠ ≈ ∞ √`. A GoodTaigi user could no longer type them without changing layout, so the same pull request added them to the panel on both platforms (maintainer, 2026-12-23). The panel is shared, so every other layout gets them too.
