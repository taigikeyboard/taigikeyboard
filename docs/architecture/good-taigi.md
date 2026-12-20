# GoodTaigi mobile flick input

The layout picker enables this option locally. It starts off. Selecting an ordinary layout turns it off. The grid takes over an unsplit Taigi character page and uses the active TL, POJ or TPS spelling. The candidate strip and app dictionaries stay in place. English, numeric and emoji pages keep their existing surfaces.

## Input contract

- Both platforms send a row-major key number, relative touch samples (hundredths of a key pitch and elapsed milliseconds), the current preedit and local options to the phonetics dispatcher. Key -1 asks for legends. No host document context enters the decoder.
- A short flick picks the nearest populated direction. A turn beyond the first landing can append a legal final. A second touch within 380 ms on the landing can also append a final. A held vowel exposes the same layer. The two outer columns trade places when docked left.
- A replacement applies only while the earlier preedit is still present. Group deletion stops at a composition boundary. Cursor movement discards group history so an edit in the middle cannot undo a stale end group.
- Holding the candidate/space key uses the existing composing MoveCaret operation during composition. The platforms apply the resulting UTF-16 offset to marked text. Android checks the editor snapshot before moving its selection. Idle dragging uses the editor's own movement API.
- The existing candidate pipeline owns lookup, spelling display, sources and ranking. No extra dictionary, fuzzy ranking, training corpus or network service ships with this keyboard.

## Device checks before promotion

1. Open the layout picker on a fresh install. Check the default layout, enable GoodTaigi and return to the character page.
2. Check TL, POJ and TPS, both docks, split, landscape, light and dark themes. Try a hardware-keyboard disconnect and a change of text field.
3. Try consonant flicks, a compound vowel, a turn for a final, and a fast tap at the landing. Delete each group. Try a shortcut, disable a direction, and reset the shortcuts.
4. Move the candidate highlight in both directions and commit it. Check the reading commit with an upward Return flick. Try a mid-preedit drag, insertion and backspace with a combining mark. Drag over emoji after committing.
5. Open another layout. Verify the grid is gone and the editor and existing candidate strip still work. Verify input method switching and accessibility with VoiceOver and TalkBack.

## Optional flicks and editable keys

The first 18 defaults are shortcut slots, the next 18 punctuation slots. Each bank contains two rows of nine (tap, then clockwise from east). Android keeps the five original flags and the shortcut list as its first settings field. iOS keeps the original shortcut preference. An absent bank uses the shared defaults. An explicitly empty slot is disabled. A populated second punctuation layer adds a 300 ms double-tap window for center taps only. A different grid key flushes the first tap. Leaving the keyboard cancels a pending mark.

- Flicking from e starts enabled. The independent triangle and direct ng options start disabled. Try TL i ↑ ↘ ← and u ↖ ↓ →, then POJ i ← ↘ ↑ and o ↑ → ↙. Release at the source for iau and uai (POJ oai), tap there to add h, or continue downward for nasalization. Check that a two-leg i ↑ ↓ still gives iann.
- With direct ng, flick southwest from TL a/i/o or POJ a/e/o. Check POJ ere southeast with dialect vowels enabled. Turn off en conversion and check e northeast.
- From a shortcut landing, move left for -á or right for n. Tap the -á landing once for ê and again for --ê. Keep a possessive in preedit without inserting a space, since a space dispatch would commit a candidate.
- Assign a second-layer punctuation mark. Check hold then flick, double tap, a fast switch to a different key, and reset. Test the two banks independently after upgrading. Verify that deleting an or iang entered with one stroke undoes that entire stroke.
