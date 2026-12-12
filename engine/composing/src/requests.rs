//! Decode `ComposingRequest` → `Intent`, apply against `Engine`, encode the
//! `ComposingResponse`. The generation-mismatch reset path also lives here
//! (per plan §5b.2).
//!
//! `Intent::FetchAtPos` is the v3.5.8 Phase 6 read-only continuous-input
//! candidate query. Unlike the other 12+ intents (which mutate engine
//! state via `transition::apply`), `FetchAtPos` needs lexicon state
//! (`lexicon::EngineHandle::with_state` — prefix index + dictionary +
//! syllable inventory) and so it is resolved here in dispatch outside
//! the pure transition table; it changes no composing state
//! ([`ListedAbbreviations`]). After v3.5.9 A2 the candidate-assembly
//! 6-step seam lives in [`crate::continuous::assemble_candidates`];
//! the listing around it (phase / hanji guards, the §34 literal) lives in
//! `continuous::listing`; dispatch only handles the proto → domain hoists
//! (`mode`, the source filter from `AppConfig.dictionary_sources`) and wire
//! encoding.
//!
//! The mode-aware key construction lives in `composing::continuous`
//! per the Phase 5 module contract pinned in
//! `engine/lexicon/src/continuous/`: TL/English emit `tl:<lowered>`,
//! POJ emits `poj:<lowered>` (v3.5.9 B-2 PR #309 promoted POJ to a
//! first-class FST key family via `phonetics::KeyFamily::for_input_mode`),
//! and TPS emits `tps:<bopomofo_toneless>` against the C-0 emit of
//! `dictionary.fst` (v3.5.9 D / C-3b promoted TPS to first-class via
//! the same shadow → lattice path TL/POJ already walk; the legacy
//! `build_keys_tps` `tl:`-folded path is retired).

use crate::api::{
    CaretDirection, CommitScript, ComposingError, ContinuousPick, Engine, Intent,
    ListedAbbreviations, UserRows,
};
use crate::continuous::{
    first_learned_per_reading, listed_candidates, listing_buffer, lists_roman_twins, ListingBuffer,
};
use lexicon::{ConsumedSpan, LearnedEntry, RawCandidate, SyllableInventory, COVERAGE_KIND_ABBREV};
use phonetics::api::is_hanji;
use protos::engine::{
    composing_request, AppConfig, CandidateMessage, CellScript, CommitScript as WireCommitScript,
    ComposingRequest, ComposingResponse, ContinuousResponse, FetchAtPos,
};
/// Decode the proto request into a typed `Intent`. Returns `MissingMethod`
/// when `oneof method` is empty.
pub fn decode_intent(req: &ComposingRequest) -> Result<Intent, ComposingError> {
    use composing_request::Method;
    let Some(method) = req.method.clone() else {
        return Err(ComposingError::MissingMethod);
    };
    Ok(match method {
        Method::Start(m) => Intent::Start { text: m.text },
        Method::Append(m) => Intent::Append { ch: m.char },
        Method::AppendHyphen(_) => Intent::AppendHyphen,
        Method::DeleteBackward(_) => Intent::DeleteBackward,
        Method::CommitRaw(_) => Intent::CommitRaw,
        Method::CommitPreeditThenInsertExternal(m) => {
            Intent::CommitPreeditThenInsertExternal { text: m.text }
        }
        Method::ConfirmCompositionThenInsert(m) => Intent::ConfirmCompositionThenInsert {
            candidate: m.candidate.map(|pick| ContinuousPick {
                script: commit_script(pick.script()),
                roman: pick.roman,
                canonical_text: pick.canonical_text,
                association_tl: pick.association_tl,
                hanji: pick.hanji,
                consumed_bytes: pick.consumed_bytes as usize,
                syllable_count: clamp_syllable_count(pick.syllable_count),
            }),
            text: m.text,
            auto_space_enabled: m.auto_space_enabled,
            candidate_spacing_enabled: m.candidate_spacing_enabled,
        },
        Method::Reset(_) => Intent::Reset,
        // The user rows are the engine's own reads (`UserRows`); a platform
        // sends none.
        Method::FetchAtPos(m) => {
            fetch_at_pos_intent(&m, UserRows::default(), ranking::ContextRanks::default())
        }
        Method::CommitContinuous(m) => Intent::CommitContinuous {
            script: commit_script(m.script()),
            roman: m.roman,
            canonical_text: m.canonical_text,
            association_tl: m.association_tl,
            hanji: m.hanji,
            consumed_bytes: m.consumed_bytes as usize,
            syllable_count: clamp_syllable_count(m.syllable_count),
        },
        Method::CommitPrediction(m) => Intent::CommitPrediction {
            script: commit_script(m.script()),
            roman: m.roman,
            hanji: m.hanji,
            canonical_tl: m.canonical_tl,
            canonical_text: m.canonical_text,
        },
        Method::TelexKey(m) => Intent::TelexKey { key: m.key },
        Method::TpsKey(m) => Intent::TpsKey { key: m.key },
        Method::TpsCycle(m) => Intent::TpsCycle {
            rings: m.rings.into_iter().map(|ring| ring.members).collect(),
        },
        Method::CommitAsShown(_) => Intent::CommitAsShown,
        Method::CommitAsTyped(_) => Intent::CommitAsTyped,
        Method::MoveCaret(m) => Intent::MoveCaret {
            direction: match m.direction() {
                protos::engine::CaretDirection::Left => Some(CaretDirection::Left),
                protos::engine::CaretDirection::Right => Some(CaretDirection::Right),
                protos::engine::CaretDirection::Start => Some(CaretDirection::Start),
                protos::engine::CaretDirection::End => Some(CaretDirection::End),
                protos::engine::CaretDirection::Unspecified => None,
            },
        },
    })
}

/// The fetch intent for a wire `FetchAtPos`, ranked with `user_rows` and
/// `context`. Its source filter is the request config's
/// (`source_filter_bitmask`), resolved when the fetch is answered.
pub fn fetch_at_pos_intent(
    fetch: &FetchAtPos,
    user_rows: UserRows,
    context: ranking::ContextRanks,
) -> Intent {
    Intent::FetchAtPos {
        now_ms: fetch.now_ms,
        literal_roman_candidate_disabled: fetch.literal_roman_candidate_disabled,
        user_rows,
        context,
    }
}

/// The dictionary source filter `config.dictionary_sources` resolves to — the
/// one filter the fetch, the TPS Hanji conversion and the nailed-join compound
/// oracle apply: every source when the request names no switches (fixtures,
/// an un-wired sender), `0` when it turns every dictionary off (§57).
pub(crate) fn source_filter_bitmask(config: &AppConfig) -> u32 {
    lexicon::api::source_filter_bitmask(config)
}

/// Pure dispatch entry: decode the proto request into an `Intent` and
/// apply it against `engine`. Generation-mismatch handling lives one
/// layer up in `EngineHandle::handle` (`handle.rs`); this fn is the
/// in-process Rust API also used directly by the workspace tests.
///
/// The read-only intent (`FetchAtPos`) is short-circuited via
/// [`apply`] → [`query_listing`] (not `engine.apply`) so the pure transition
/// table stays free of lexicon access. See module docs.
pub fn handle(
    req: &ComposingRequest,
    engine: &mut Engine,
    config: &AppConfig,
) -> Result<ComposingResponse, ComposingError> {
    let intent = decode_intent(req)?;
    Ok(apply(intent, engine, config))
}

/// Apply an already-decoded intent. Read-only intents are answered by
/// [`query_listing`] so the pure transition table never sees them; the rows
/// a fetch listed are recorded on `engine` (`Engine::remember_listing`).
pub fn apply(intent: Intent, engine: &mut Engine, config: &AppConfig) -> ComposingResponse {
    if intent.is_read_only() {
        let (response, listing) = query_listing(&intent, engine, config);
        engine.remember_listing(listing, config);
        response
    } else {
        engine.apply(intent, config)
    }
}

/// Answer a read-only intent (`Intent::is_read_only`) from `engine` without
/// mutating it — the `&Engine` receiver is the type-level guarantee that
/// `EngineHandle` relies on when it runs a fetch against a released-lock
/// clone. Callers gate on `is_read_only`; a mutating intent here is a
/// programming error. Also answers the rows the list holds
/// ([`ListedAbbreviations`]) for the caller to record on the engine it
/// answered for (`Engine::remember_listing`) — `None` when not composing.
pub fn query_listing(
    intent: &Intent,
    engine: &Engine,
    config: &AppConfig,
) -> (ComposingResponse, Option<ListedAbbreviations>) {
    match intent {
        Intent::FetchAtPos {
            now_ms,
            literal_roman_candidate_disabled,
            user_rows,
            context,
        } => handle_fetch_at_pos(
            engine,
            *now_ms,
            user_rows,
            context,
            *literal_roman_candidate_disabled,
            config,
        ),
        mutating => unreachable!("query_listing() called with mutating intent {mutating:?}"),
    }
}

/// Phase 6 read-only continuous-input candidate query.
///
/// Returns a `ComposingResponse` snapshot of the current engine state
/// with `continuous: Some(ContinuousResponse { candidates })` populated
/// when `Phase::Continuous` and lexicon state is available; in any
/// other case returns the snapshot with `continuous = None` (an empty
/// candidate list is encoded as the carrier present with empty
/// `candidates`, distinct from "FetchAtPos was a no-op because state
/// was wrong").
///
/// v3.5.9 A2: the candidate-assembly 6-step seam lives in
/// [`crate::continuous::assemble_candidates`] and the listing around it
/// (phase / hanji guards, the §34 literal) in `continuous::listing`; this fn
/// does the wire encoding.
///
/// Under a Hanji conversion the request asks for, the list is the word
/// before the caret's (H4): the text from [`Engine::word_list_start`] as
/// [`crate::continuous::ListShape::Word`], spans shifted back into the tail's coordinates — or,
/// for the last nailed segment's list, left in those of the tail its pick
/// re-opens (that segment's raw text followed by the tail).
fn handle_fetch_at_pos(
    engine: &Engine,
    now_ms: i64,
    user_rows: &UserRows,
    context: &ranking::ContextRanks,
    literal_roman_candidate_disabled: bool,
    config: &AppConfig,
) -> (ComposingResponse, Option<ListedAbbreviations>) {
    let snapshot = engine.snapshot(config);
    let Some(listed) = listed_candidates(
        engine,
        now_ms,
        user_rows,
        context,
        literal_roman_candidate_disabled,
        config,
    ) else {
        return (snapshot, None);
    };
    // Before the wire encoding drops `coverage_kind`; the spans are already
    // in the coordinates a pick's `consumed_bytes` uses.
    let listing = engine.listing_basis(config).map(|basis| {
        let rows = listed
            .candidates
            .iter()
            .filter(|candidate| candidate.coverage_kind == COVERAGE_KIND_ABBREV)
            .map(|candidate| {
                (
                    candidate.consumed_span.1,
                    candidate.display_text.clone(),
                    candidate.canonical_tl.clone(),
                )
            })
            .collect();
        ListedAbbreviations::new(basis, rows)
    });
    let roman_twins = listed.roman_twins;
    let candidates: Vec<CandidateMessage> = listed
        .candidates
        .into_iter()
        .map(|candidate| raw_to_proto_candidate(candidate, config))
        .collect();
    let candidates = if config.splits_single_script_cells() {
        // With roman twins a Hanji row whose reading's roman-only row made the
        // list draws no roman cell: that row is the cell, with the
        // romanization's own identity. One whose twin is not listed (the
        // whole-sentence row, a row past the partial-prefix cap) keeps its own.
        let listed_romanizations: std::collections::HashSet<String> = if roman_twins {
            candidates
                .iter()
                .filter(|c| c.hanji.as_deref().is_none_or(str::is_empty))
                .map(|c| c.roman.clone())
                .collect()
        } else {
            std::collections::HashSet::new()
        };
        protos::split_single_script_cells(
            candidates,
            |c| c.hanji.as_deref().unwrap_or_default(),
            |c| {
                if c.hanji.as_deref().is_some_and(|h| !h.is_empty())
                    && listed_romanizations.contains(&c.roman)
                {
                    ""
                } else {
                    &c.roman
                }
            },
            |c, script| c.set_cell_script(script),
        )
    } else {
        candidates
    };
    (
        with_continuous(snapshot, ContinuousResponse { candidates }),
        listing,
    )
}

/// Whether the open continuous composition's current listed buffer can run
/// Step 4c and produce more than [`lexicon::ABBREV_OUTPUT_CAP`] candidate
/// rows before truncation. Used by `dispatch::fetch` to skip loading
/// `abbrev_count > 0` rows in Pass 1 whenever Step 4c cannot truncate
/// (single letters, tone-pinned or multi-syllable buffers, and small
/// `*-abbrev:` keys such as `tai` / `lan` / `gua` / `kip` with ≤ 45
/// entries, or ≤ 22 entries when [`lists_roman_twins`] is active because
/// `han_lo::add_roman_twins` can emit up to two rows per source entry);
/// larger keys (e.g. `si`, `li`, `ai`, or `ksl` under Hàn-Lô lām) still seed
/// Pass 1, reading `abbrev_count > 0` rows via `idx_abbrev_used` (bounded by
/// `UserFrequencyStore::shipped_capacity()`, 20,000 rows).
pub fn abbrev_query_may_truncate(
    engine: &Engine,
    user_rows: &UserRows,
    config: &AppConfig,
) -> bool {
    let Some(ListingBuffer { listed, mode, .. }) = listing_buffer(engine, config) else {
        return false;
    };
    if listed.is_empty() || is_hanji(&listed) {
        return false;
    }
    let Some(query) = crate::shadow::abbrev_query(&listed, mode) else {
        return false;
    };
    let per_entry_max = if lists_roman_twins(config, mode) {
        2
    } else {
        1
    };
    let max_untruncated_sources = lexicon::ABBREV_OUTPUT_CAP / per_entry_max;
    let user_upper = user_rows
        .custom
        .len()
        .saturating_add(user_rows.learned.len())
        .saturating_add(user_rows.abbreviated_learned.len());
    if user_upper > max_untruncated_sources {
        return true;
    }
    let remaining_budget = max_untruncated_sources - user_upper;
    lexicon::EngineHandle::with_state(|state| {
        Ok(state
            .prefix_index
            .as_ref()
            .is_some_and(|index| index.has_exact_more_than(&query.fst_key, remaining_budget)))
    })
    .unwrap_or(false)
}

/// The toneless body of every edge of the sentence walk a fetch of `engine`
/// makes now, and the mode they are keyed in — what the dispatch layer reads
/// the custom words and learned phrases filed inside the buffer with
/// (`UserRows::edge_custom` / `edge_learned`), so `m̄知影` meets its edge in
/// `guamtsaiiann`. `None` when not composing, or for a buffer the fetch
/// blocks (Hanji leaked in).
pub fn walker_edge_keys(
    engine: &Engine,
    config: &AppConfig,
) -> Option<(Vec<String>, phonetics::InputMode)> {
    let ListingBuffer { listed, mode, .. } = listing_buffer(engine, config)?;
    if listed.is_empty() || is_hanji(&listed) {
        return None;
    }
    lexicon::EngineHandle::with_state(|state| {
        Ok(state.syllable_inventory.as_ref().map(|inv| {
            let keys = crate::shadow::build_continuous_keys(&listed, inv, mode);
            crate::continuous::edge_toneless_bodies(&keys, mode)
        }))
    })
    .ok()
    .flatten()
    .map(|bodies| (bodies, mode))
}

/// Every word the sentence walk of a fetch of `engine` could write on any of
/// its edges — the dictionary's homophones (under Hàn-Lô lām each reading's
/// romanization too) and the words of `user_rows`' custom entries and learned
/// phrases, the inner edges' included — deduplicated: the words whose user
/// counts can change the sentence, which the dispatch layer reads before the
/// fetch it ranks with (a picked `tsia̍h` inside `guatsiah`, a picked 予
/// inside `uhootsinghu`). Empty when not composing.
pub fn walker_edge_words(engine: &Engine, user_rows: &UserRows, config: &AppConfig) -> Vec<String> {
    let Some(ListingBuffer { listed, mode, .. }) = listing_buffer(engine, config) else {
        return Vec::new();
    };
    if listed.is_empty() || is_hanji(&listed) {
        return Vec::new();
    }
    let custom: Vec<lexicon::CustomEntry> = user_rows
        .custom
        .iter()
        .chain(&user_rows.edge_custom)
        .cloned()
        .collect();
    let roman_twins = lists_roman_twins(config, mode);
    let learned: Vec<LearnedEntry> = first_learned_per_reading(
        &user_rows
            .learned
            .iter()
            .chain(&user_rows.edge_learned)
            .cloned()
            .collect::<Vec<_>>(),
        roman_twins,
    );
    let mut words = lexicon::EngineHandle::with_state(|state| {
        let (Some(inv), Some(prefix_index), Some(dict)) = (
            state.syllable_inventory.as_ref(),
            state.prefix_index.as_ref(),
            state.dictionary.as_ref(),
        ) else {
            return Ok(Vec::new());
        };
        let keys = crate::shadow::build_continuous_keys(&listed, inv, mode);
        let ctx = lexicon::ContinuousFetchCtx {
            enabled_sources_bitmask: source_filter_bitmask(config),
            freq_map: &ranking::FrequencyMap::new(),
            now_ms: 0,
            context: ranking::ContextRanks::empty(),
            custom: &custom,
            learned: &learned,
            abbreviated_learned: &[],
            prefix_index,
            dict,
            mode,
            tone_pin: crate::shadow::whole_buffer_tone_pin(&listed, mode, Some(inv)),
            whole_buffer_key: None,
            khinsiann_in_hanji: config.khinsiann_in_hanji,
            roman_twins,
        };
        Ok(crate::continuous::edge_homophone_words(&keys, &ctx))
    })
    .unwrap_or_default();
    let mut seen: std::collections::HashSet<String> = words.iter().cloned().collect();
    let user_words = custom
        .iter()
        .map(|entry| entry.word(mode))
        .chain(learned.iter().map(|entry| entry.hanji.clone()));
    words.extend(user_words.filter(|word| seen.insert(word.clone())));
    words
}

/// Inventory-injected hermetic test seam for continuous-input key
/// building: the same [`crate::shadow::build_continuous_keys`] that
/// [`crate::continuous::assemble_candidates`] runs (barriers and typed
/// hyphen runs included), so the `engine/composing/tests/continuous_keys_*.rs`
/// integration tests pin production keys against a hermetic inventory
/// without installing the global `LexiconHandle` singleton. Public
/// (`#[doc(hidden)]`) for the test crate boundary; production callers
/// must NOT reach for it. The pipeline is documented on
/// [`crate::shadow::build_shadow_lattice_with_barriers`] and
/// [`crate::shadow::keys::left_anchored_keys_and_restrictions`].
#[doc(hidden)]
pub fn build_continuous_keys_with_inventory(
    raw: &str,
    inv: &SyllableInventory,
    mode: phonetics::InputMode,
) -> Vec<(ConsumedSpan, String)> {
    crate::shadow::build_continuous_keys(raw, inv, mode).keys
}

fn raw_to_proto_candidate(c: RawCandidate, config: &AppConfig) -> CandidateMessage {
    let tps_text = if config.is_tps_layout() {
        tps_cell_text(&c, config.tps_or_maps_to_er)
    } else {
        String::new()
    };
    CandidateMessage {
        consumed_span_end: c.consumed_span.1,
        syllable_count: c.syllable_count as u32,
        display_text: c.display_text,
        // v3.5.8 Phase 9 Item 5 — `roman` is always non-empty for a
        // dictionary-sourced candidate; it is the display romanization
        // for the active input mode (TL, or POJ-display after the
        // continuous seam's POJ presentation pass). `hanji` is a proto3
        // `optional string` so prost serializes `None` as wire-absent
        // (distinguishes a roman-only candidate from defective empty-string emission).
        // See `docs/engine/continuous-candidate-display.md` §4.2.
        roman: c.roman,
        hanji: c.hanji,
        // v3.6.1 R2 — identity sidechannel: canonical TL (NOT the
        // POJ-rendered display `roman`). The platform round-trips it back
        // into `CommitContinuous.association_tl` on tap. Empty only for
        // TPS-OOV hanji-absent candidates with no recoverable dict TL.
        canonical_tl: c.canonical_tl,
        tps_text,
        cell_script: CellScript::Paired as i32,
    }
}

/// What a candidate's one-script cell shows under the TPS layout: its Hanji, or
/// for a Hanji-less candidate its romanization as Bopomofo — the rendering
/// `commit_text` writes for that pick.
fn tps_cell_text(c: &RawCandidate, or_maps_to_er: bool) -> String {
    match c.hanji.as_deref().filter(|hanji| !hanji.is_empty()) {
        Some(hanji) => hanji.to_owned(),
        None => phonetics::api::tl_display_to_tps(&c.roman, or_maps_to_er),
    }
}

/// `snapshot` already has the right `preedit` / `effect` / `is_composing`
/// for `Phase::Continuous`; only the continuous
/// carrier needs population.
fn with_continuous(
    mut snapshot: ComposingResponse,
    continuous: ContinuousResponse,
) -> ComposingResponse {
    snapshot.continuous = Some(continuous);
    snapshot
}

/// The script a `CommitContinuous` names: `None` for `UNSPECIFIED`, which
/// prost also reads an unknown (newer) script as — the commit is ignored.
fn commit_script(script: WireCommitScript) -> Option<CommitScript> {
    match script {
        WireCommitScript::Unspecified => None,
        WireCommitScript::Lead => Some(CommitScript::Lead),
        WireCommitScript::Other => Some(CommitScript::Other),
        WireCommitScript::Hanji => Some(CommitScript::Hanji),
        WireCommitScript::Roman => Some(CommitScript::Roman),
    }
}

/// Clamp the syllable count into `u8`. FST romanization keys are only
/// emitted for readings of at most 4 syllables
/// (`dictionary/build/create_fst.py::MAX_SYLLABLES_TL_NUM`); the proto
/// field is u32 so callers could in principle send larger values.
/// Saturate to `u8::MAX` so Continuous transition.rs sees a typed
/// value matching `NailedSegment.syllable_count: u8`.
fn clamp_syllable_count(value: u32) -> u8 {
    value.min(u8::MAX as u32) as u8
}

#[cfg(test)]
mod tests {
    //! Unit tests for the pure helpers that stayed in requests.rs after
    //! v3.5.9 A2 (`raw_to_proto_candidate`, `clamp_syllable_count`).
    //! Helpers that moved into [`crate::continuous`] carry their tests
    //! into that module verbatim. Dispatch-level integration (decode
    //! round-trip, degraded paths) lives in
    //! `engine/composing/tests/dispatch_continuous.rs` because it needs
    //! the `Engine` + lexicon singletons.

    use super::*;
    use crate::continuous::candidate_row as row;
    use lexicon::dictionary_reader::NO_ROWID;
    use ranking::WALKER_COST_UNPRICED;

    #[test]
    fn clamp_syllable_count_saturates() {
        assert_eq!(clamp_syllable_count(0), 0);
        assert_eq!(clamp_syllable_count(1), 1);
        assert_eq!(clamp_syllable_count(255), 255);
        assert_eq!(clamp_syllable_count(256), 255);
        assert_eq!(clamp_syllable_count(u32::MAX), 255);
    }

    /// v3.5.8 Phase 9 Item 5 — `raw_to_proto_candidate` must propagate
    /// `roman` and `hanji` onto the wire. Records with hanji carry both;
    /// roman-only records emit `roman` only and leave proto `hanji` as
    /// `None` (proto3 `optional string` wire-absent, NOT `Some("")`).
    #[test]
    fn raw_to_proto_candidate_propagates_roman_and_some_hanji() {
        let raw = RawCandidate {
            rowid: NO_ROWID,
            consumed_span: (0, 7),
            syllable_count: 2,
            display_text: "臺灣".to_owned(),
            roman: "tâi-uân".to_owned(),
            hanji: Some("臺灣".to_owned()),
            canonical_tl: "tâi-uân".to_owned(),
            score: 1.5,
            frequency: 12,
            walker_cost: WALKER_COST_UNPRICED,
            bitmask: 0,
            user_weight: 0.0,
            context_rank: ranking::CONTEXT_RANK_NONE,
            coverage_kind: lexicon::COVERAGE_KIND_FULL,
            is_custom: false,
        };
        let proto = raw_to_proto_candidate(raw, &AppConfig::default());
        assert_eq!(proto.roman, "tâi-uân");
        assert_eq!(proto.hanji.as_deref(), Some("臺灣"));
        assert_eq!(proto.display_text, "臺灣");
        // R2 — canonical TL sidechannel propagates onto the wire.
        assert_eq!(proto.canonical_tl, "tâi-uân");
    }

    #[test]
    fn raw_to_proto_candidate_emits_none_hanji_for_tailo() {
        let raw = RawCandidate {
            rowid: NO_ROWID,
            consumed_span: (0, 3),
            syllable_count: 1,
            display_text: "tāi".to_owned(),
            roman: "tāi".to_owned(),
            hanji: None,
            canonical_tl: "tāi".to_owned(),
            score: 0.5,
            frequency: 3,
            walker_cost: WALKER_COST_UNPRICED,
            bitmask: 0,
            user_weight: 0.0,
            context_rank: ranking::CONTEXT_RANK_NONE,
            coverage_kind: lexicon::COVERAGE_KIND_FULL,
            is_custom: false,
        };
        let proto = raw_to_proto_candidate(raw, &AppConfig::default());
        assert_eq!(proto.roman, "tāi");
        assert!(proto.hanji.is_none());
        assert_eq!(proto.display_text, "tāi");
        assert_eq!(proto.tps_text, "", "off the TPS layout");
    }

    #[test]
    fn raw_to_proto_candidate_fills_the_tps_cell_text_under_the_tps_layout() {
        let tps = AppConfig {
            input_mode: "tps".to_owned(),
            ..AppConfig::default()
        };
        // trace: a Hanji-bearing cell shows its Hanji; a Hanji-less (or
        // empty-Hanji) `ka` renders as ㄍㄚ (tone 1 carries no mark).
        assert_eq!(
            raw_to_proto_candidate(row("ka", Some("家"), (0, 3)), &tps).tps_text,
            "家"
        );
        assert_eq!(
            raw_to_proto_candidate(row("ka", None, (0, 3)), &tps).tps_text,
            "ㄍㄚ"
        );
        assert_eq!(
            raw_to_proto_candidate(row("ka", Some(""), (0, 3)), &tps).tps_text,
            "ㄍㄚ"
        );
        // A Hanji-less neutral-tone reading: `˙` U+02D9 before the syllable.
        // trace: m̄ → ㆬ + ˫ (tone 7); --eh → ㆤㆷ (tone 4 unmarked).
        assert_eq!(
            raw_to_proto_candidate(row("m̄ --eh", None, (0, 6)), &tps).tps_text,
            "ㆬ˫ \u{02d9}ㆤㆷ"
        );
    }
}
