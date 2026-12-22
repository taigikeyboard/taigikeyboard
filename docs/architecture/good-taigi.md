# GoodTaigi mobile flick input

The layout picker enables this option locally. It starts off. Selecting an ordinary layout turns it off. The grid takes over an unsplit Taigi character page and uses the active TL, POJ or TPS spelling. The candidate strip and app dictionaries stay in place. English, numeric and emoji pages keep their existing surfaces.

## Input contract

- Both platforms send a row-major key number, relative touch samples (hundredths of a key pitch and elapsed milliseconds), the current preedit and local options to the phonetics dispatcher. Key -1 asks for legends. No host document context enters the decoder.
- A short flick picks the nearest populated direction. A turn beyond the first landing can append a legal final. A second touch within 380 ms on the landing can also append a final. A held vowel exposes the same layer. The two outer columns trade places when docked left.
- A replacement applies only while the earlier preedit is still present. Group deletion stops at a composition boundary. Cursor movement discards group history so an edit in the middle cannot undo a stale end group.
- Drag the space or candidate key immediately to move the caret. Tap for the next word or hold to open the candidate grid. Move the dot, release to pick, or cancel to leave preedit alone. Hold at the top or bottom edge to change pages.
- Tap 斷 to insert a hyphen after the shortest complete syllable of the pending tail. Try tithauhongenalai → ti-thauhongenalai → ti-tha-uhongenalai and undo both boundaries with Backspace. Move the caret before deleting to get ordinary editing instead. Check a partial pick, a tone shortcut and rapid repeat of tīng-khok. The split action carries the untouched suffix for the host to step across.
- The existing candidate pipeline owns lookup, spelling display, sources and ranking. No extra dictionary, fuzzy ranking, training corpus or network service ships with this keyboard.

## Device checks before promotion

1. Open the layout picker on a fresh install. Check the default layout, enable GoodTaigi and return to the character page.
2. Check TL, POJ and TPS, both docks, split, landscape, light and dark themes. Try a hardware-keyboard disconnect and a change of text field.
3. Try consonant flicks, a compound vowel, a turn for a final, and a fast tap at the landing. Delete each group. Try a shortcut, disable a direction, and reset the shortcuts.
4. Move the candidate highlight in both directions and commit it. Check the reading commit with an upward Return flick. Try a mid-preedit drag, insertion and backspace with a combining mark. Drag over emoji after committing.
5. Open another layout. Verify the grid is gone and the editor and existing candidate strip still work. Verify input method switching and accessibility with VoiceOver and TalkBack.

## Optional flicks and editable keys

Defaults contain four banks of 18 (shortcuts, punctuation, ordinary tones and checked tones), followed by nine shortcut-wheel slots. Each full bank contains two rows of nine (tap, then clockwise from east). Android keeps the five original flags and the shortcut list as its first settings field. iOS keeps the original shortcut preference. An absent bank uses the shared defaults. An explicitly empty slot is disabled. A populated second punctuation layer adds a 300 ms double-tap window for center taps only. A different grid key flushes the first tap. Leaving the keyboard cancels a pending mark.

- Flicking from e starts enabled. The independent triangle and direct ng options start disabled. Try TL i ↑ ↘ ← and u ↖ ↓ →, then POJ i ← ↘ ↑ and o ↑ → ↙. Release at the source for iau and uai (POJ oai), tap there to add h, or continue downward for nasalization. Check that a two-leg i ↑ ↓ still gives iann.
- With direct ng, flick southwest from TL a/i/o or POJ a/e/o. Check POJ ere southeast with dialect vowels enabled. Turn off en conversion and check e northeast.
- From a shortcut landing, turn left for the shortcut wheel, right for n or up for space. Holding the shortcut key selects the second bank. The default second bank uses north for lí and south for guá. Existing assignments take precedence.
- Tap a twice. Hold the second contact for several seconds. Its preview must remain ah. Turn left for ah-á and delete once to leave a. Repeat with ui at its landing. Immediate left on a repeated vowel still gives -á without h. The first movement after 85 ms retains the stop for a left turn. For two separate vowels, release and wait beyond the 380 ms repeat window. An immediate outward flick from a compound landing starts a fresh stroke.
- With the wheel on, pause after k ↑. Check that kh remains in the center and ng appears southeast. Release for kh or turn southeast for khng. Repeat with th and tsh. Pause after k → for h and use south for hng near the edge.
- Slide down from p and pause both halfway and at the next key. Check m in the center, -á west, h south and ng southeast. Release for m or continue for m-á, mh or mng. Repeat with the wheel off and with left-handed controls.
- Try ts ↑ ↘, k ↑ ↘ and t ↑ ↘ without waiting. Check tshng, khng and thng. A straight return must not add ng. In triangle mode, pause at iang for at least 125 ms and turn left. Only a continuous triangle should close to iau.
- In the shortcut wheel, turn down for --á, west for --ê, east for a space and ê, north for space, northeast for a space and sī, southeast for --ah, southwest for a space and kā, northwest for a space and m̄ sī. A literal suffix commits the current spelling first. Confirm spaces survive saving a custom assignment. In tone-wheel mode the center is 1 or 4.
- Check ordinary and checked banks independently. Down is 6 or 8. Right is the neutral marker, upward is a space. Move right into the shortcut key and then southwest for --bē. Test a literal digit alongside the corresponding tone. Clear one direction and reset a single layer without changing the other.
- In POJ, toggle the optional neutral dot. Test digit flicks clockwise from north (2 through 9), center 1 and double tap 0. Hold the letter or number key to enter the host English or numeric layout. Return via the native layout controls. Keep the GoodTaigi preference enabled.
- Try all four combinations of key hints and the wheel. The glass treatment uses SwiftUI material on iOS and a translucent surface on Android. Mint and bead tints persist separately. Interrupt a drag by switching layouts or backgrounding the keyboard. A cancelled contact must leave no preview.
- Automatic spacing uses the app-wide setting and the normal candidate commit pipeline. The explicit upward reading commit bypasses suggestion spacing. Verify punctuation after a Roman candidate in each host. These controls do not change global candidate presentation, ranking or filtering.

## Scope

The native layout uses the mobile candidate strip, configuration overlay, preedit and input-mode controls. It does not embed the web application. Browser lesson progression, practice records, efficiency pages, whole-word beta gestures and fuzzy candidate ranking are outside this change. The pane uses the current preedit to assign text because a keyboard extension cannot safely invoke itself for a nested text editor.
