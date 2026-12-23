# GoodTaigi mobile flick input

On Android and iOS, choose a GoodTaigi card (TL, POJ or TPS) in Layout. It is the last card of each script's section; in the keyboard layout panel it ends the romanization section (in the current script) and the TPS section. Each selects the script and grid together. The grid takes over the unsplit character and number pages, in Taigi and in English; the English and number pages have their own keys ([`good-taigi-flick-pages.md`](good-taigi-flick-pages.md)). On Android a field that takes no composition (a password) keeps the ordinary key rows. Selecting a regular or custom layout exits the grid and preserves its preferences. The default layout is unchanged.

Home provides a quick guide. The keys follow the selected keyboard theme and the wheel has one fixed look. The GoodTaigi section of Settings contains the gesture preferences; the flick slots are edited in a custom layout (below). Automatic spacing uses the existing global preference.

## Custom layouts

A GoodTaigi custom layout is the grid with its own flick slots: the shortcut, punctuation, tone and shortcut-wheel banks. On the Layout tab, tap Create New Layout, choose GoodTaigi, name it and pick where it shows (Universal, Tâi-lô, Pe̍h-ōe-jī or Phonetic Symbols). Up to 10 are saved, apart from the 10 regular custom layouts. They have no share link.

- **Editor**, worked like the regular layout editor (`GoodTaigiEditorView.swift`, `GoodTaigiEditorScreen.kt`): the grid drawn with the draft's labels, the open key's slots in the bubble below it, then the buttons and the tray. Three keys take taps: the tone key (open and checked tones), 斷 (shortcuts and the shortcut wheel, which opens from it) and the punctuation key. A key with two banks has a chip for each in the bubble, with a line on when the bank applies. A segmented control picks the layer shown, by its gesture: flick, or hold then flick (for shortcuts and punctuation a double tap reaches it too). The other keys are dimmed: their flicks build syllables or perform functions. 斷 is open from the start. The wheel's chip is absent while the tone wheel replaces it.
- **Record**, the same on both platforms: `{ id, name, use, slots: { quick, marks, openTones, stoppedTones, ring } }` (`GoodTaigiCustomLayout.swift` / `.kt`). A bank that equals the engine's defaults is left out, so it follows the engine. A record with an incomplete bank is dropped.
- **Storage**: iOS `user_goodtaigi_layouts.json` in the App Group (`UserLayoutStore`) with the selected ids in `goodTaigiLayoutId` (romanizations) and `tpsGoodTaigiLayoutId`; Android DataStore `keyboard__user_good_taigi_layouts`, `keyboard__good_taigi_layout_id` and `keyboard__tps_good_taigi_layout_id`. Resetting settings keeps the layouts and clears both selections.
- **Which one shows**: the romanizations and TPS each keep their own selection, as regular layouts do. The selected one shows while the grid is on and the input mode is one its `use` covers (Universal = TL and POJ). In another mode the built-in grid shows and the selection waits. Applying a layout enters a mode it shows in; a universal one applied from English or TPS returns to the romanization script used last. A GoodTaigi card of the built-in shelves clears the selection of its script kind.
- **Carry-over (2026-12)**: until then every GoodTaigi card shared one set of slots, edited in Settings. On the first start after the update, customized slots become two saved layouts named GoodTaigi, one Universal and one for Phonetic Symbols because the slots typed in both, selected when the grid is on (`carryOverGoodTaigiSlots`, Android `GoodTaigiLayoutSelection.carryOverSlots`). The old value is removed only once the layouts are stored. An iOS keyboard without Full Access cannot write the App Group, so it types the default slots until the app is opened once.

## Input contract

- The keyboard sends a row-major key number, relative touch samples (hundredths of a key pitch and elapsed milliseconds), the current preedit and local options to the phonetics dispatcher. Key -1 asks for legends. No host document context enters the decoder.
- A new finger completes the key under the previous finger, then starts its own. While the previous one chooses a candidate or drags the caret, the new finger is ignored. A cancelled touch types nothing.
- A short flick picks the nearest populated direction. A turn beyond the first landing can append a legal final. A second touch within 380 ms on the landing can also append a final. A held vowel exposes the same layer. The two outer columns trade places when docked left.
- A replacement applies only while the earlier preedit is still present. Group deletion stops at a composition boundary. Cursor movement discards group history so an edit in the middle cannot undo a stale end group.
- Drag the space or candidate key immediately to move the caret. Tap for the next word or hold to open the candidate grid. Move the dot, release to pick, or cancel to leave preedit alone. Hold at the top or bottom edge to change pages.
- Tap 斷 to insert a hyphen after the shortest complete syllable of the pending tail. Try tithauhongenalai → ti-thauhongenalai → ti-tha-uhongenalai and undo both boundaries with Backspace. Move the caret before deleting to get ordinary editing instead. Check a partial pick, a tone shortcut and rapid repeat of tīng-khok. The split action carries the untouched suffix for the host to step across.
- A literal suffix (a shortcut flick with a space, a digit flick) commits the word and shows no next-word row, as after Space.
- A key that performs its own function (page switches, Shift, Delete, emoji, 漢 / lô, Space, Return) shows no bubble. Flicking Return upward still previews its choice.
- Holding Delete deletes again and again, at the pace of the other layouts on each platform. Each step undoes one group while there are any, then one character.
- On iOS, holding the emoji key for half a second commits the composition and switches to the next keyboard. The globe in the toolbar stays the visible way to switch. Android has no such hold.
- Punctuation takes the width the other layouts use (`isFullWidthPunctuation`): it follows 漢 / lô, is always full under TPS and always half under Romanization Only.
- The existing candidate pipeline owns lookup, spelling display, sources and ranking. No extra dictionary, fuzzy ranking, training corpus or network service ships with this keyboard.

## Device checks before promotion

1. Check the default layout on a fresh install. Select each of the three GoodTaigi cards in the app and in the keyboard panel.
2. Check TL, POJ and TPS, both docks, split, landscape, light and dark themes. Try a hardware-keyboard disconnect and a change of text field.
3. Try consonant flicks, a compound vowel, a turn for a final, and a fast tap at the landing. Delete each group. Try a shortcut, disable a direction, and reset the shortcuts.
4. Tap for the next candidate, then hold and steer to pick. Check the reading commit with an upward Return flick. Try a mid-preedit drag, insertion and backspace with a combining mark. Drag over emoji after committing.
5. Open another layout. Verify the grid is gone and the editor and existing candidate strip still work. Verify input method switching and accessibility with VoiceOver.

## Optional flicks and editable keys

Defaults contain four banks of 18 (shortcuts, punctuation, ordinary tones and checked tones), followed by nine shortcut-wheel slots. Each full bank contains two rows of nine (tap, then clockwise from east). An absent bank uses the shared defaults. An explicitly empty slot is disabled. A populated second punctuation layer adds a 300 ms double-tap window for center taps only. A different grid key flushes the first tap. Leaving the keyboard cancels a pending mark.

- After a ↗, turn ↙, ↓ or ↘ for am, ann or ang. Verify i ↑ ↓ ↓ gives iannh.
- Flicking from e starts enabled. The independent triangle and direct ng options start disabled. Try TL i ↑ ↘ ← and u ↖ ↓ →, then POJ i ← ↘ ↑ and o ↑ → ↙. Release at the source for iau and uai (POJ oai), tap there to add h, or continue downward for nasalization. Check that a two-leg i ↑ ↓ still gives iann.
- With direct ng, flick southwest from TL a/i/o or POJ a/e/o. Check POJ ere southeast with dialect vowels enabled. Turn off en conversion and check e northeast.
- From a shortcut landing, turn left for the shortcut wheel, right for n or up for space. Holding the shortcut key selects the second bank. The default second bank uses north for lí and south for guá. Existing assignments take precedence.
- Tap a twice. Hold the second contact for several seconds. Its preview must remain ah. Turn left for ah-á and delete once to leave a. Repeat with ui at its landing. Immediate left on a repeated vowel still gives -á without h. The first movement after 85 ms retains the stop for a left turn. For two separate vowels, release and wait beyond the 380 ms repeat window. An immediate outward flick from a compound landing starts a fresh stroke.
- With the wheel on, pause after k ↑. Check that kh remains in the center and ng appears southeast. Release for kh or turn southeast for khng. Repeat with th and tsh. Pause after k → for h and use south for hng near the edge.
- Slide down from p and pause both halfway and at the next key. Check m in the center, -á west, h south and ng southeast. Release for m or continue for m-á, mh or mng. Repeat with the wheel off and with left-handed controls.
- Try ts ↑ ↘, k ↑ ↘ and t ↑ ↘ without waiting. Check tshng, khng and thng. A straight return must not add ng. In triangle mode, pause at iang for at least 125 ms and turn left. Only a continuous triangle should close to iau.
- In the shortcut wheel, turn down for --á, west for --ê, east for a space and ê, north for a space and teh, northeast for a space and sī, southeast for --ah, southwest for a space and kā, northwest for a space and m̄ sī. A literal suffix commits the current spelling first. Confirm spaces survive saving a custom assignment. In tone-wheel mode the center is 1 or 4.
- Check ordinary and checked banks independently. Down is 6 or 8. Right is the neutral marker, upward is a space. Move right into the shortcut key and then southwest for --bē. Test a literal digit alongside the corresponding tone. Clear one direction and reset a single layer without changing the other.
- In POJ, toggle the optional neutral dot. Test digit flicks clockwise from north (2 through 9), center 1 and double tap 0. Hold the letter or number key to open the English or number page, and return with 台. Keep the GoodTaigi preference enabled.
- Try all four combinations of key hints and the wheel. On iOS the wheel uses SwiftUI material; on Android it uses the key-popup colors, light and dark. Interrupt a drag by switching layouts or backgrounding the keyboard. A cancelled contact must leave no preview.
- Automatic spacing uses the app-wide setting and the normal candidate commit pipeline. The explicit upward reading commit bypasses suggestion spacing. Verify punctuation after a Roman candidate in each host. These controls do not change global candidate presentation, ranking or filtering.

## Scope

Both platforms use native candidate, composition and input-mode controls. Browser lessons, practice records, efficiency pages, experimental whole-word and direct shortcut gestures, and fuzzy ranking are outside this change.
