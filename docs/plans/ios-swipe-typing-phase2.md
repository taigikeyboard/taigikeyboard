# iOS swipe typing, phase 2: the decoder

Status: decoder in place, tuning open (see Status below). Phase 1 captures a
swipe and types every key the finger passed (`Trdsdfgtyuiuyghui`). Phase 2 turns the path into a
word. The feature stays behind the experimental Swipe Typing setting.

## Goal

- A swipe writes the word whose path it is closest to, not the keys it crossed.
- The next 2-4 words are offered in the existing candidate strip.
- Works on whatever layout is on screen (split, one-handed, custom QWERTY variants): the decoder
  reads the measured key frames (`SwipeTypingSurface.keyFrames`), never a fixed QWERTY table.
- Taigi (Tâi-lô, Pe̍h-ōe-jī) and English.
- The start key's preview bubble goes away once the touch is a swipe.

## Design: rule-based template matching, no model

SHARK2-style (Kristensson & Zhai 2004).

1. **Lexicon** (`SwipeLexicon`, Foundation only). Each `SwipeWord` has its text, its key stops
   (letters `a`-`z` as 0-25, a doubled letter is one stop, apostrophes and hyphens are skipped) and a
   log prior from its count. Words are grouped by first key.
2. **Ideal path**. A word's template is the polyline through the centres of its keys on the frames
   measured at touch-down, resampled to a fixed number of evenly spaced points.
3. **Pruning**. A word is dropped when its first key is not near where the finger went down, its
   last key not near where it lifted, or its polyline is much longer or shorter than the path.
4. **Score**. Two channels over the resampled points: *location* (mean distance in key widths,
   the two ends weighted up) and *shape* (the same after both are centred and scaled). Cost =
   Gaussian location term + Gaussian shape term − weight × log prior. Lowest cost wins.
   A key the finger only grazes costs nothing: only the distance to the template counts.
5. **Output** (`SwipeDecoder.decode`) is the best few words, best first.

All of it is pure Swift (`CoreGraphics` value types only, no UIKit, no clock) in
`ios/Sources/TaigiKeyboard/Input/SwipeTyping/`, unit-tested in
`ios/TaigiKeyboardTests/SwipeDecoderTests.swift`.

## Backspace after a swipe

The Backspace that comes right after a swipe takes the whole swipe back (`SwipedText`,
`ActionHandler.takeBackSwipedText`): in English the word with the spaces the swipe wrote around it,
in Taigi the swiped letters of the pre-edit (letters typed before them stay). The mark is
event-scoped like the auto-space arm: any other key, pick or swipe clears it, and it is checked
against the text at the Backspace, so a moved caret deletes one character as always. Taking an
English word back re-arms the space it was written after, if that space was the keyboard's own.

## Lexicons

Three bundled text files, `text<TAB>count`, most frequent first, 12 000 words each. The list of
the current input mode is read off the main thread when swipe typing starts (`SwipeLexiconStore`);
one list is in memory at a time, and it is freed when swipe typing is switched off. They sit in `Input/SwipeTyping/` (a synchronized group of
both the app and the keyboard target, so they are copied into the bundles with no project edit).

- `swipe_words_taigi_tl.txt` / `swipe_words_taigi_poj.txt`: toneless key strings of the dictionary's
  words and syllables with their corpus counts, built from `dictionary/shared/data/word_unigrams.tsv`
  by `ios/tools/build_swipe_lexicons.py` (tone marks stripped, hyphens dropped, POJ spelled per
  syllable). The swipe types the key string into the pre-edit exactly as taps would; the engine
  then offers Hanji / romanization as always.
- `swipe_words_english.txt`: the top of `android/app/src/main/assets/english_freq.txt` (SymSpell,
  MIT), the list Android's English mode already uses. iOS English mode has no word list of its own
  (it asks `UITextChecker`), and the checker cannot enumerate words by path. The source was
  counted on text split at apostrophes and holds no contraction, so the build script adds them
  (`ENGLISH_CONTRACTIONS_MILLIONS`, estimated counts): written with the apostrophe (`don't`,
  `I'm`), swiped without it. A contraction and a word on the same keys (`it's` / `its`,
  `well` / `we'll`) are told apart by count alone; the decoder lists the other right after the
  one it writes.

## Wiring

- `SwipeTypingController.swipeTouchFinished`: decode the recorded samples against the frames taken
  at touch-down with the lexicon of the current input mode, then hand `SwipeTypingResult` to
  `ActionHandler.endSwipeTyping`.
- Taigi: the best word's letters go through the key-tap path (`performRelease(.character)`), so
  pre-edit, shift and engine candidates behave as typed. The alternatives are put in front of the
  engine's candidates as plain cells; a tap swaps the swiped letters in the pre-edit for the
  alternative. They go away as soon as the pre-edit is no longer the swiped word.
- English: `SwipeTypingKeys.isAllowed` now admits English. The best word is written to the
  document (a space before it when it follows a word, the keyboard's own trailing space after it,
  capitalised under Shift / auto-capitalisation). The alternatives are shown by
  `EnglishAutocompleteService` for the word just written and replace it through the existing
  `writeEnglishPick` path.
- No lexicon (resource missing) falls back to phase 1 output so the failure is visible; a loaded
  lexicon with no match types nothing.
- Key preview: when the tracker reports `.becameSwipe`, the input callout of KeyboardKit is reset
  (API checked against the 11.3.2 interface before use).

## Steps (one commit each)

1. This plan.
2. `SwipeLexicon` + `SwipeDecoder` (merge of the two uncommitted drafts) with tests.
3. Lexicon build script and the generated word lists.
4. Wire the decoder into the controller and `ActionHandler` (Taigi), alternatives in the strip.
5. English mode.
6. Hide the key preview during a swipe.

## Risks / to verify on device

- The scoring constants are tuned on synthetic paths only; the phase 1 recorder
  (`SwipeTypingRecorder`) keeps real paths for retuning.
- Whether the `.txt` resources land in the extension bundle through the synchronized group.
- Memory: the lexicons are about 12 000 words per mode, a few MB at most, under the 64 MB cap.

## Status

Done: decoder, word lists and their build script, Taigi and English wiring, alternatives in the
candidate strip. Built and tried on a device in a private build; the open points below remain.

Open:

- Key preview bubble: still stays up during a swipe. The KeyboardKit 11.3.2 call that dismisses
  the input callout could not be confirmed (binary-only), so `SwipeTypingController.openSwipe`
  carries a `TODO(swipe-typing)` instead of a guessed API.
- A Taigi alternative picked from the strip is typed under the current shift state, so a capital
  the swiped word had is not carried over.
- The decoder constants were tuned on synthetic paths only; recorded device swipes should retune
  them.
- Check on a device that the three `.txt` lists land in the keyboard extension's bundle. If they
  do not, the swipe falls back to typing the keys it passed (phase 1 behaviour).
