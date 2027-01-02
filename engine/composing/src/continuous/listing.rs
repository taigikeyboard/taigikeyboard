//! The candidate list a continuous-input fetch answers: the buffer it lists
//! from (`listing_buffer`), the assembled rows plus the §34 literal and the §44
//! Romanization Only dedupe (`listed_candidates`), and the learned-phrase
//! filter both the fetch and the edge-word read apply.

use super::{assemble_candidates, retain_first_by_key, Assembled, ListShape};
use crate::api::{Engine, ListingScope, Phase, UserRows};
use crate::derived::buffer_input_mode;
use crate::WordListStart;
use lexicon::dictionary_reader::NO_ROWID;
use lexicon::{LearnedEntry, RawCandidate, COVERAGE_KIND_FULL};
use phonetics::api::{is_hanji, roman_reading_eq};
use protos::engine::AppConfig;
use ranking::WALKER_COST_UNPRICED;

pub(crate) struct Listed {
    /// The string the shifted spans index.
    pub(crate) raw: String,
    /// The string the walk and the syllable grid were built on.
    pub(crate) segment_raw: String,
    pub(crate) shift: u32,
    pub(crate) mode: phonetics::InputMode,
    /// The fetch's keys and slot-0 cut (`Assembled::keys` / `synth`), for the
    /// explain view.
    pub(crate) keys: Option<crate::shadow::ContinuousKeys>,
    pub(crate) synth: Option<crate::continuous::SynthCut>,
    pub(crate) candidates: Vec<RawCandidate>,
    pub(crate) literal_at: Option<usize>,
    /// The Step 4d post-pass moved the one-word walker path ahead of
    /// one-syllable prefix picks (`continuous::assemble`).
    pub(crate) walker_moved: bool,
    /// Every reading has its own roman-only row (`continuous::han_lo`), so
    /// the §42 split draws Hanji rows as Hanji cells only.
    pub(crate) roman_twins: bool,
    /// Whether the nailed segment immediately before `segment_raw` ended inside
    /// an open neutral-tone span (used unconditionally for romanization; Hanji
    /// rendering additionally gates on `khinsiann_in_hanji`).
    pub(crate) prev_in_neutral: bool,
    /// Whether `segment_raw` starts at the very beginning of the composition
    /// (nothing nailed and not a mid-tail word list).
    pub(crate) at_buffer_start: bool,
    /// Hanji leaked into the buffer: an empty list, no cut.
    pub(crate) blocked: bool,
}

/// Whether this fetch lists Hàn-Lô lām romanization rows
/// (`AppConfig::lists_roman_twins`): only a TL / POJ buffer, so a TPS-glyph
/// buffer typed on a roman layout never offers one.
pub(crate) fn lists_roman_twins(config: &AppConfig, mode: phonetics::InputMode) -> bool {
    config.lists_roman_twins()
        && matches!(mode, phonetics::InputMode::Tl | phonetics::InputMode::Poj)
}

/// The buffer a fetch of `engine` lists from now — the pending tail, or the
/// stretch a word list starts at — and how it is read. `None` when the
/// engine is not composing.
pub(crate) struct ListingBuffer {
    /// The whole pending tail.
    pub(crate) tail: String,
    /// The listed buffer.
    pub(crate) listed: String,
    /// Where `listed` starts in `tail` (`0` for the last nailed segment's list).
    pub(crate) list_start: usize,
    pub(crate) shape: ListShape,
    pub(crate) mode: phonetics::InputMode,
    pub(crate) prev_in_neutral: bool,
    pub(crate) at_buffer_start: bool,
}

pub(crate) fn listing_buffer(engine: &Engine, config: &AppConfig) -> Option<ListingBuffer> {
    let state = engine.snapshot_state();
    let Phase::Continuous {
        raw: tail, nailed, ..
    } = &state.phase
    else {
        return None;
    };
    let scope = ListingScope::of(&state.phase, config)?;
    let (listed, list_start, shape, mode, prev_in_neutral, at_buffer_start) = match scope {
        ListingScope::Conversion(word_list_start) => {
            let (listed, list_start) = word_list_start.listed(nailed, tail);
            // v3.5.9 D / C-3b — mode upgrade: the buffer's content, not the
            // config, decides TPS. Any Bopomofo char (`phonetics::contains_tps`,
            // the same detection `derived::derived_display` uses) makes the fetch
            // `InputMode::Tps`, whatever `input_mode` says; a Bopomofo-free buffer
            // composes under `composing_mode`, which reads the TPS layout
            // (`input_mode = "tps"`, the only TPS wire — the engine ships inside
            // each app) as TL. So a TPS buffer that opens with `-` or a lone tone
            // mark takes the TL tables until its first Bopomofo glyph.
            //
            // Under a conversion, the whole tail decides, also for a list starting
            // inside it; the last nailed segment's list reads that segment too (the
            // tail after a pick may be empty or tone marks only).
            let mode = match word_list_start {
                WordListStart::LastNailed => buffer_input_mode(&listed, config),
                WordListStart::InTail(_) => buffer_input_mode(tail, config),
            };
            let prev_in_neutral = match word_list_start {
                WordListStart::LastNailed => crate::nailed::nailed_ends_in_khinsiann(
                    &nailed[..nailed.len().saturating_sub(1)],
                ),
                WordListStart::InTail(start) if start > 0 => false,
                WordListStart::InTail(_) => crate::nailed::nailed_ends_in_khinsiann(nailed),
            };
            let at_buffer_start = nailed.is_empty() && list_start == 0;
            (
                listed,
                list_start,
                ListShape::Word,
                mode,
                prev_in_neutral,
                at_buffer_start,
            )
        }
        ListingScope::CaretPrefix(caret) => {
            let listed = tail[..caret].to_string();
            // Determine InputMode strictly from the listed slice so an unlisted
            // suffix (e.g. TPS glyphs after a TL prefix) cannot switch lookup mode.
            let mode = buffer_input_mode(&listed, config);
            let prev_in_neutral = crate::nailed::nailed_ends_in_khinsiann(nailed);
            let at_buffer_start = nailed.is_empty();
            (
                listed,
                0,
                ListShape::Sentence,
                mode,
                prev_in_neutral,
                at_buffer_start,
            )
        }
        ListingScope::LastNailedSegment => {
            let (listed, nailed_before) = match nailed.split_last() {
                Some((last, rest)) => (last.raw_text.clone(), rest),
                None => (String::new(), &[][..]),
            };
            let mode = buffer_input_mode(&listed, config);
            let prev_in_neutral = crate::nailed::nailed_ends_in_khinsiann(nailed_before);
            let at_buffer_start = nailed_before.is_empty();
            (
                listed,
                0,
                ListShape::Sentence,
                mode,
                prev_in_neutral,
                at_buffer_start,
            )
        }
    };
    Some(ListingBuffer {
        tail: tail.clone(),
        listed,
        list_start,
        shape,
        mode,
        prev_in_neutral,
        at_buffer_start,
    })
}

/// The candidate list `requests::handle_fetch_at_pos` encodes, plus the buffer it
/// was built from. `None` when the engine is not composing.
pub(crate) fn listed_candidates(
    engine: &Engine,
    now_ms: i64,
    user_rows: &UserRows,
    context: &ranking::ContextRanks,
    literal_roman_candidate_disabled: bool,
    config: &AppConfig,
) -> Option<Listed> {
    let ListingBuffer {
        tail,
        listed,
        list_start,
        shape,
        mode,
        prev_in_neutral,
        at_buffer_start,
    } = listing_buffer(engine, config)?;
    let raw = listed.as_str();
    // v3.5.8 Phase 9 Item 11 — hanji guard (§15.3.E). The only input
    // modes are TL/POJ/TPS romanization; CJK never legitimately enters
    // the composing buffer. When it leaks in (paste, stale selection
    // residue) short-circuit to an empty candidate carrier instead of
    // letting the syllabifier / lexicon scan garbage. Ports the platform
    // D-8 guard (`LexiconService` Hanji classification) into the engine
    // so the behavior survives the Item 13 platform-fallback retire.
    if raw.is_empty() || is_hanji(raw) {
        return Some(Listed {
            raw: if raw.is_empty() {
                String::new()
            } else {
                raw.to_owned()
            },
            segment_raw: String::new(),
            shift: 0,
            mode: if raw.is_empty() {
                mode
            } else {
                phonetics::InputMode::Tl
            },
            keys: None,
            synth: None,
            candidates: Vec::new(),
            literal_at: None,
            walker_moved: false,
            roman_twins: false,
            prev_in_neutral: false,
            at_buffer_start: false,
            blocked: true,
        });
    }
    // Learned phrases (§50): one row per reading, the most-learned
    // separator form first.
    // Hàn-Lô lām: the lexicon gives every reading its romanization-only row,
    // and a phrase learned with a word written in romanization is in effect
    // only while it does.
    let roman_twins = lists_roman_twins(config, mode);
    let learned = first_learned_per_reading(&user_rows.learned, roman_twins);
    // v3.5.9 A2 seam — the 6-step assemble_candidates contract
    // (key build → span-local/partial fetch → recase → walker slot-0
    // prepend → POJ presentation pass → return). Wire encoding (step 6)
    // happens below via `raw_to_proto_candidate` + `with_continuous`.
    // The config's source filter flows into `ContinuousFetchCtx` so the
    // span-local + partial-prefix fetchers apply the same `Filter` the Tab3
    // browse path uses.
    let Assembled {
        mut candidates,
        walker_moved,
        keys,
        synth,
    } = assemble_candidates(
        raw,
        &user_rows.frequency,
        now_ms,
        &user_rows.custom,
        &learned,
        &first_learned_per_reading(&user_rows.abbreviated_learned, roman_twins),
        (
            &user_rows.edge_custom,
            &first_learned_per_reading(&user_rows.edge_learned, roman_twins),
        ),
        mode,
        context,
        config,
        shape,
        prev_in_neutral,
        at_buffer_start,
    );
    // INVARIANT_CONTINUOUS_LITERAL_ROMAN_CANDIDATE (§34): whenever composing
    // in TL/POJ — tone or no tone — surface the current composing result
    // (= the preedit WYSIWYG) as a roman-only candidate at index 0, so Hanji-romanization
    // mixing commits the romanization in one tap without toggling 文/A and
    // the list does not jump when a tone is added. Display-layer prepend —
    // the segmentation / cost primitive (`assemble_candidates`) is never
    // touched (incidents S5/§18/S9). NOT re-run through Step 5's POJ recase:
    // `derived_display` is already the mode-correct POJ/TL literal.
    //
    // §34 / S22 toggle (Show Typed Text First): when the user turns the setting OFF
    // the platform sends `literal_roman_candidate_disabled = true` and the
    // forced prepend is skipped — the dedupe `retain` lives inside this
    // block so it is skipped too. This suppresses ONLY the §34 WYSIWYG
    // prepend; roman-only rows and the multi-syllable OOV synth
    // `assemble_candidates` produced on its own stay (the walker emits no
    // one-syllable OOV synth in TL/POJ, #1030). Inverted sentinel: proto3
    // default `false` = show (legacy always-on), so un-wired builds are
    // unaffected.
    let mut literal_at = None;
    if !literal_roman_candidate_disabled {
        if let Some(mut literal) = literal_roman_candidate(raw, config, mode) {
            // Drop a pre-existing IDENTICAL bare-roman (hanji-absent)
            // so the literal is not duplicated; dict rows with hanji stay (a
            // `tâi`/台 dict candidate and a bare `tâi` commit differ — Codex
            // pre-impl F5).
            if roman_twins || config.is_single_script_display() {
                adopt_collapsed_dict_identity(&mut literal, &candidates, roman_twins);
            }
            candidates.retain(|c| !(c.hanji.is_none() && c.roman == literal.roman));
            candidates.insert(0, literal);
            literal_at = Some(0);
        }
    }
    // §44 Romanization Only display dedupe — must run AFTER the literal prepend (a pass
    // inside `assemble_candidates` never sees the literal → two `tâi` cells).
    if config.is_roman_only_display()
        && matches!(mode, phonetics::InputMode::Tl | phonetics::InputMode::Poj)
    {
        dedupe_display_roman(&mut candidates);
    }
    if list_start > 0 {
        let list_start = list_start as u32;
        for candidate in &mut candidates {
            candidate.consumed_span.0 += list_start;
            candidate.consumed_span.1 += list_start;
        }
    }
    let shift = u32::try_from(list_start).unwrap_or(u32::MAX);
    Some(Listed {
        raw: if list_start > 0 {
            tail.clone()
        } else {
            listed.clone()
        },
        segment_raw: listed,
        shift,
        mode,
        keys,
        synth,
        candidates,
        literal_at,
        walker_moved,
        roman_twins,
        prev_in_neutral,
        at_buffer_start,
        blocked: false,
    })
}

/// Romanization Only display dedupe (§44) — key = the **rendered roman alone**,
/// first-seen wins (top-ranked sorted row, or the §34 literal when it is in
/// the group). Mirror of `continuous::dedupe_same_commit_hanji` for the
/// other script; keys on the roman the user actually sees — the POJ
/// presentation pass already ran.
///
/// The consumed span was part of the key until 2026-09-03, on the reasoning
/// that a partial-prefix row and a full-buffer row are different actions.
/// They are — but under a single-script display they render as the same
/// string, so the user has no way to tell which cell commits which slice and
/// the second cell reads as a defect (USER: "the same Hanji or romanization must not appear twice").
/// A cell that reads exactly like an earlier one is never listed.
fn dedupe_display_roman(candidates: &mut Vec<RawCandidate>) {
    retain_first_by_key(candidates, |c| Some(c.roman.clone()));
}

/// Under a single-script display the §34 literal absorbs the dictionary row
/// that reads the same (`dedupe_display_roman` under Romanization Only; `protos::split_single_script_cells`'s
/// roman-cell dedupe under Hanji with Romanization), so tapping the literal becomes the only
/// way to commit that word. The literal therefore takes the absorbed row's
/// identity — `display_text` (the `canonical_text` NextWord and the frequency records key on)
/// and `canonical_tl` — while `roman` / `hanji: None` stay, so the cell still
/// reads, orders and writes the preedit literal. First-seen (top-ranked) wins
/// among homophones, the rule that picks the visible cell. Not applied under
/// Pairing, where the dictionary row keeps its own cell.
///
/// Consequence, deliberate: a single-syllable literal that inherits a
/// dictionary word joins a compound run with the nailed prefix
/// (`nailed::nailed_prefix`, `台` + literal `gí` → `tâi-gí`), exactly as the
/// absorbed dictionary cell would have.
///
/// With Hàn-Lô lām (`roman_twins`) — under any display it applies to — the
/// Hanji rows keep their own cells and the literal absorbs the reading's
/// romanization-only row instead, so it learns the romanization, never a
/// Hanji word.
fn adopt_collapsed_dict_identity(
    literal: &mut RawCandidate,
    candidates: &[RawCandidate],
    roman_twins: bool,
) {
    let Some(absorbed) = candidates
        .iter()
        .find(|c| c.hanji.is_some() != roman_twins && c.roman == literal.roman)
    else {
        return;
    };
    literal.display_text = absorbed.display_text.clone();
    literal.canonical_tl = absorbed.canonical_tl.clone();
}

/// Build the literal-roman candidate for Hanji-romanization fast input
/// (`INVARIANT_CONTINUOUS_LITERAL_ROMAN_CANDIDATE` §34 / dogfood S22).
///
/// Surfaces the **current composing result** — the preedit literal
/// (`derived_display`) — as a roman-only candidate **whenever** composing
/// in TL/POJ, tone or no tone. The candidate always mirrors the underline,
/// so the list does not jump when a tone is added: `tai`→`tai`,
/// `tai5`→`tâi`, `nng7`→`nn̄g`, `taigi`→`taigi`, `tai5-gi2`→`tâi-gí`. This
/// makes mixed Hanji-romanization input commit the romanization in one tap
/// without toggling 文/A, even in Hanji mode (PhahTaigi parity — the lomaji
/// candidate is always present, USER 2026-06-06: "the logic should be consistent").
///
/// Returns `Some` when:
/// * `mode` is TL or POJ — TPS is hanji-first (diacritic-glyph tones,
///   promoted to `InputMode::Tps` upstream); English excluded.
/// * the preedit literal is non-empty.
///
/// The candidate is roman-only (`hanji = None`),
/// with `roman ==` the preedit literal. `display_text` preserves the prior
/// literal learning key (except the dictionary identity inherited under a
/// single-script display — `adopt_collapsed_dict_identity`)
/// — WYSIWYG with the underline (§30 literal-no-fold: tone marks only, no spelling fold). It
/// mirrors the preedit EXACTLY. Each tone digit closes a segment: a valid
/// syllable takes its usual mark, anything else marks its last vowel
/// cluster (`tai5gi2` → `tâigí`, `taigi2` → `taigí`).
/// Tones 1 and 4 consume their digits without a visible mark. It
/// carries `canonical_tl` via `canonical_tl_form` of that stable learning
/// text, preserving tone boundaries and existing `(text, TL)` records.
fn literal_roman_candidate(
    raw: &str,
    config: &AppConfig,
    mode: phonetics::InputMode,
) -> Option<RawCandidate> {
    if !matches!(mode, phonetics::InputMode::Tl | phonetics::InputMode::Poj) {
        return None;
    }
    if raw.bytes().all(|b| b == b'-') {
        return None;
    }
    let literal = crate::derived::derived_display(raw, config);
    if literal.is_empty() {
        return None;
    }
    let learning_text = crate::derived::learning_text(raw, config);
    let canonical_tl = phonetics::api::canonical_tl_form(&learning_text, mode);
    Some(RawCandidate {
        rowid: NO_ROWID,
        consumed_span: (0, raw.len() as u32),
        syllable_count: literal.split('-').count().min(u8::MAX as usize) as u8,
        display_text: learning_text,
        roman: literal,
        hanji: None,
        canonical_tl,
        score: 0.0,
        frequency: 0,
        walker_cost: WALKER_COST_UNPRICED,
        bitmask: 0,
        user_weight: 0.0,
        context_rank: ranking::CONTEXT_RANK_NONE,
        coverage_kind: COVERAGE_KIND_FULL,
        is_custom: false,
    })
}

/// Learned phrases (§50) — one row per reading. Both strings are canonical
/// already (hanji as committed, canonical TL as the engine learned it) and
/// stay as stored; the per-mode lattice key is derived at the walker
/// (`learned_edge_keys`).
///
/// The same pair learned under two typed separators (`guá-sī` / `guá--sī`)
/// is two stored rows under `UNIQUE(hanji, roman)`; only the first in store
/// order (`learn_count DESC, updated_at DESC` — the form the user composed
/// most, then most recently) is kept, so a corrected separator wins over the
/// slip and one slip never displaces a settled phrase.
///
/// Without Hàn-Lô lām in effect (`roman_twins` false: the switch off, a
/// display or buffer it does not apply to) a phrase writing a word in
/// romanization — one only the switch could have taught
/// ([`writes_a_word_in_romanization`]) — is left out: it waits in the store
/// for the switch to come back on.
pub(crate) fn first_learned_per_reading(
    entries: &[LearnedEntry],
    roman_twins: bool,
) -> Vec<LearnedEntry> {
    let mut out: Vec<LearnedEntry> = Vec::with_capacity(entries.len());
    for e in entries
        .iter()
        .filter(|e| !e.hanji.is_empty() && !e.canonical_tl.is_empty())
        .filter(|e| roman_twins || !writes_a_word_in_romanization(e))
    {
        let same_reading = out.iter().any(|kept| {
            kept.hanji == e.hanji && roman_reading_eq(&kept.canonical_tl, &e.canonical_tl)
        });
        if !same_reading {
            out.push(e.clone());
        }
    }
    out
}

/// Whether a learned phrase writes one of its words wholly in romanization
/// (`我tsia̍h`, `記khí-lâi`, `我tsia̍h--ah`) — what only a Hàn-Lô lām
/// composition learns (§50: a hanji-less pick learns nothing otherwise). A
/// dictionary Han-Lo word keeps a Hanji syllable (`啥mih` / `siánn-mih`), so a
/// phrase holding one is not. Words are the reading's runs between a space or
/// a khinsiann `--`; a phrase whose Hanji does not align syllable by syllable
/// with its reading is taken as not.
pub(crate) fn writes_a_word_in_romanization(entry: &LearnedEntry) -> bool {
    let Some((hanji, _, readings)) =
        phonetics::api::align_hanji_syllables(&entry.hanji, &entry.canonical_tl)
    else {
        return false;
    };
    let mut word_is_romanized = false;
    for (index, (token, reading)) in hanji.iter().zip(&readings).enumerate() {
        let opens_word =
            index == 0 || reading.leading_sep.contains(' ') || reading.leading_sep.contains("--");
        if opens_word {
            if index > 0 && word_is_romanized {
                return true;
            }
            word_is_romanized = true;
        }
        word_is_romanized &= token.kind == phonetics::api::HanjiTokenKind::Roman;
    }
    word_is_romanized
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_phrase_writing_a_word_in_romanization_is_told_from_a_han_lo_word() {
        let phrase = |hanji: &str, canonical_tl: &str| LearnedEntry {
            hanji: hanji.into(),
            canonical_tl: canonical_tl.into(),
        };
        for (hanji, tl) in [
            ("我tsia̍h", "guá tsia̍h"),
            ("記khí-lâi", "kì khí-lâi"),
            ("記khí lâi", "kì khí-lâi"),
            ("記--khí-lâi", "kì--khí-lâi"),
            ("我tsia̍h--ah", "guá tsia̍h--ah"),
            ("m̄知影", "m̄ tsai-iánn"),
        ] {
            assert!(writes_a_word_in_romanization(&phrase(hanji, tl)), "{hanji}");
        }
        // A dictionary Han-Lo word keeps a Hanji syllable; Hanji alone.
        for (hanji, tl) in [
            ("我啥mih", "guá siánn-mih"),
            ("記起來", "kì khí-lâi"),
            ("好矣", "hó--ah"),
        ] {
            assert!(
                !writes_a_word_in_romanization(&phrase(hanji, tl)),
                "{hanji}"
            );
        }
    }

    /// A ranked row reading `roman` (+ `hanji`) over `span`; every other field defaulted.
    pub(crate) fn row(roman: &str, hanji: Option<&str>, span: (u32, u32)) -> RawCandidate {
        RawCandidate {
            rowid: NO_ROWID,
            consumed_span: span,
            syllable_count: 1,
            display_text: hanji.unwrap_or(roman).to_owned(),
            roman: roman.to_owned(),
            hanji: hanji.map(str::to_owned),
            canonical_tl: roman.to_owned(),
            score: 1.0,
            frequency: 1,
            walker_cost: WALKER_COST_UNPRICED,
            bitmask: 0,
            user_weight: 0.0,
            context_rank: ranking::CONTEXT_RANK_NONE,
            coverage_kind: lexicon::COVERAGE_KIND_FULL,
            is_custom: false,
        }
    }

    /// §44 Romanization Only display dedupe keys on the rendered roman ALONE: two rows
    /// reading `tâi` collapse even when they consume different slices of the
    /// buffer, because a single-script cell shows the user nothing that tells
    /// the two apart (USER 2026-09-03). First-seen — the top-ranked row, or
    /// the §34 literal — wins; a different roman is never touched.
    #[test]
    fn dedupe_display_roman_collapses_same_roman_across_spans() {
        let mut candidates = vec![
            row("tâi", None, (0, 4)),
            row("tâi", Some("台"), (0, 4)),
            row("tâi", Some("臺"), (0, 3)),
            row("tâi-gí", Some("台語"), (0, 6)),
        ];
        dedupe_display_roman(&mut candidates);
        assert_eq!(
            candidates
                .iter()
                .map(|c| (c.roman.as_str(), c.hanji.as_deref()))
                .collect::<Vec<_>>(),
            vec![("tâi", None), ("tâi-gí", Some("台語"))],
        );
    }

    // INVARIANT_CONTINUOUS_LITERAL_ROMAN_CANDIDATE (§34).
    // Hanji-romanization fast input: TL/POJ + written tone → roman-only literal candidate
    // (= preedit WYSIWYG) injected at index 0. Tests assert the GATE +
    // self-consistency; the literal string is asserted against
    // `derived_display` (the source of truth) rather than a hard-coded
    // diacritic so the two never drift.

    fn config_tl() -> AppConfig {
        AppConfig {
            input_mode: "tl".to_string(),
            oo_doubletap_enabled: false,
            nn_doubletap_enabled: false,
            is_hanji_first: false,
            output_both_scripts: false,
            candidate_display_mode: 0,
            syllable_separator: 0,
            force_lowercase_nasal_marker: false,
            tps_or_maps_to_er: false,
            hanji_conversion: None,
            dictionary_sources: None,
            custom_dictionary_disabled: false,
            c_types_affricate: false,
            f_types_hyphen: false,
            khinsiann_in_hanji: false,
            han_lo_mixed: false,
            tps_auto_correct_disabled: false,
            tps_auto_correct_rules: None,
            auto_space_enabled: false,
            han_lo_auto_space_enabled: false,
            han_lo_in_word_hyphen_enabled: false,
            nasal_marker_case_mode: 0,
            learning_paused: false,
        }
    }

    fn config_poj() -> AppConfig {
        AppConfig {
            input_mode: "poj".to_string(),
            ..config_tl()
        }
    }

    #[test]
    fn literal_roman_candidate_tl_single_syllable_is_tailo_wysiwyg() {
        // Headline case: `nng7` → the literal tone-marked roman (`nn̄g`),
        // roman-only (hanji None), matching the preedit byte-for-byte.
        let cfg = config_tl();
        let cand = literal_roman_candidate("nng7", &cfg, phonetics::InputMode::Tl)
            .expect("nng7 must yield a literal roman candidate");
        assert_eq!(cand.roman, crate::derived::derived_display("nng7", &cfg));
        assert_eq!(cand.display_text, cand.roman); // WYSIWYG: display == roman
        assert_ne!(cand.roman, "nng7"); // a tone-mark conversion happened
        assert!(cand.hanji.is_none());
        assert_eq!(cand.consumed_span, (0, 4));
        assert!(!cand.canonical_tl.is_empty()); // #7 identity sidechannel set
    }

    #[test]
    fn literal_roman_candidate_tl_goa2_keeps_literal_spelling() {
        // §30 literal: TL `goa2` displays `goá` (mark on `a`, NOT folded to
        // `guá`); the identity `canonical_tl` DOES fold to canonical TL `guá`.
        let cfg = config_tl();
        let cand = literal_roman_candidate("goa2", &cfg, phonetics::InputMode::Tl).unwrap();
        assert_eq!(cand.roman, crate::derived::derived_display("goa2", &cfg));
        assert_eq!(cand.canonical_tl, "gu\u{e1}"); // guá — cross-mode #7 identity
    }

    #[test]
    fn literal_roman_candidate_poj_uses_poj_diacritics() {
        // POJ mode is literal too: `goa2` → `góa` (mark on `o`).
        let cfg = config_poj();
        let cand = literal_roman_candidate("goa2", &cfg, phonetics::InputMode::Poj).unwrap();
        assert_eq!(cand.roman, crate::derived::derived_display("goa2", &cfg));
        assert!(cand.hanji.is_none());
    }

    #[test]
    fn literal_roman_candidate_hyphenated_multisyllable_included() {
        // Hyphenated fully-toned multi-syllable converts → included.
        let cfg = config_tl();
        let cand = literal_roman_candidate("tai5-gi2", &cfg, phonetics::InputMode::Tl).unwrap();
        assert_eq!(
            cand.roman,
            crate::derived::derived_display("tai5-gi2", &cfg)
        );
        assert!(cand.roman.contains('-'));
        assert_eq!(cand.syllable_count, 2);
    }

    #[test]
    fn literal_roman_candidate_toneless_now_shown() {
        // USER 2026-06-06: "the logic should be consistent": toneless input ALSO surfaces
        // the composing literal (= preedit), not only when toned. `taigi`
        // → `taigi`. (Previously gated on a written tone — now always shown.)
        let cfg = config_tl();
        let cand = literal_roman_candidate("taigi", &cfg, phonetics::InputMode::Tl).unwrap();
        assert_eq!(cand.roman, crate::derived::derived_display("taigi", &cfg));
        assert_eq!(cand.roman, "taigi");
        assert!(cand.hanji.is_none());
    }

    #[test]
    fn literal_roman_candidate_partial_single_syllable_shown() {
        // The candidate mirrors the preedit at every keystroke so the list
        // does not jump as the user types toward / past a tone. `ta` → `ta`.
        let cfg = config_tl();
        let cand = literal_roman_candidate("ta", &cfg, phonetics::InputMode::Tl).unwrap();
        assert_eq!(cand.roman, "ta");
    }

    #[test]
    fn literal_roman_candidate_preserves_digits_without_a_tone_target() {
        let cfg = config_tl();
        for raw in ["t2", "123", "tai-2"] {
            let cand = literal_roman_candidate(raw, &cfg, phonetics::InputMode::Tl).unwrap();
            assert_eq!(cand.roman, raw);
            assert_eq!(cand.roman, crate::derived::derived_display(raw, &cfg));
        }
    }

    #[test]
    fn literal_roman_candidate_permissive_tones_mirror_preview() {
        let cfg = config_tl();
        for (raw, expected) in [
            ("tai5gi2", "tâigí"),
            ("goa2ai3li2", "goáàilí"),
            ("tai1", "tai"),
            ("bak4", "bak"),
            ("tai1bak4", "taibak"),
            ("taigi2", "taigí"),
        ] {
            let cand = literal_roman_candidate(raw, &cfg, phonetics::InputMode::Tl).unwrap();
            assert_eq!(cand.roman, expected, "{raw}");
            assert_eq!(cand.roman, crate::derived::derived_display(raw, &cfg));
            assert_eq!(cand.consumed_span, (0, raw.len() as u32));
        }
    }

    #[test]
    fn literal_roman_candidate_preserves_existing_learning_keys() {
        for mode in [phonetics::InputMode::Tl, phonetics::InputMode::Poj] {
            let cfg = AppConfig {
                input_mode: if mode == phonetics::InputMode::Tl {
                    "tl"
                } else {
                    "poj"
                }
                .into(),
                ..config_tl()
            };
            for (raw, text, canonical_tl) in [
                ("a1i3", "a1i3", "a1i3"),
                ("ai3", "ài", "ài"),
                ("a1i1", "a1i1", "a1i1"),
                ("ai1", "ai1", "ai"),
                ("a4i3", "a4i3", "a4i3"),
                ("tai5gi2", "tai5gi2", "tai5gi2"),
            ] {
                let cand = literal_roman_candidate(raw, &cfg, mode).unwrap();
                assert_eq!(cand.display_text, text, "{mode:?}: {raw}");
                assert_eq!(cand.canonical_tl, canonical_tl, "{mode:?}: {raw}");
                assert_eq!(cand.roman, crate::derived::derived_display(raw, &cfg));
            }
        }
    }

    #[test]
    fn literal_roman_candidate_trailing_hyphen_mirrors_preedit() {
        // A trailing hyphen mirrors the preedit too (`tai5-` → `tâi-`); the
        // candidate stays consistent with the underline.
        let cfg = config_tl();
        let cand = literal_roman_candidate("tai5-", &cfg, phonetics::InputMode::Tl).unwrap();
        assert_eq!(cand.roman, crate::derived::derived_display("tai5-", &cfg));
    }

    #[test]
    fn literal_roman_candidate_empty_is_none() {
        // No composing content → no candidate.
        assert!(literal_roman_candidate("", &config_tl(), phonetics::InputMode::Tl).is_none());
    }

    #[test]
    fn literal_roman_candidate_tps_and_english_excluded() {
        // TPS is hanji-first (diacritic-glyph tones, not ASCII digits);
        // English is not Taigi romanization. Both excluded by the mode gate.
        let cfg = config_tl();
        assert!(literal_roman_candidate("nng7", &cfg, phonetics::InputMode::Tps).is_none());
        assert!(literal_roman_candidate("nng7", &cfg, phonetics::InputMode::English).is_none());
    }

    #[test]
    fn literal_roman_candidate_poj_doubletap_mirrors_preedit() {
        // POJ `oo`/`nn` doubletap preprocessing is preserved (`oo1`→`o͘`);
        // the candidate mirrors the preedit, including invisible tones 1/4.
        let cfg = AppConfig {
            input_mode: "poj".to_string(),
            oo_doubletap_enabled: true,
            nn_doubletap_enabled: true,
            ..config_tl()
        };
        for raw in ["oo1", "oo4", "oo2"] {
            let cand = literal_roman_candidate(raw, &cfg, phonetics::InputMode::Poj).unwrap();
            assert_eq!(cand.roman, crate::derived::derived_display(raw, &cfg));
        }
    }

    #[test]
    fn literal_learning_keys_preserve_poj_doubletap_and_nasal_case_settings() {
        for force_lowercase in [false, true] {
            let cfg = AppConfig {
                oo_doubletap_enabled: true,
                nn_doubletap_enabled: true,
                force_lowercase_nasal_marker: force_lowercase,
                ..config_poj()
            };
            for (raw, expected) in [
                ("oo1", "o͘1"),
                ("oo4", "o͘4"),
                ("oo2", "ó͘"),
                (
                    "SIANN1",
                    if force_lowercase {
                        "SIAⁿ1"
                    } else {
                        "SIAᴺ1"
                    },
                ),
            ] {
                let cand = literal_roman_candidate(raw, &cfg, phonetics::InputMode::Poj).unwrap();
                assert_eq!(cand.display_text, expected);
                assert_eq!(cand.roman, crate::derived::derived_display(raw, &cfg));
            }
        }
    }
}
