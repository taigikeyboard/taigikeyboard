//! Post-lookup tone pins: which stored readings a typed tone digit, TPS tone
//! mark, keyboard space or typed `-` boundary still admits.

use std::borrow::Cow;

use phonetics::KeyFamily;

use super::toneless_match::tps_matched_body;

/// Post-lookup tone constraint on the readings one continuous lookup
/// returns. The FST only has two romanization key families per record —
/// the fused toneless one and the fully-toned one
/// (`dictionary/build/create_fst.py`) — so every tone the user typed
/// that the key cannot express is re-applied HERE, after the lookup, by
/// checking each candidate's canonical reading against what was typed.
/// Built by `composing::shadow::span_key` (per key) and
/// `composing::shadow::whole_buffer_tone_pin` (whole buffer); consumed
/// through [`TonePin::admits`] on every candidate path — span-local,
/// walker slot 0, partial-prefix, custom merge — so the layers cannot
/// disagree on which readings qualify.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TonePin {
    /// No tone constraint: a toneless TL/POJ span (the deliberate
    /// "show all tones" affordance, §17 case 2), any English span (a
    /// digit there is not a tone), or a TPS span with no tone mark and no
    /// space in it or at its end.
    #[default]
    None,
    /// §17 case 4 + §41 — a TPS span carrying a tone mark or a keyboard
    /// space: every [`TpsClose`] is a point where the user closed a
    /// syllable, so a reading must end a syllable there and carry the tone
    /// the close names. `ㄉㄞ˫ㄨㄢ` keeps 大員 `tāi-uân` and drops 台灣
    /// `tâi-uân`; `ㄌㄧˋㄫ` drops 靈 `lîng` (no syllable ends after ㄧ);
    /// `ㄒㄧ`␣ keeps 詩 si1 and drops 是 sī. `body` is the fused
    /// `tps_notone` body of the span / buffer. The exact / walker /
    /// partial-prefix paths align against the MATCHED key instead (a §35
    /// substituted reading reconstructs to the matched key, never the typed
    /// one), and a user row against its own glyphs for the typed body
    /// (`admits_tps_user_row`).
    TpsTyped {
        /// Fused `tps_notone` body of the span or buffer.
        body: String,
        /// Ordered syllable close points and their tone requirements.
        closes: Vec<TpsClose>,
    },
    /// §17 case 3 — a TL/POJ span carrying at least one ASCII tone digit:
    /// the hyphenless typed body with its digits (`teng5sek`) and the
    /// mode whose numeric-tone face it is read against. Every syllable
    /// the user toned must match that tone; a syllable left untoned is
    /// unconstrained, so `teng5sek` keeps 程式 `têng-sek` (5 + 4 stop
    /// coda) and drops 等式 `téng-sek` / 中式 `teng-sek`. Also set for a
    /// fully-toned span (`teng5sek4`): the verbatim toned key already
    /// filters the dictionary hits there, but custom entries are matched
    /// toneless and need the pin. §52 — `boundaries` are the byte offsets
    /// into `typed` where the user typed a `-`: a reading must end a
    /// syllable on every one, so `khi|ah` keeps 去啊 `khì--ah` and drops
    /// 隙 `khiah`. A span with a boundary but no digit is pinned too.
    /// `one_syllable_stretches` are the `(start, end)` ranges of `typed` a
    /// typed `-` closed as one inventory syllable: a reading may end no
    /// syllable strictly inside one, so `ai-` keeps 愛 `ài` and drops 阿姨
    /// `a-î`, both under the key `ai`.
    TypedTones {
        /// Active input mode (`Tl`, `Poj`, or `English`) whose numeric-tone face is checked.
        mode: phonetics::InputMode,
        /// Hyphenless typed body including typed ASCII tone digits.
        typed: String,
        /// Byte offsets into `typed` where the user typed `-` or `--`.
        boundaries: Vec<TypedBoundary>,
        /// `(start, end)` ranges of `typed` closed as single inventory syllables.
        one_syllable_stretches: Vec<(usize, usize)>,
    },
}

/// §52 — one `-` run the user typed inside a span: where it sits in the
/// typed body, and whether it was the khinsiann `--` (two or more) rather
/// than a plain hyphen `-`. A reading must end a syllable there AND, when
/// another of its syllables follows, separate the two the same way: a
/// typed `--` keeps 去啊 `khì--ah` and drops 忍氣 `jím-khì`-shaped words;
/// a typed `-` does the reverse (a dictionary space counts as plain).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedBoundary {
    /// Byte offset into `typed` where the separator sits.
    pub at: usize,
    /// `true` when the typed separator run was `--` (or more); `false` for a single `-`.
    pub khinsiann: bool,
}

/// One syllable close the user typed inside (or at the end of) a TPS span:
/// `body_end` is the byte offset into the span's TONELESS body where the
/// closed syllable ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TpsClose {
    /// Byte offset into the toneless TPS body where this syllable ends.
    pub body_end: usize,
    /// Tone or boundary constraint imposed at `body_end`.
    pub kind: TpsCloseKind,
}

/// What a [`TpsClose`] asks of the syllable ending there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TpsCloseKind {
    /// A typed tone mark: the syllable carries exactly this numeric tone.
    Marked(char),
    /// The keyboard space closing the span's unmarked last syllable (§41):
    /// tone 1 on an open rime, 4 on a stop coda.
    SpaceClosed,
    /// A space inside the span: a syllable boundary that admits any tone
    /// (§31 `ㄍㄠ`␣`ㄉㄞ˪` 交代, §35 `ㄇ`␣`ㄒㄧ` 毋是). In a span with a typed
    /// mark it orders tones 1 / 4 first (`TonePin::space_tone_rank`).
    Boundary,
}

impl TonePin {
    /// Does `reading` (a canonical TL reading — `DictionaryRecord.tl`, or
    /// a custom roman folded through `phonetics::api::canonical_tl_form`)
    /// satisfy this pin? `matched_key` is the FST key the reading came
    /// back under on the exact / walker / partial-prefix paths (for a
    /// strict-prefix extension it runs past the typed text — only the TPS
    /// pin reads it, cut at each close). A user row has no such key: under
    /// the TPS pin the custom and learned merges pass the row's own reading
    /// of the typed body instead (`admits_tps_user_row`), otherwise `None`.
    pub fn admits(&self, matched_key: Option<&str>, reading: &str) -> bool {
        match self {
            TonePin::None => true,
            TonePin::TpsTyped { body, closes } => {
                reading_passes_tps_closes(matched_key.unwrap_or(body), closes, reading)
            }
            TonePin::TypedTones {
                mode,
                typed,
                boundaries,
                one_syllable_stretches,
            } => reading_passes_typed_tones(
                *mode,
                typed,
                boundaries,
                one_syllable_stretches,
                reading,
            ),
        }
    }

    /// The `CandidateSortKey` `space_tone` rank of an admitted `reading`: `1`
    /// when a syllable the user closed with an interior space carries a tone
    /// TPS would have written with a mark, `0` otherwise. The space is how a
    /// TPS user writes tones 1 and 4, so `ㄍㆲ`␣`ㄍㄛ˪` lists 公告 `kong-kò`
    /// before 廣告 `kóng-kò`; it orders and never drops a reading (§17 case 4).
    /// Read only in a span with a typed mark: without one the user is not
    /// typing tones, and `ㄉㄞ`␣`ㄍㄧ` keeps its order. `matched_key` as in
    /// [`TonePin::admits`].
    pub(super) fn space_tone_rank(&self, matched_key: Option<&str>, reading: &str) -> u8 {
        let TonePin::TpsTyped { body, closes } = self else {
            return 0;
        };
        let types_tones = closes
            .iter()
            .any(|close| matches!(close.kind, TpsCloseKind::Marked(_)));
        let has_interior_space = closes
            .iter()
            .any(|close| close.kind == TpsCloseKind::Boundary);
        if !types_tones || !has_interior_space {
            return 0;
        }
        let tones = tps_close_tones(matched_key.unwrap_or(body), closes, reading);
        u8::from(tones.is_some_and(|tones| {
            closes.iter().zip(tones).any(|(close, tone)| {
                close.kind == TpsCloseKind::Boundary && !is_unmarked_tps_tone(tone)
            })
        }))
    }

    /// [`TonePin::space_tone_rank`] of a custom or learned row, aligned on the
    /// row's own glyphs as `admits_tps_user_row` aligns it.
    pub(super) fn space_tone_rank_user_row(&self, roman: &str) -> u8 {
        let TonePin::TpsTyped { body, .. } = self else {
            return 0;
        };
        let rank = |reading: &str| {
            tps_matched_body(reading, body)
                .map(|matched_body| self.space_tone_rank(Some(&matched_body), reading))
        };
        rank(&phonetics::api::custom_tps_reading(roman))
            .or_else(|| rank(&phonetics::api::custom_tl_literal_tps_reading(roman)?))
            .unwrap_or(0)
    }

    /// [`TonePin::admits`] for a `custom_dictionary.db` entry: custom
    /// entries are synthesized whole-buffer (no matched key), and their
    /// roman may be stored in the user's native POJ form, so it is folded
    /// to canonical TL first — the same fold `custom_entry_to_candidate`
    /// applies for the identity key. TPS mode's identity fold leaves the
    /// Latin roman as stored, so there the pin reads the same
    /// [`phonetics::api::custom_tps_reading`] the TPS search keys and
    /// `custom_reach` are derived from. The fold is skipped when nothing
    /// is pinned, including for a stored roman opening with `--`.
    pub fn admits_custom(&self, roman: &str, mode: phonetics::InputMode) -> bool {
        if matches!(self, TonePin::None) {
            return true;
        }
        match mode {
            phonetics::InputMode::Tps => self.admits_tps_user_row(roman),
            _ => {
                let canonical = if phonetics::api::contains_tps(roman) {
                    let tl = phonetics::api::custom_search_reading(roman);
                    phonetics::api::canonical_tl_form(&tl, phonetics::InputMode::Tl)
                } else {
                    phonetics::api::canonical_tl_form(roman, mode)
                };
                self.admits(None, &canonical)
            }
        }
    }

    /// The pin for a user row under TPS: its typed body aligns against the
    /// row's own glyphs ([`tps_matched_body`]), as it aligns against a
    /// dictionary row's matched key. Every close must be a syllable end of the
    /// reading, so the glyph before it is a final without a separate
    /// Final-only check.
    fn admits_tps_user_row(&self, roman: &str) -> bool {
        let check = |reading: &str| {
            let matched_body = match self {
                TonePin::TpsTyped { body, .. } => tps_matched_body(reading, body),
                _ => None,
            };
            self.admits(matched_body.as_deref(), reading)
        };
        let reading = phonetics::api::custom_tps_reading(roman);
        check(&reading)
            || phonetics::api::custom_tl_literal_tps_reading(roman)
                .is_some_and(|alt| alt != reading && check(&alt))
    }

    /// [`TonePin::admits`] for a `learned_phrases.db` row, whose reading is
    /// already canonical TL. Under TPS the pin reads the same
    /// [`phonetics::api::custom_tps_reading`] the row's `tps:` key is filed
    /// under, so a number token (`tâi-pak 101`) is no syllable here either.
    pub fn admits_learned(&self, canonical_tl: &str, mode: phonetics::InputMode) -> bool {
        match self {
            TonePin::None => true,
            _ if mode == phonetics::InputMode::Tps => self.admits_tps_user_row(canonical_tl),
            _ => self.admits(None, canonical_tl),
        }
    }
}

/// §17 case 3 + §52: [`phonetics::typed_syllable_walk`] must consume the typed body
/// (`teng5sek` against 程式 `têng-sek`: `teng` + `5` matches, `sek` is
/// free), and every typed boundary must be a syllable end of the reading
/// with the same separator kind — `--` vs `-` / space
/// (`phonetics::tl_syllable_khinsiann_flags`; a dictionary space counts
/// as plain). The last syllable's end carries no kind: a trailing typed
/// `--` constrains the NEXT word, not this one. A boundary at 0 is the
/// run typed right before the span: when present, a plain `-` rejects a
/// reading opening with `--`. Without that explicit boundary, the reading's
/// leading marker is optional for lookup (`tngkhi` can match `--tńg-khì`);
/// its canonical spelling and internal separator kinds stay intact. Idle
/// hyphens commit literally, so requiring them would hide these readings.
/// No syllable may end strictly inside a one-syllable stretch.
fn reading_passes_typed_tones(
    mode: phonetics::InputMode,
    typed: &str,
    boundaries: &[TypedBoundary],
    one_syllable_stretches: &[(usize, usize)],
    reading: &str,
) -> bool {
    let opens_khinsiann = phonetics::reading_opens_khinsiann(reading);
    let Some(walk) =
        phonetics::typed_syllable_walk(mode, typed, reading).filter(|w| w.typed_consumed)
    else {
        return false;
    };
    let khinsiann_before = if boundaries.is_empty() {
        Vec::new()
    } else {
        phonetics::tl_syllable_khinsiann_flags(reading)
    };
    boundaries.iter().all(|b| {
        if b.at == 0 {
            return !opens_khinsiann || b.khinsiann;
        }
        walk.ends.iter().enumerate().any(|(index, &at)| {
            at == b.at
                && khinsiann_before
                    .get(index + 1)
                    .is_none_or(|&k| k == b.khinsiann)
        })
    }) && !walk.ends.iter().any(|&at| {
        one_syllable_stretches
            .iter()
            .any(|&(start, end)| start < at && at < end)
    })
}

/// A3 (§41) — the two tones TPS writes with no mark: 1 on an open rime,
/// 4 on a stop coda (ㆴ/ㆵ/ㆻ/ㆷ). Pressing the keyboard's space closes a
/// syllable, and an unmarked closed syllable can only be one of these
/// two, so they are exactly the tones a space-pinned candidate may carry.
/// Tone 8 shares tone 4's coda but writes a dot, so it is excluded here —
/// that is the 一 (`tsit8`) vs 這 (`tsit4`) split the bug report hit.
fn is_unmarked_tps_tone(tone: char) -> bool {
    matches!(tone, '1' | '4')
}

/// §17 case 4 + §41 — does `reading` honour every syllable close the user
/// typed? For each [`TpsClose`] the reading must end a syllable exactly at
/// `body_end` of the toneless body and that syllable's tone must fit the
/// close's [`TpsCloseKind`] — one walk of the reading for every close
/// ([`phonetics::tps_notone_boundary_tones`]).
///
/// `tps_body` is either a full `tps:`-family FST key — the MATCHED key on
/// the exact / walker / partial-prefix dictionary paths, since §35
/// substitutions reconstruct to the matched form and the literal query key
/// would reject legitimate ambiguity-family hits — or a bare body, which is
/// what a user row's own glyphs for the typed keys are
/// (`TonePin::admits_tps_user_row`). Its tone marks are stripped before aligning (a
/// fully-toned span matched the verbatim toned key; every §35 substitution
/// is byte-length preserving), and it may run past the last close (a
/// partial-prefix extension's later syllables). A key in any other family
/// passes through: TL/POJ tones are ASCII digits, pinned by
/// [`TonePin::TypedTones`].
///
/// A missing boundary is a REJECT, not a pass: the user closed a syllable
/// there, so a reading that runs through that point mid-syllable is not
/// the word they typed.
///
/// `reading` is a canonical TL reading — `DictionaryRecord.tl` for a
/// dictionary hit, the TPS reading of a custom or learned row
/// ([`phonetics::api::custom_tps_reading`]) for a user row.
fn reading_passes_tps_closes(tps_body: &str, closes: &[TpsClose], reading: &str) -> bool {
    // Another FST family (`tl:` / `poj:` / `hanzi:`) — never pinned.
    if !tps_body.starts_with(KeyFamily::Tps.prefix()) && tps_body.contains(':') {
        return true;
    }
    tps_close_tones(tps_body, closes, reading).is_some_and(|tones| {
        closes
            .iter()
            .zip(tones)
            .all(|(close, tone)| match close.kind {
                TpsCloseKind::Marked(typed) => tone == typed,
                TpsCloseKind::SpaceClosed => is_unmarked_tps_tone(tone),
                TpsCloseKind::Boundary => true,
            })
    })
}

/// The tone `reading` carries at each of `closes`, or `None` when it runs
/// through one mid-syllable. `tps_body` as in [`reading_passes_tps_closes`].
fn tps_close_tones(tps_body: &str, closes: &[TpsClose], reading: &str) -> Option<Vec<char>> {
    // A bare body is the whole-buffer form, TPS by construction.
    let body = tps_body
        .strip_prefix(KeyFamily::Tps.prefix())
        .unwrap_or(tps_body);
    // A partial-tone span keys the toneless body, so most matched keys
    // carry no mark and need no copy.
    let toneless: Cow<str> = if body.chars().any(phonetics::is_tps_tone_mark) {
        Cow::Owned(
            body.chars()
                .filter(|&c| !phonetics::is_tps_tone_mark(c))
                .collect(),
        )
    } else {
        Cow::Borrowed(body)
    };
    let ends = closes.iter().map(|close| close.body_end);
    phonetics::tps_notone_boundary_tones(reading, &toneless, ends)
}

#[cfg(test)]
mod typed_tone_pin_tests {
    use super::{reading_passes_typed_tones, TonePin, TpsClose, TpsCloseKind, TypedBoundary};
    use phonetics::InputMode::{self, Poj, Tl, Tps};

    fn passes(mode: InputMode, typed: &str, reading: &str) -> bool {
        reading_passes_typed_tones(mode, typed, &[], &[], reading)
    }

    #[test]
    fn leading_khinsiann_is_optional_and_keeps_tones_and_internal_boundaries() {
        assert!(TonePin::None.admits(Some("tl:tngkhi"), "--tńg-khì"));
        assert!(TonePin::None.admits_custom("--tńg-khì", Tl));
        for mode in [Tl, Poj] {
            assert!(passes(mode, "tng2khi3", "--tńg-khì"));
            assert!(!passes(mode, "tng5khi3", "--tńg-khì"));
            assert!(passes_kinds(mode, "tngkhi", &[(3, false)], "--tńg-khì"));
            assert!(!passes_kinds(mode, "tngkhi", &[(3, true)], "--tńg-khì"));
            assert!(passes_kinds(mode, "tngkhi", &[(3, true)], "tńg--khì"));
            // An explicitly typed boundary before the word still has a kind.
            assert!(!passes_kinds(mode, "tngkhi", &[(0, false)], "--tńg-khì"));
            assert!(passes_kinds(mode, "tngkhi", &[(0, true)], "--tńg-khì"));
        }
    }

    #[test]
    fn leading_khinsiann_is_optional_for_tps_but_typed_tones_still_pin() {
        let pin = |tone| TonePin::TpsTyped {
            body: "ㆣㄨㄚ".into(),
            closes: vec![TpsClose {
                body_end: "ㆣㄨㄚ".len(),
                kind: TpsCloseKind::Marked(tone),
            }],
        };
        assert!(pin('2').admits(Some("tps:ㆣㄨㄚ"), "--guá"));
        assert!(!pin('7').admits(Some("tps:ㆣㄨㄚ"), "--guá"));
    }

    // trace: `Tâi-pak 101 tuā-lâu` under TPS reads `Tâi-pak-tuā-lâu`
    // (custom_tps_reading drops `101`): ㄉㄞ 6 · ㄅㄚㆻ 15 · ㄉㄨㄚ 24 · ㄌㄠ 30,
    // so a typed ˊ (tone 5) closing at 30 lands on lâu. Before, `101` added
    // `01` to the face and no syllable ended at 30.
    #[test]
    fn tps_pin_skips_a_number_token_of_a_user_row() {
        let body = "ㄉㄞㄅㄚㆻㄉㄨㄚㄌㄠ";
        let pin = TonePin::TpsTyped {
            body: body.into(),
            closes: vec![TpsClose {
                body_end: body.len(),
                kind: TpsCloseKind::Marked('5'),
            }],
        };
        assert!(pin.admits_custom("Tâi-pak 101 tuā-lâu", Tps));
        assert!(pin.admits_learned("tâi-pak 101 tuā-lâu", Tps));
    }

    // §17 case 3 — the reported shape. Faces via `poj_num_syllable_ends_from_tl`:
    // trace: 程式 tîng-sik → POJ têng-sek → `teng5sek4` ends [5, 9];
    //        等式 tíng-sik → `teng2sek4`; 中式 ting-sik → `teng1sek4`.
    // Typed `teng5sek`: `teng` + `5` == 5 ✓, `sek` + no digit → free.
    #[test]
    fn partial_tone_pins_the_toned_syllable_and_frees_the_rest() {
        assert!(passes(Poj, "teng5sek", "tîng-sik"));
        assert!(!passes(Poj, "teng5sek", "tíng-sik"));
        assert!(!passes(Poj, "teng5sek", "ting-sik"));
    }

    // Reverse partial (`tengsek4`): first syllable free, second pinned to 4.
    // 程式 sik4 ✓; a tone-8 second syllable is rejected.
    // trace: 色 sik → `sek4`; 熟 si̍k → `sek8`.
    #[test]
    fn untoned_leading_syllable_is_free_and_later_digit_still_pins() {
        assert!(passes(Poj, "tengsek4", "tîng-sik"));
        assert!(!passes(Poj, "tengsek4", "tîng-si̍k"));
    }

    // Fully toned: every syllable pinned (the verbatim key covers dictionary
    // hits; custom entries rely on this).
    #[test]
    fn fully_toned_pins_every_syllable() {
        assert!(passes(Tl, "ting5sik4", "tîng-sik"));
        assert!(!passes(Tl, "ting5sik8", "tîng-sik"));
        assert!(!passes(Tl, "ting2sik4", "tîng-sik"));
    }

    // Partial-prefix path: the typed text may end at a boundary or
    // mid-syllable; everything typed so far must still be honored.
    // trace: 中西 ting-se → `teng1se1`; 程世 tîng-sè → `teng5se3`.
    #[test]
    fn prefix_typed_text_ending_early_keeps_the_pins_so_far() {
        assert!(passes(Poj, "teng5se", "tîng-sè"));
        assert!(!passes(Poj, "teng5se", "ting-se"));
        assert!(passes(Poj, "teng5s", "tîng-sik"));
        assert!(!passes(Poj, "teng2s", "tîng-sik"));
        // Typed runs past a 2-syllable reading into a 3rd: 中西區 ting-se-khu.
        assert!(passes(Poj, "teng1sekhu", "ting-se-khu"));
        assert!(!passes(Poj, "teng5sekhu", "ting-se-khu"));
    }

    // Fail-closed: typed text the face cannot account for is a reject —
    // a 3-syllable typed body against a 2-syllable reading.
    // trace: 中西 ting-se → `teng1se1`, exhausted with `khu` unconsumed.
    #[test]
    fn typed_text_running_past_the_face_rejects() {
        assert!(!passes(Poj, "teng1sekhu", "ting-se"));
    }

    // Nasal-`oo` alias: the typed spelling `hoonn` reaches 好 `hònn` through
    // the alias key; the pin must still place the digit and reject a
    // wrong tone rather than fail open on the spelling difference.
    // trace: 好玄 hònn-hiân → tl_num `honn3hian5`; alias per syllable `hoonn`.
    #[test]
    fn nasal_oo_alias_spelling_still_pins_the_tone() {
        assert!(passes(Tl, "hoonn3hian", "hònn-hiân"));
        assert!(!passes(Tl, "hoonn5hian", "hònn-hiân"));
        assert!(passes(Tl, "honn3hian", "hònn-hiân"));
    }

    // Codex post-impl 2026-09-14: the typed text may end INSIDE an alias
    // spelling too. Production: `si7honn` offers 是乎 `sī-honnh`, so
    // `si7hoonn` (alias, one letter short of `hoonnh`) must as well.
    // trace: sī-honnh → tl_num `si7honnh4`; syllable 2 letters `honnh`,
    //        alias `hoonnh`; rest `hoonn` is a prefix of the alias.
    #[test]
    fn typed_text_ending_inside_an_alias_spelling_passes() {
        assert!(passes(Tl, "si7honn", "sī-honnh"));
        assert!(passes(Tl, "si7hoonn", "sī-honnh"));
        assert!(passes(Tl, "si7hoonnh", "sī-honnh"));
        assert!(!passes(Tl, "si2hoonn", "sī-honnh"));
    }

    // A syllable whose letters are not the next thing typed cannot place
    // its digit → reject (the toneless guards own spelling; this must not
    // fail open on a mismatch). `ho5onn` is `ho` + `onn`, not the alias.
    // trace: 好 hònn → `honn3`, alias `hoonn` — neither is a prefix of `ho5onn`.
    #[test]
    fn misaligned_letters_reject() {
        assert!(!passes(Tl, "ho5onn", "hònn"));
        // 和唔 hô-onn → `ho5onn1` aligns and passes.
        assert!(passes(Tl, "ho5onn", "hô-onn"));
    }

    fn passes_boundaries(
        mode: InputMode,
        typed: &str,
        boundaries: &[usize],
        reading: &str,
    ) -> bool {
        let plain: Vec<(usize, bool)> = boundaries.iter().map(|&at| (at, false)).collect();
        passes_kinds(mode, typed, &plain, reading)
    }

    fn passes_kinds(
        mode: InputMode,
        typed: &str,
        boundaries: &[(usize, bool)],
        reading: &str,
    ) -> bool {
        let boundaries: Vec<TypedBoundary> = boundaries
            .iter()
            .map(|&(at, khinsiann)| TypedBoundary { at, khinsiann })
            .collect();
        reading_passes_typed_tones(mode, typed, &boundaries, &[], reading)
    }

    /// Plain `-` boundaries at the ends of `stretches`, each one syllable.
    fn passes_stretches(typed: &str, stretches: &[(usize, usize)], reading: &str) -> bool {
        let boundaries: Vec<TypedBoundary> = stretches
            .iter()
            .map(|&(_, at)| TypedBoundary {
                at,
                khinsiann: false,
            })
            .collect();
        reading_passes_typed_tones(Tl, typed, &boundaries, stretches, reading)
    }

    // trace: typed `ai-` → stretch 0..2.
    //   愛 ài → one syllable over `ai`, walk ends [2] ✓ nothing inside.
    //   阿姨 a-î → `a` + `i`, walk ends [1, 2]; 1 lies inside 0..2 ✗.
    //   `siamtioh`, stretch 0..4: 閃著 siám-tio̍h ends [4, 8] ✓;
    //   si-am-tio̍h ends [2, 4, 8]; 2 lies inside 0..4 ✗.
    #[test]
    fn a_reading_may_not_split_a_one_syllable_stretch() {
        assert!(passes_stretches("ai", &[(0, 2)], "ài"));
        assert!(!passes_stretches("ai", &[(0, 2)], "a-î"));
        assert!(passes_stretches("siamtioh", &[(0, 4)], "siám-tio̍h"));
        assert!(!passes_stretches("siamtioh", &[(0, 4)], "si-am-tio̍h"));
        assert!(passes_stretches("aiai", &[(0, 2), (2, 4)], "ài-ài"));
        assert!(!passes_stretches("aiai", &[(0, 2), (2, 4)], "ài-a-î"));
        // A boundary with no one-syllable stretch keeps the split (`taigi-`).
        assert!(passes_boundaries(Tl, "ai", &[2], "a-î"));
    }

    // The kind of the typed run must match the reading's own separator at
    // that boundary; a plain `-` and a dictionary space are the same kind.
    #[test]
    fn typed_boundary_kind_must_match_the_readings_separator() {
        assert!(passes_kinds(Tl, "khiah", &[(3, true)], "khì--ah"));
        assert!(!passes_kinds(Tl, "khiah", &[(3, false)], "khì--ah"));
        assert!(passes_kinds(Tl, "jimkhi", &[(3, false)], "jím-khì"));
        assert!(!passes_kinds(Tl, "jimkhi", &[(3, true)], "jím-khì"));
        assert!(passes_kinds(Tl, "iasi", &[(2, false)], "iā sī"));
        assert!(!passes_kinds(Tl, "iasi", &[(2, true)], "iā sī"));
        // A trailing `--` constrains the next word, not this reading.
        assert!(passes_kinds(Tl, "tai", &[(3, true)], "tâi"));
        assert!(passes_kinds(Tl, "tai", &[(3, false)], "tâi"));
        // …but a reading that continues past it must continue the same way.
        assert!(passes_kinds(Tl, "tai", &[(3, true)], "tâi--uân"));
        assert!(!passes_kinds(Tl, "tai", &[(3, true)], "tâi-uân"));
        // The run typed right before the span (`at: 0`): read only by a
        // reading that opens with `--` itself (a custom `--ah` row).
        assert!(passes_kinds(Tl, "ah", &[(0, true)], "--ah"));
        assert!(!passes_kinds(Tl, "ah", &[(0, false)], "--ah"));
        assert!(passes_kinds(Tl, "ah", &[(0, true)], "ah"));
        assert!(passes_kinds(Tl, "ah", &[(0, false)], "ah"));
    }

    // trace: typed `khiah` with `-` after `khi` → boundary 3.
    //   去啊 khì--ah → `khi3ah4` ends [4, 7]; `khi` consumed → cursor 3 ✓.
    //   隙 khiah → `khiah4` one syllable; letters `khiah` run past 3 ✗.
    //   齒仔 khí-á → `khi2a2`; `khi` ✓ then `a` leaves `h` unconsumed ✗.
    #[test]
    fn typed_boundary_must_land_on_a_syllable_end_of_the_reading() {
        assert!(passes_kinds(Tl, "khiah", &[(3, true)], "khì--ah"));
        assert!(passes_boundaries(Tl, "khiah", &[3], "khì-ah"));
        assert!(!passes_boundaries(Tl, "khiah", &[3], "khiah"));
        assert!(!passes_boundaries(Tl, "khiah", &[3], "khia̍h"));
        assert!(!passes_boundaries(Tl, "khiah", &[3], "khí-á"));
        // Same reading, no boundary typed: everything still passes.
        assert!(passes_boundaries(Tl, "khiah", &[], "khiah"));
        assert!(passes_kinds(Poj, "khiah", &[(3, true)], "khì--ah"));
    }

    // A typed digit sits before the boundary: `khi3` + `-` + `ah` → 4.
    #[test]
    fn typed_boundary_and_typed_tone_are_both_required() {
        assert!(passes_kinds(Tl, "khi3ah", &[(4, true)], "khì--ah"));
        assert!(!passes_kinds(Tl, "khi3ah", &[(4, true)], "khí--ah"));
        assert!(!passes_boundaries(Tl, "khi3ah", &[4], "khiah"));
    }

    // Trailing `-` (`tai-`): the boundary is the span end; a reading whose
    // first syllable is exactly `tai` may continue (custom / learned rows
    // are matched on the typed prefix), one that runs past it may not.
    #[test]
    fn trailing_boundary_closes_the_syllable_the_user_typed() {
        assert!(passes_boundaries(Tl, "tai", &[3], "tâi"));
        assert!(passes_boundaries(Tl, "tai", &[3], "tâi-uân"));
        assert!(!passes_boundaries(Tl, "tai", &[3], "tâin"));
    }

    // `typed` is the lowercased shadow; a custom reading keeps its capital.
    #[test]
    fn boundary_check_reads_case_blind() {
        assert!(passes_kinds(Tl, "khiah", &[(3, true)], "Khì--ah"));
        assert!(!passes_boundaries(Tl, "khiah", &[3], "Khiah"));
    }

    #[test]
    fn admits_dispatches_per_variant() {
        assert!(TonePin::None.admits(None, "tíng-sik"));
        let typed = TonePin::TypedTones {
            mode: Poj,
            typed: "teng5sek".to_owned(),
            boundaries: Vec::new(),
            one_syllable_stretches: Vec::new(),
        };
        assert!(typed.admits(Some("poj:tengsek"), "tîng-sik"));
        assert!(!typed.admits(Some("poj:tengsek"), "tíng-sik"));
        // Custom entries: folded to canonical TL first (POJ-form roman in
        // POJ mode), and never folded when nothing is pinned.
        assert!(typed.admits_custom("têng-sek", Poj));
        assert!(!typed.admits_custom("téng-sek", Poj));
        assert!(TonePin::None.admits_custom("téng-sek", Poj));
        // TPS: exact path aligns on the matched key, whole-buffer on the body.
        // trace: 詩 si → tps notone `ㄒㄧ`, tone 1 → passes; 是 sī tone 7 → rejected.
        let space = TonePin::TpsTyped {
            body: "ㄒㄧ".to_owned(),
            closes: vec![TpsClose {
                body_end: "ㄒㄧ".len(),
                kind: TpsCloseKind::SpaceClosed,
            }],
        };
        assert!(space.admits(None, "si"));
        assert!(!space.admits(None, "sī"));
        assert!(space.admits(Some("tps:ㄒㄧ"), "si"));
        assert!(!space.admits(Some("tps:ㄒㄧ"), "sī"));
    }

    #[test]
    fn admits_custom_bopomofo_stored_in_tl_and_poj_across_all_tones() {
        let pin = |mode, typed: &str| TonePin::TypedTones {
            mode,
            typed: typed.to_owned(),
            boundaries: Vec::new(),
            one_syllable_stretches: Vec::new(),
        };
        let cases: &[(&str, &str, &str, &str, &str)] = &[
            // ㄘㆮˋ → TL tsháinn (tshainn2) / POJ chháiⁿ (chhainn2)
            ("ㄘㆮˋ", "tshainn2", "chhainn2", "tshainn3", "chhainn3"),
            // ˪ (tone 3) and ˫ (tone 7)
            ("ㄘㆮ˪", "tshainn3", "chhainn3", "tshainn2", "chhainn2"),
            ("ㄘㆮ˫", "tshainn7", "chhainn7", "tshainn2", "chhainn2"),
            // Entering-tone codas (-p ㆴ / -t ㆵ / -k ㆻ / -h ㆷ, typed via ㄅ/ㄉ/ㄍ/ㄏ keys)
            ("ㄘㄚㆴ", "tshap4", "chhap4", "tshap8", "chhap8"),
            ("ㄘㄚㆵ", "tshat4", "chhat4", "tshat8", "chhat8"),
            ("ㄘㄚㆻ", "tshak4", "chhak4", "tshak8", "chhak8"),
            ("ㄘㄚㆷ", "tshah4", "chhah4", "tshah8", "chhah8"),
            // Entering-tone codas + ˙ (U+02D9 / U+0307) for tone 8
            ("ㄘㄚㆴ˙", "tshap8", "chhap8", "tshap4", "chhap4"),
            ("ㄘㄚㆴ\u{0307}", "tshap8", "chhap8", "tshap4", "chhap4"),
            ("ㄘㄚㆵ˙", "tshat8", "chhat8", "tshat4", "chhat4"),
            ("ㄘㄚㆵ\u{0307}", "tshat8", "chhat8", "tshat4", "chhat4"),
            ("ㄘㄚㆻ˙", "tshak8", "chhak8", "tshak4", "chhak4"),
            ("ㄘㄚㆻ\u{0307}", "tshak8", "chhak8", "tshak4", "chhak4"),
            ("ㄘㄚㆷ˙", "tshah8", "chhah8", "tshah4", "chhah4"),
            ("ㄘㄚㆷ\u{0307}", "tshah8", "chhah8", "tshah4", "chhah4"),
            // TPS `ㄝㄥ` (TL special final `eng`) must fold under `InputMode::Tl` even when
            // queried in POJ mode, so it is not misread as POJ `eng` -> TL `ing`.
            ("ㄝㄥ", "eng1", "eng1", "ing1", "ing1"),
            ("ㄉㄝㄥˋ", "teng2", "teng2", "ting2", "ting2"),
        ];
        for &(tps_roman, tl_ok, poj_ok, tl_bad, poj_bad) in cases {
            assert!(
                pin(Tl, tl_ok).admits_custom(tps_roman, Tl),
                "TL {tl_ok} must admit {tps_roman}"
            );
            assert!(
                pin(Poj, poj_ok).admits_custom(tps_roman, Poj),
                "POJ {poj_ok} must admit {tps_roman}"
            );
            assert!(
                !pin(Tl, tl_bad).admits_custom(tps_roman, Tl),
                "TL {tl_bad} must reject {tps_roman}"
            );
            assert!(
                !pin(Poj, poj_bad).admits_custom(tps_roman, Poj),
                "POJ {poj_bad} must reject {tps_roman}"
            );
        }
    }
}

#[cfg(test)]
mod tps_close_pin_tests {
    use super::{reading_passes_tps_closes, TpsClose, TpsCloseKind};
    use TpsCloseKind::{Boundary, Marked, SpaceClosed};

    fn close(body_end: usize, kind: TpsCloseKind) -> TpsClose {
        TpsClose { body_end, kind }
    }

    // trace: `ㄉㄞ˫ㄨㄢ` → toneless `ㄉㄞㄨㄢ`, ˫ = 7 closes at `ㄉㄞ`.len() = 6.
    // 大員 tāi-uân: tai7 ends at 6 ✓; 台灣 tâi-uân: tai5 ✗; uan is free.
    #[test]
    fn marked_close_keeps_the_typed_tone_only() {
        let closes = [close(6, Marked('7'))];
        assert!(reading_passes_tps_closes("ㄉㄞㄨㄢ", &closes, "tāi-uân"));
        assert!(!reading_passes_tps_closes("ㄉㄞㄨㄢ", &closes, "tâi-uân"));
        assert!(reading_passes_tps_closes(
            "tps:ㄉㄞㄨㄢ",
            &closes,
            "tāi-uan"
        ));
    }

    // trace: `ㄌㄧˋㄫ` → toneless `ㄌㄧㄫ`, ˋ = 2 at 6; §35 matched key
    // `ㄌㄧㄥ` for 靈 lîng accumulates `ㄌㄧㄥ` (9 bytes) — no syllable ends
    // at 6 → reject; 你 lí ends at 6 with tone 2 ✓.
    #[test]
    fn marked_close_rejects_a_reading_that_runs_through_the_mark() {
        let closes = [close(6, Marked('2'))];
        assert!(!reading_passes_tps_closes("tps:ㄌㄧㄥ", &closes, "lîng"));
        assert!(!reading_passes_tps_closes("tps:ㄌㄧㄥ", &closes, "líng"));
        assert!(reading_passes_tps_closes("tps:ㄌㄧㄫ", &closes, "lí-n̂g"));
    }

    // trace: `ㄌㄧ`␣`ㄫ` — interior space at 6. 靈 lîng ✗ (no end at 6);
    // 你硬 lí-ngē ✓ whatever the tones; the space sets no tone.
    #[test]
    fn boundary_close_needs_a_syllable_end_but_no_tone() {
        let closes = [close(6, Boundary)];
        assert!(!reading_passes_tps_closes(
            "tps:ㄌㄧㄥㆤ",
            &closes,
            "lîng-ē"
        ));
        assert!(reading_passes_tps_closes("tps:ㄌㄧㄫㆤ", &closes, "lí-ngē"));
        assert!(reading_passes_tps_closes("tps:ㄌㄧㄫㆤ", &closes, "li-ngē"));
    }

    // trace: S23 `ㄇ`␣`ㄒㄧ` — §35 matches `tps:ㆬㄒㄧ` for 毋是 m̄-sī; m7's
    // notone `ㆬ` ends at 3 ✓. The bare typed body keeps `ㄇ`, which no
    // reading reconstructs — the matched key is what makes the hit align.
    #[test]
    fn boundary_close_aligns_on_the_substituted_matched_key() {
        let closes = [close(3, Boundary)];
        assert!(reading_passes_tps_closes("tps:ㆬㄒㄧ", &closes, "m̄-sī"));
        assert!(!reading_passes_tps_closes("ㄇㄒㄧ", &closes, "m̄-sī"));
    }

    // trace: §41 — tsit4 這 ✓ (unmarked stop), tsit8 一 ✗ (dotted), si1 ✓, sī ✗.
    #[test]
    fn space_closed_keeps_tone_one_and_four_only() {
        let at = |body: &str| [close(body.len(), SpaceClosed)];
        assert!(reading_passes_tps_closes("ㄐㄧㆵ", &at("ㄐㄧㆵ"), "tsit"));
        assert!(!reading_passes_tps_closes("ㄐㄧㆵ", &at("ㄐㄧㆵ"), "tsi̍t"));
        assert!(reading_passes_tps_closes("ㄒㄧ", &at("ㄒㄧ"), "si"));
        assert!(!reading_passes_tps_closes("ㄒㄧ", &at("ㄒㄧ"), "sī"));
    }

    // trace: `ㄏㄛˋㄇㄚ`␣ → ˋ 2 at 6 + space closing `ㄇㄚ` at 12.
    #[test]
    fn marked_and_space_closes_combine() {
        let closes = [close(6, Marked('2')), close(12, SpaceClosed)];
        assert!(reading_passes_tps_closes("ㄏㄛㄇㄚ", &closes, "hó-ma"));
        assert!(!reading_passes_tps_closes("ㄏㄛㄇㄚ", &closes, "hó-má"));
        assert!(!reading_passes_tps_closes("ㄏㄛㄇㄚ", &closes, "hō-ma"));
    }

    // A fully-toned span matched the verbatim toned key: marks are stripped
    // before aligning, and ˙ (tone 8) sits on the toneless offsets too.
    // trace: `ㄐㄧㆵ˙ㆤˊ` (key form U+0307) → toneless `ㄐㄧㆵㆤ`; closes
    // 9 (8) and 12 (5). 一个 tsi̍t-ê ✓; 這个 tsit-ê (tone 4) ✗.
    #[test]
    fn verbatim_toned_matched_key_aligns_on_toneless_offsets() {
        let closes = [close(9, Marked('8')), close(12, Marked('5'))];
        assert!(reading_passes_tps_closes(
            "tps:ㄐㄧㆵ\u{0307}ㆤˊ",
            &closes,
            "tsi̍t-ê"
        ));
        assert!(!reading_passes_tps_closes(
            "tps:ㄐㄧㆵ\u{0307}ㆤˊ",
            &closes,
            "tsit-ê"
        ));
        let toned = [close(6, Marked('7')), close(12, Marked('5'))];
        assert!(reading_passes_tps_closes(
            "tps:ㄉㄞ˫ㄨㄢˊ",
            &toned,
            "tāi-uân"
        ));
        assert!(!reading_passes_tps_closes(
            "tps:ㄉㄞ˫ㄨㄢˊ",
            &toned,
            "tâi-uân"
        ));
    }

    // A partial-prefix extension's matched key runs past the last close;
    // only the typed part is checked. A close past the body is a reject.
    #[test]
    fn closes_ignore_the_matched_key_past_the_last_close() {
        let closes = [close(6, Marked('7'))];
        assert!(reading_passes_tps_closes(
            "tps:ㄉㄞㄨㄢㄒㄧ",
            &closes,
            "tāi-uân-si"
        ));
        assert!(!reading_passes_tps_closes(
            "ㄉㄞ",
            &[close(9, Boundary)],
            "tāi"
        ));
        assert!(!reading_passes_tps_closes(
            "ㄉㄞ",
            &[close(4, Boundary)],
            "tāi"
        ));
    }

    fn pin(body: &str, closes: &[TpsClose]) -> super::TonePin {
        super::TonePin::TpsTyped {
            body: body.to_owned(),
            closes: closes.to_vec(),
        }
    }

    // trace: `ㄍㆲ`␣`ㄍㄛ˪` — space at 6, ˪ = 3 at 12. 公告 kong1-ko3 is what
    // the space writes; 廣告 kong2-ko3 stays admitted, one rank behind.
    #[test]
    fn an_interior_space_ranks_unmarked_tones_first_and_drops_nothing() {
        let spaced = pin("ㄍㆲㄍㄛ", &[close(6, Boundary), close(12, Marked('3'))]);
        assert!(spaced.admits(Some("tps:ㄍㆲㄍㄛ"), "kóng-kò"));
        assert_eq!(spaced.space_tone_rank(Some("tps:ㄍㆲㄍㄛ"), "kong-kò"), 0);
        assert_eq!(spaced.space_tone_rank(Some("tps:ㄍㆲㄍㄛ"), "kóng-kò"), 1);
        // A user row aligns on its own glyphs.
        assert_eq!(spaced.space_tone_rank_user_row("kong-kò"), 0);
        assert_eq!(spaced.space_tone_rank_user_row("kóng-kò"), 1);
        // A stop coda: tone 4 is the unmarked one, tone 8 is not.
        let stop = pin("ㄐㄧㆵㆤ", &[close(9, Boundary), close(12, Marked('5'))]);
        assert_eq!(stop.space_tone_rank(None, "tsit-ê"), 0);
        assert_eq!(stop.space_tone_rank(None, "tsi̍t-ê"), 1);
    }

    #[test]
    fn no_space_or_no_mark_ranks_nothing() {
        // No space: `ㄐㄧㆵㆤ˫` 一下 keeps its order (#1419).
        let marked = pin("ㄍㆲㄍㄛ", &[close(12, Marked('3'))]);
        assert_eq!(marked.space_tone_rank(None, "kóng-kò"), 0);
        // No mark: the user is not typing tones (§31 `ㄉㄞ`␣`ㄍㄧ`).
        let spaced = pin("ㄍㆲㄍㄛ", &[close(6, Boundary)]);
        assert_eq!(spaced.space_tone_rank(None, "kóng-kò"), 0);
        assert_eq!(super::TonePin::None.space_tone_rank(None, "kóng-kò"), 0);
    }

    #[test]
    fn other_key_families_pass_through() {
        let closes = [close(1, Marked('2'))];
        assert!(reading_passes_tps_closes("tl:tai", &closes, "tâi"));
    }
}
