## v3.10.0

Mobile release for iOS and Android. Headline: **two new typing switches and
Phonetic Symbols custom layouts** — Romanized Words as Candidates offers every
word's romanization as a candidate of its own for mixed Hanji-romanization
writing, Neutral Tone in Hanji (--) writes neutral-tone markers into Hanji
output, and Custom Layouts can start from the Phonetic Symbols table. Picks
made through an abbreviation are counted apart, `.taigi` backups carry learned
phrases and keep typing unchanged across a restore, and both keyboards get a
layout pass so keys and candidates no longer clip or overflow. Desktop work in
the range (browser extension, desktop backup UI, Linux candidate windows, the
release train) belongs to the desktop train and does not touch phones.

### Shared (iOS + Android)

#### New

- **Romanized Words as Candidates** (Typing settings and the keyboard's
  settings overlay, off by default). Every dictionary word also offers its
  romanization as a candidate of its own, in the list, the whole-sentence
  candidate (`我tsia̍h`, two romanized words spaced: `我tsia̍h kah`), learned
  phrases and next-word predictions. A romanization is ranked and learned on
  its own: picking `tsia̍h` lifts the romanization, never 食. Segmentation does
  not change, only the word each piece writes. Disabled under Romanization
  Only and Phonetic Symbols. (#1089)
- **Neutral Tone in Hanji (--)** (off by default). Hanji output carries the
  dictionary's neutral-tone markers (`會記--得`, `--轉-去`), also while
  composing a longer sentence (`寫--出-來`, `講--一-聲`). Learning is shared
  with the plain form, so turning it on or off keeps your counts. A reading's
  leading `--` is optional when typing: `tngkhi` offers `--tńg-khì`. With the
  switch off, candidates that would commit the same plain Hanji merge into
  one. Disabled under Romanization Only. (#935, #1171)
- **Custom layouts over the Phonetic Symbols table.** New Layout… offers a
  fourth use, Phonetic Symbols: rearrange, remove or replace its keys and edit
  long-press lists as on a romanization layout. The tray holds the Phonetic
  Symbols glyphs (including the 16 long-press variants) and both symbol pages.
  Applying one enters Phonetic Symbols; leaving brings back the romanization
  layout you had. (#1174, #1176)
- **Keyboard Height** in the theme editor now goes up to 1.40 (was 1.15).
  (#1077)

#### Improved

- **Full-width ellipsis key types `……`** in one tap (MOE 刪節號); `⋯ … ‥` move
  to its long-press list, and the MOE full-width `。` long-press offers `……`.
  Half-width keeps `…`. (#1075)
- **Ellipsis and dash take the auto space's place**, like `，`: `啥mih` + `……`
  gives `啥mih……`. Punctuation from the symbols page now swaps with the auto
  space too (`Tâi-gí` + `?` → `Tâi-gí? `), since switching pages or pressing
  shift no longer drops it. (#1055, #1056)
- **Annotate in Brackets with Auto-Space off** spaces each annotated unit:
  `我 (guá) 講 (kóng)。` instead of `我 (guá)講 (kóng)。`. (#1059)
- **Phonetic Symbols shows neutral tone.** A neutral-tone syllable keeps its
  tone and gets `˙` (`ㄊㄧㆩ ˙ㄉㄧㄛㆷ̇`) instead of losing the `--`. (#1068,
  #1074)
- **Han-Lo words in POJ mode** show their romanization in POJ (`親chiâⁿ`, not
  `親tsiânn`), in candidates, predictions and dictionary search. (#1079)
- **Han-Lo words follow the typed case**: Caps Lock writes `我TSIA̍H`, and
  `Tsiahlai` writes `Tsia̍h來`. A custom word's Hanji stays as saved. (#1126)
- **Spacing between romanized picks under Hanji output**: `iáu` + `leh` gives
  `iáu leh`, `啥mih` + `tāi-tsì` gives `啥mih tāi-tsì`, while `啥mih` + `代誌`
  stays `啥mih代誌`; two single-syllable romanized picks of one compound join
  as `tsa-bóo`. (#897)
- **A typed hyphen splits a toned group**: `ti-a2` finds 豬仔, `to-a2` 刀仔,
  `a-i5` 阿姨. (#1047)
- **No bare syllable at slot 0**: with Show Typed Text First off, `huh`,
  `guh`, `aunn` lead with a dictionary word instead of the typed letters.
  (#1048)
- **Annotate in Brackets under Phonetic Symbols** converts every word of a
  continuous pick: `台好人 (ㄉㄞˊ ㄏㄜˋ ㄌㄤˊ)`, not `(ㄉㄞˊ hor2 ㄌㄤˊ)`. (#1058)
- **Custom words can be saved with romanization only**; Hanji is optional, as
  on desktop. A refused save (dictionary full, unsearchable reading) now shows
  its reason instead of failing silently. (#1041)
- **Custom Dictionary list shows the input mode's romanization**: a word saved
  `tsuí-ông-tshut` lists as `chúi-ông-chhut` in POJ and in Phonetic Symbols
  under TPS; the edit form keeps the saved spelling. A standalone number in a
  custom reading no longer turns into a tone mark under Phonetic Symbols, and
  such words are found by their Phonetic Symbols reading. (#1106, #1107, #1109)
- **`.taigi` backup keeps typing unchanged across a restore**: it now carries
  learned phrases, last-used times and abbreviation counts, and a restore keeps
  the larger count and the later time. Large backups (such as one exported from
  a desktop with many custom words) now restore on phones. (#1049, #1051,
  #1066)
- **Learning Records count** accepts any whole number (stored up to
  1,000,000). (#1042)
- **English suggestions** read the word after the last space or punctuation:
  `hi,the` suggests for `the`. (#1043)

#### Changed

- **Candidate order.** Picks made through an abbreviation are counted apart
  from picks of the full reading, so typing 是 in full no longer lifts it under
  `si` above 所以, and a word you pick from its abbreviation row (`am` → 阿嬤)
  now rises there. A one-word sentence takes part in the ordinary ranking:
  custom words lead under their abbreviation (`thng` + custom 退伍 / 大人 →
  退伍 大人 湯 糖), and the Phonetic Symbols list follows the sentence list's
  order. A picked one-syllable prefix stays behind the exact word (`ko` with
  講 picked → 哥 講). (#1057, #1063, #1067)
- **Neutral-tone learning history is merged on upgrade.** On first launch,
  learned words, phrases and next-word pairs stored with `--` inside Hanji
  (`走--轉-去`) join their plain form (`走轉去`), adding their counts, so both
  settings of Neutral Tone in Hanji (--) share one history. (#935)
- **Same-reading custom words** you have never picked order by when you added
  them, then by Hanji (was effectively random); the order now survives a
  restore. (#1049)
- **Word frequency rows** in Learning Records no longer offer Add to Custom
  Dictionary — the dictionaries already offer every word they count. Phrase
  rows keep it. (#944)
- **Dictionary Sources** lists the MOE rows Kungge before STTI, as desktop
  does. (#977)

### iOS

#### Improved

- **Keyboard layout pass**: key labels and their tone hints are placed by
  glyph ink, so hints no longer spill in landscape, crowd the key top at large
  text sizes or sit under custom-font digits. Keys and candidates keep a fixed
  size instead of following the system text size (the app's own key and
  candidate size settings still apply). The Taigi candidate row is centred in
  the bar, and its highlight no longer clips. (#1117)
- Learning Records shows the last-used date as `yyyy-MM-dd`. (#1042)

#### Bug Fixes

- **The expanded candidate grid fits the keyboard in landscape**; its
  collapse, page and Hanji / romanization buttons stay on screen. An over-wide
  candidate ends in `…` instead of pushing the row out. (#1117, #1133)

### Android

#### Bug Fixes

- **Keyboard layout pass**: the candidate strip's subtitle no longer clips,
  the expanded grid and symbol page clear the navigation bar, symbol tabs no
  longer break mid-word, grid cells no longer cut Hanji short (`子…`), and key
  labels, hints and full-width punctuation sit centred. Landscape no longer
  switches to the full-screen text editor. (#1116)
- The English suggestion strip stays English after the 文/A toggle on the
  symbols page or a Candidate Display change, and English picks are no longer
  recorded (as on iOS). Changing the Learning Records order keeps the list
  until the new order loads. (#1042, #1043)

### Dictionary

- **Neutral-tone readings are counted correctly.** The `--` no longer counts
  as a syllable, so 275 readings that were dropped as too long now ship
  (王哥柳哥 `ông--ko-liú--ko`, 三姑六婆 `sam-koo--lio̍k-pô`), and about 2,000
  neutral-tone words get their correct length and frequency. (#1147)
- The 31 neutral-tone pieces that start with `--` carry the marker in their
  Hanji too (`--轉-來`, `--起-來`), for Neutral Tone in Hanji. (#913)
- Corpus word and pair counts recounted after the plain-Hanji cleanup
  (`出來` 1,568 → 1,994 occurrences). (#936)
- 白枋 added. (#905)
- Kautian (MOE Dictionary) data refreshed to its latest release. (#888,
  #1011, #1020, #1131, #1145)
