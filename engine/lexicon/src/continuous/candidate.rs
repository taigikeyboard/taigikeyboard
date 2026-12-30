//! Continuous candidate construction: dictionary / custom / learned rows to
//! [`RawCandidate`], plus the `(hanji, span)` + (`roman` or `canonical_tl`) dedupe.

use ranking::{
    calculate_continuous_score, sort_by_candidate_key, source_tier_rank, ContextRanks, FrequencyMap,
};

use super::abbrev::AbbrevQuery;
use super::{
    custom_abbreviation_matches, custom_reach, fused_custom_typed_key, ConsumedSpan,
    ContinuousFetchCtx, CustomEntry, CustomReach, LearnedEntry, RawCandidate, COVERAGE_KIND_ABBREV,
    COVERAGE_KIND_PARTIAL_PREFIX,
};
use crate::dictionary_reader::{DictionaryRecord, NO_ROWID, WALKER_COST_UNPRICED};

/// Shared tail of every phonetic continuous fetch: merge `custom_dictionary.db`
/// hits into the dictionary candidates `out`, collapse duplicates equal on
/// `(hanji, span)` and on `roman` or `canonical_tl` (word identity), then apply the [`CandidateSortKey`](ranking::CandidateSortKey) sort.
/// `coverage_kind` is the path's own — `COVERAGE_KIND_FULL` on the exact
/// path, `COVERAGE_KIND_PARTIAL_PREFIX` on the partial-prefix path — and is
/// stamped on the custom synths so they sort by match kind like any row
/// (Codex pre-impl D6).
///
/// **Custom merge** (v3.5.8 Phase 9 Item 12): a custom entry is measured
/// against `typed_key`, the whole-buffer key, by the dictionary's own rules
/// ([`custom_reach`](super::custom_reach), product owner 2026-10-12): the exact
/// path takes an [`Exact`](super::CustomReach::Exact) entry, the
/// partial-prefix path an `Exact` or an
/// [`Extension`](super::CustomReach::Extension) one — never a word whose final
/// syllable was not typed into. `typed_key = None` admits none. The
/// abbreviation block takes its own ([`merge_user_abbreviations`]). Each
/// admitted entry is synthesized as a full-buffer candidate
/// (`consumed_span = (0, raw_len)`, `is_custom = true` → `source_tier_rank`
/// rank 0) and appended AFTER the FST hits so a `(canonical_tl, hanji)`
/// duplicate keeps the earlier-inserted `dict.bin` candidate only when source
/// ranks tie (they never do — custom rank 0 < every `dict.bin` rank ≥ 1, so
/// the custom entry always wins its collision). See
/// `docs/engine/continuous-commit-and-display.md` §10.10.
///
/// A custom entry is synthesized whole-buffer, so the buffer's
/// [`TonePin`](super::TonePin) applies to it exactly as to a dictionary hit: with the
/// tail syllable space-closed (§41), or a syllable typed with its digit
/// (§17), an entry whose reading disagrees there is not what the user
/// asked for. Custom matching itself is toneless, so skipping this would
/// let the tone promise leak through the custom source, which is appended
/// AFTER dictionary filtering. On the partial-prefix path the typed body
/// is a strict prefix of the entry's reading, so the check lands on the
/// syllables typed so far, not on the entry's own tail.
///
/// **Dedupe** (Item 12): `dict.bin` is already collapsed by
/// `dictionary/build/merge_csv.py:107`'s `groupby(["hanzi", "_tl_key"])`,
/// so the only realistic duplicate is custom-vs-`dict.bin` sharing a
/// hanji and a roman or `canonical_tl` identity. MUST run BEFORE the `CandidateSortKey` sort: the winner is
/// the lowest `source_tier_rank` survivor (custom rank 0 beats any
/// `dict.bin` tier), which is NOT what the full sort would pick (it
/// weighs `walker_cost` / `score` / `freq` ahead of `source_rank`, so a `dict.bin`
/// duplicate could otherwise mask the user's custom entry). `(reading,
/// hanji)` is the dual key (Codex pre-impl D1) so reading variants of
/// the same hanji are preserved (spellings of one reading collapse); S2 extends it with `consumed_span` (Codex
/// pre-impl S2 Q1d) — both the custom synth and its `dict.bin` duplicate
/// are emitted at the same `(0, raw_len)` span so the collapse still fires.
///
/// **Sort** (Phase 9.1): `stable_idx` is stamped from pre-sort element
/// position via `enumerate()` BEFORE any sorting machinery runs, so the
/// index reflects insertion order (caller-provided `keys` order × FST
/// byte-sort) and is independent of how the sort algorithm invokes the key
/// extractor — `slice::sort_by_cached_key` does NOT contractually pin that
/// order; earlier revisions incrementing a counter inside the closure were
/// silently relying on stdlib internals (Codex PR #262 r3216153007; PR-9.1
/// PR-bot R1 fix `be86f5f7`). No truncate here: the partial-prefix bounded
/// wrapper applies `PARTIAL_PREFIX_OUTPUT_CAP` itself, and Step 4b in
/// `composing::continuous` takes the un-truncated pool.
pub(super) fn merge_custom_dedupe_sort(
    mut out: Vec<RawCandidate>,
    ctx: &ContinuousFetchCtx<'_>,
    raw_len: u32,
    typed_key: Option<&str>,
    coverage_kind: u8,
) -> Vec<RawCandidate> {
    if let Some(typed_key) = typed_key.filter(|_| !ctx.custom.is_empty()) {
        let fused_key = fused_custom_typed_key(typed_key);
        push_custom_entries(
            &mut out,
            ctx,
            raw_len,
            coverage_kind,
            |roman| match custom_reach(&fused_key, roman) {
                CustomReach::Exact => true,
                CustomReach::Extension => coverage_kind == COVERAGE_KIND_PARTIAL_PREFIX,
                CustomReach::Unreached => false,
            },
        );
    }
    // Learned phrases (§50) — same whole-buffer span as a custom row; the
    // `(canonical_tl, hanji, span)` dedupe below keeps the `dict.bin` / custom
    // duplicate over it (lowest `source_tier_rank` wins, a learned row has
    // the default rank), so a learned pair that the dictionary also carries
    // is listed once, from the dictionary.
    for entry in ctx.learned {
        if !ctx.tone_pin.admits_learned(&entry.canonical_tl, ctx.mode) {
            continue;
        }
        out.push(learned_entry_to_candidate(
            entry,
            (0, raw_len),
            ctx.freq_map,
            ctx.now_ms,
            ctx.context,
            coverage_kind,
        ));
    }
    dedupe_by_roman_hanji_span(&mut out, ctx.khinsiann_in_hanji, ctx.han_lo_in_word_joiner);
    // Hàn-Lô lām: every word's romanization, the user's words included; a
    // romanization-only row already listed answers its reading.
    super::han_lo::add_roman_twins(&mut out, ctx);
    sort_by_candidate_key(out, raw_len, RawCandidate::rank_facts)
}

/// The custom entries whose abbreviation face matches `query` (`tl-abbrev:tkt`
/// → 陳建中 `Tân Kiàn-tiong`, including hyphenated / leading-hyphen queries),
/// appended to the abbreviation block as [`COVERAGE_KIND_ABBREV`] synths —
/// the same predicate a dictionary row answers to (`fetch_abbrev_candidates`).
///
/// Bypasses the phonetic `ctx.tone_pin.admits_custom` walk (which would reject
/// every abbreviated entry on a hyphenated buffer like `t-k-t`) and applies
/// [`AbbrevQuery::admits_tl_reading`] instead.
///
/// Also checks `ctx.learned` alongside `ctx.abbreviated_learned`: when a
/// learned phrase's `notone` equals its `abbrev` (e.g. `a--î`), the store
/// hands it over in `learned` and omits it from `abbreviated_learned`; if the
/// phonetic `TonePin` rejects it (`a-i` vs `a--î`), the abbreviation path can
/// still admit it (and Step 4c's `retain_absent_from` drops any duplicate
/// already admitted phonetically).
pub(super) fn merge_user_abbreviations(
    out: &mut Vec<RawCandidate>,
    query: &AbbrevQuery,
    raw_len: u32,
    ctx: &ContinuousFetchCtx<'_>,
) {
    let check_reading = query.needs_reading_check();
    let admits_tps_user_reading = |roman: &str| {
        let primary = phonetics::api::custom_tps_reading(roman);
        if query.admits_tl_reading(&primary, ctx.mode) {
            return true;
        }
        phonetics::api::custom_tl_literal_tps_reading(roman).is_some_and(|literal| {
            literal != primary && query.admits_tl_reading(&literal, ctx.mode)
        })
    };
    for entry in ctx.custom {
        if !custom_abbreviation_matches(&query.fst_key, &entry.roman) {
            continue;
        }
        if check_reading {
            let admitted = if ctx.mode == phonetics::InputMode::Tps {
                admits_tps_user_reading(&entry.roman)
            } else {
                let primary = phonetics::api::custom_search_reading(&entry.roman);
                let literal = phonetics::api::tl_literal_custom_reading(&entry.roman);
                query.admits_tl_reading(&primary, ctx.mode)
                    || literal.is_some_and(|literal| query.admits_tl_reading(&literal, ctx.mode))
            };
            if !admitted {
                continue;
            }
        }
        out.push(custom_entry_to_candidate(
            entry,
            (0, raw_len),
            ctx.freq_map,
            ctx.now_ms,
            ctx.context,
            COVERAGE_KIND_ABBREV,
            ctx.mode,
        ));
    }
    for entry in ctx.abbreviated_learned.iter().chain(ctx.learned.iter()) {
        // The store re-derives its keys when the derivation changes
        // (`LearnedPhraseStore::rederive_search_keys_if_needed`), so this
        // agrees with its match; it keeps the engine the authority on the
        // face, as for a custom row.
        if !custom_abbreviation_matches(&query.fst_key, &entry.canonical_tl) {
            continue;
        }
        if check_reading {
            let admitted = if ctx.mode == phonetics::InputMode::Tps {
                admits_tps_user_reading(&entry.canonical_tl)
            } else {
                query.admits_tl_reading(&entry.canonical_tl, ctx.mode)
            };
            if !admitted {
                continue;
            }
        }
        out.push(learned_entry_to_candidate(
            entry,
            (0, raw_len),
            ctx.freq_map,
            ctx.now_ms,
            ctx.context,
            COVERAGE_KIND_ABBREV,
        ));
    }
}

/// Every custom entry `admits` and the buffer's tone pin let through, as a
/// whole-buffer [`custom_entry_to_candidate`] synth stamped `coverage_kind`.
fn push_custom_entries(
    out: &mut Vec<RawCandidate>,
    ctx: &ContinuousFetchCtx<'_>,
    raw_len: u32,
    coverage_kind: u8,
    admits: impl Fn(&str) -> bool,
) {
    for entry in ctx.custom {
        if !admits(&entry.roman) || !ctx.tone_pin.admits_custom(&entry.roman, ctx.mode) {
            continue;
        }
        out.push(custom_entry_to_candidate(
            entry,
            (0, raw_len),
            ctx.freq_map,
            ctx.now_ms,
            ctx.context,
            coverage_kind,
            ctx.mode,
        ));
    }
}

pub(super) fn record_to_candidate(
    record: DictionaryRecord,
    effective_bitmask: u16,
    consumed_span: ConsumedSpan,
    freq_map: &FrequencyMap,
    now_ms: i64,
    context: &ContextRanks,
    coverage_kind: u8,
) -> RawCandidate {
    let DictionaryRecord {
        rowid,
        bitmask: _,
        frequency,
        syllable_count,
        hanji,
        tl,
        kautian_subtag: _,
        walker_cost,
    } = record;
    // EFFECTIVE bitmask (kautian bit dropped when its subcollection is
    // disabled) drives `source_tier_rank` so a multi-source survivor ranks by
    // its other source's tier, not kautian's (DD6 ranking-weight drop).
    let bitmask = effective_bitmask;
    // Phase 9 Item 5: `roman` = `tl` alongside `display_text`. `hanji`
    // mirrors `DictionaryRecord.hanji` verbatim so the proto3 `optional`
    // field can preserve the absent-vs-empty distinction. R2 identity
    // sidechannel: `DictionaryRecord.tl` is already canonical TL, so
    // `canonical_tl` equals `roman` here BEFORE the composing-layer recase /
    // POJ-render passes rewrite `roman`. `display_text` is derived last so
    // each source string is cloned once, not twice.
    let roman = tl;
    let canonical_tl = roman.clone();
    let display_text = hanji.clone().unwrap_or_else(|| roman.clone());
    // Phase 9.3a + R5 pair-key (#7): look up the candidate's
    // user-frequency snapshot by the `(display_text, canonical_tl)`
    // identity — the same pair the platform writes to `user_frequency.db`
    // on commit (`display_text` key + `canonical_tl` reading). The
    // tolerant `get` falls back to the legacy `tl == ""` bucket on an
    // exact miss; absent entries fall through to `FrequencyData::default()`
    // (count = 0, last_used_ms = 0) → `user_weight = 0.0`, the cold-start
    // neutral path.
    // An abbreviation hit ranks by the picks made through an abbreviation
    // only: a reading's picks never lift it, nor its picks the reading.
    let lookup_key = phonetics::api::learning_hanji_key(&display_text);
    let user_weight = freq_map
        .get(lookup_key.as_ref(), &canonical_tl)
        .weight_for(coverage_kind == COVERAGE_KIND_ABBREV, now_ms);
    let context_rank = context.rank(lookup_key.as_ref(), &canonical_tl);
    let score = calculate_continuous_score(frequency, syllable_count);
    RawCandidate {
        rowid,
        consumed_span,
        syllable_count,
        display_text,
        roman,
        hanji,
        canonical_tl,
        score,
        frequency,
        walker_cost,
        bitmask,
        user_weight,
        context_rank,
        coverage_kind,
        // dict.bin FST hit — `source_tier_rank` derives the rank from
        // `bitmask`; `is_custom = false` keeps the kautian/taigitv/…
        // ordering. Only `custom_entry_to_candidate` sets `true`.
        is_custom: false,
    }
}

/// v3.5.8 Phase 9 Item 12 — synthesize a [`RawCandidate`] from a
/// platform-supplied [`CustomEntry`] (`custom_dictionary.db` row).
///
/// Shape decisions (Codex pre-impl 2026-05-15, D3 / D4):
///
/// - `consumed_span = span` — the list paths pass `(0, raw_len)`: custom
///   entries are outside the FST/syllabifier span model, so they commit
///   the whole buffer as one block (final-commit), mirroring the legacy
///   lexicon path's treatment of custom dict and Item 10 partial-prefix
///   Q15.4. With `consumed_span_end == raw_len` the downstream
///   `CandidateSortKey.tier` is `0` (full-buffer) — NO forced Tier-1
///   promotion (`docs/releases/v3.5.8/plan.md` § Phase 9: "無強制 Tier 1
///   promotion"). The walker's edge pick passes the edge's own span
///   ([`best_candidate_for_key_with_barriers`](super::best_candidate_for_key_with_barriers)).
/// - `frequency = 0` — `custom_dictionary.db` carries no
///   `dict.bin`-comparable frequency. `syllable_count` is read off the
///   canonical TL's separators, as for a learned phrase (陳建中
///   `Tân Kiàn-tiong` → 3, a Latin `iPhone` → 1): a nailed custom pick echoes
///   it back, and the commit's compound run (`composing::nailed::longest_compound_run`)
///   must not take a multi-syllable word for a single syllable. `is_custom = true`
///   gives `source_tier_rank` rank `0`, which is what governs the
///   `(canonical_tl, hanji)` dedupe winner. Its place in the list is
///   `CandidateSortKey`'s `preference_class`: after the selected words,
///   ahead of the rest of the whole-input tier (USER 2026-10-12 /
///   2026-10-16, `docs/engine/continuous-input-ranking.md`).
/// - `display_text = hanji.unwrap_or(canonical_tl_form(roman, mode))` —
///   v3.5.9 B-4 closes the bounded asymmetry the pre-B-4
///   `unwrap_or(roman)` contract documented at
///   [`crate::dedupe_by_roman_hanji_span`] callers and
///   `composing::continuous::dedupe_rendered_continuous`: a POJ-form
///   roman now folds to canonical TL so the commit +
///   `user_frequency.db` write key collides with the same word coming
///   from `dict.bin` (which writes `record.tl`, already canonical TL).
///   Identical wire contract to [`record_to_candidate`] across modes.
/// - user-frequency boost / recency are applied identically to
///   `dict.bin` candidates (custom entries can also be user-selected).
pub(super) fn custom_entry_to_candidate(
    entry: &CustomEntry,
    span: ConsumedSpan,
    freq_map: &FrequencyMap,
    now_ms: i64,
    context: &ContextRanks,
    coverage_kind: u8,
    input_mode: phonetics::InputMode,
) -> RawCandidate {
    let canonical_tl = custom_canonical_tl(&entry.roman, input_mode);
    let roman = custom_candidate_roman(&entry.roman, input_mode);
    let hanji = entry.hanji.clone();
    // v3.5.9 B-4 — `display_text` is the platform's
    // `user_frequency.db` commit key. When `hanji` is absent the
    // fallback is the roman, which may have been stored in the user's
    // native form (POJ display form on a POJ-mode entry). Folding
    // through `canonical_tl_form` keeps the freq key mode-invariant
    // so a custom entry typed in POJ and the same word coming back
    // from `dict.bin` share one frequency bucket.
    // `roman` is the display side ([`custom_candidate_roman`]); the walker
    // keys and the tone pins read `entry.roman`, not this.
    // R2 identity sidechannel: fold the user's native-form roman (POJ
    // display form on a POJ-mode entry) to canonical TL ONCE, then reuse
    // for both the hanji-absent `display_text` fallback and the
    // `(hanji, canonical-TL)` identity key. Populated for hanji-PRESENT
    // entries too (Codex pre-impl 2026-06-03 BLOCK: identity is the pair,
    // not gated on hanji). Under TPS a TL / POJ stored roman folds as TL
    // mode folds it, so a word committed from a TPS walk shares the
    // (hanji, canonical TL) identity of the same word committed under TL
    // (Core Principle 6). TPS-mode `canonical_tl_form` is identity
    // (Bopomofo, no TL) → `canonical_tl` stays Bopomofo for a Bopomofo
    // stored row; the platform treats a non-TL form as "no canonical TL"
    // only for the wire-empty case.
    let display_text = hanji.clone().unwrap_or_else(|| canonical_tl.clone());
    // R5 pair-key (#7): same `(display_text, canonical_tl)` identity as
    // `record_to_candidate`. For a hanji-absent custom/OOV entry
    // `display_text == canonical_tl`; the tolerant `get` still falls back
    // to the legacy `tl == ""` bucket on an exact miss.
    // An abbreviation hit ranks by the picks made through an abbreviation
    // only: a reading's picks never lift it, nor its picks the reading.
    let lookup_key = phonetics::api::learning_hanji_key(&display_text);
    let user_weight = freq_map
        .get(lookup_key.as_ref(), &canonical_tl)
        .weight_for(coverage_kind == COVERAGE_KIND_ABBREV, now_ms);
    let context_rank = context.rank(lookup_key.as_ref(), &canonical_tl);
    let syllable_count = tl_syllable_count(&canonical_tl);
    // `frequency = 0` (D4) → score 0; the candidate floats on
    // `user_weight` / `source_rank` / dedupe, not raw freq.
    let score = calculate_continuous_score(0, syllable_count);
    RawCandidate {
        rowid: NO_ROWID,
        consumed_span: span,
        syllable_count,
        display_text,
        roman,
        hanji,
        canonical_tl,
        score,
        frequency: 0,
        walker_cost: WALKER_COST_UNPRICED,
        // No `dict.bin` source bits; rank is forced to 0 via
        // `is_custom = true` in `CandidateSortKey::new` /
        // `dedupe_by_roman_hanji_span` (`source_tier_rank` short-circuits).
        bitmask: 0,
        user_weight,
        context_rank,
        coverage_kind,
        is_custom: true,
    }
}

/// A user row's syllables, read off its canonical TL's separators (custom and
/// learned rows carry no `dict.bin` count); at least 1, so a Latin `iPhone`
/// or an unseparated reading counts as one.
fn tl_syllable_count(canonical_tl: &str) -> u8 {
    phonetics::api::tl_syllables(canonical_tl)
        .count()
        .clamp(1, u8::MAX as usize) as u8
}

/// Learned phrases (§50) — one [`LearnedEntry`] as a candidate at `span`:
/// a `dict.bin` record the dictionary does not carry, with no frequency and
/// no source bits, so [`CandidateSortKey`](ranking::CandidateSortKey) gives it the default source rank (below
/// every dictionary source and below a manual custom row) and the
/// `(canonical_tl, hanji, span)` dedupe keeps a dictionary / custom duplicate over
/// it. `syllable_count` is read off the TL's separators for the walker's
/// single-syllable rule.
pub(super) fn learned_entry_to_candidate(
    entry: &LearnedEntry,
    span: ConsumedSpan,
    freq_map: &FrequencyMap,
    now_ms: i64,
    context: &ContextRanks,
    coverage_kind: u8,
) -> RawCandidate {
    let syllable_count = tl_syllable_count(&entry.canonical_tl);
    record_to_candidate(
        DictionaryRecord {
            rowid: NO_ROWID,
            bitmask: 0,
            frequency: 0,
            hanji: Some(entry.hanji.clone()),
            tl: entry.canonical_tl.clone(),
            syllable_count,
            kautian_subtag: 0,
            walker_cost: WALKER_COST_UNPRICED,
        },
        0,
        span,
        freq_map,
        now_ms,
        context,
        coverage_kind,
    )
}

/// v3.5.8 Phase 9 Item 12 — `(roman, hanji)` dedupe (Codex pre-impl
/// D1 + D2, 2026-05-15). **v3.5.8 S2: key extended to
/// `(roman, hanji, consumed_span)`** (Codex pre-impl S2 Q1d,
/// 2026-05-16). **2026-10-07: + `canonical_tl`** (the word identity,
/// a second pass after the raw `roman`). Runs on the merged `dict.bin` + custom candidate
/// vector BEFORE the `CandidateSortKey` sort.
///
/// - **Key**: two candidates are one when they share `(hanji,
///   consumed_span)` and EITHER the raw `roman` OR the word identity
///   `canonical_tl` (Core Principle #6) — two passes, roman first. A
///   custom roman can still differ in form (a POJ spelling in POJ mode, or NFD
///   `li` + U+0301 from an import) while `dict.bin` TL is NFC;
///   `canonical_tl` folds both onto one canonical NFC TL, so the raw bytes
///   never split one word in two (2026-10-07: `li2` listed 李 `lí` twice).
///   The roman pass is still needed: a `dict.bin` row's `canonical_tl` is
///   its TL verbatim, while a custom row's is `canonical_tl_form(roman)`,
///   which rewrites ~116 dictionary TLs (`hùi` → `huì`), so a custom row
///   byte-equal to such a TL would otherwise list twice. The `(reading,
///   hanji)` pair (D1) keeps reading variants of the same hanji distinct;
///   adding `consumed_span` keeps the **same word at different spans**
///   distinct — once the whole-sentence walker / path-step candidates
///   exist (S2) the same word legitimately recurs at different spans and
///   must NOT be collapsed (which the pre-S2 pair-only key would wrongly
///   do). The Item-12 custom-vs-`dict.bin` collapse is
///   preserved: both the custom synth and its `dict.bin` duplicate
///   are emitted at the **same** full-buffer span `(0, raw_len)`
///   (see the `custom_entry_to_candidate` call sites above), so the
///   span-augmented key still collides and custom still wins by
///   source rank.
/// - **Winner** (D2): the survivor with the lowest
///   `source_tier_rank(bitmask, is_custom)` (custom = rank 0 beats
///   every `dict.bin` tier ≥ 1). On a rank tie the earlier-inserted
///   candidate wins (deterministic; `dict.bin` hits are inserted
///   before custom, so a `dict.bin`-vs-`dict.bin` tie — which
///   `merge_csv.py` already precludes in production — keeps the first
///   FST hit). The winner inherits the colliding group's best
///   `user_weight` and `context_rank` so twins with separate Han-Lo
///   learning keys keep learned frequency and continuation boosts.
/// - Survivor **insertion order is preserved** so the downstream
///   `CandidateSortKey.stable_idx` stays deterministic.
pub(super) fn dedupe_by_roman_hanji_span(
    out: &mut Vec<RawCandidate>,
    khinsiann_in_hanji: bool,
    han_lo_in_word_joiner: Option<&str>,
) {
    dedupe_by_reading(out, khinsiann_in_hanji, han_lo_in_word_joiner, |c| {
        c.roman.as_str()
    });
    // Only a custom row's `canonical_tl` can differ from its roman here
    // (dictionary and learned rows carry their TL as both), so without one
    // the identity pass cannot drop anything.
    if out.iter().any(|c| c.is_custom) {
        dedupe_by_reading(out, khinsiann_in_hanji, han_lo_in_word_joiner, |c| {
            c.canonical_tl.as_str()
        });
    }
}

fn collision_hanji<'a>(
    c: &'a RawCandidate,
    khinsiann_in_hanji: bool,
    han_lo_in_word_joiner: Option<&str>,
) -> Option<std::borrow::Cow<'a, str>> {
    c.hanji.as_deref().map(|h| {
        phonetics::api::render_hanji_display(
            h,
            &c.canonical_tl,
            phonetics::api::HanjiDisplayOptions {
                khinsiann: khinsiann_in_hanji,
                poj_roman: false,
                han_lo_in_word_joiner,
            },
        )
    })
}

fn best_weight(a: f64, b: f64) -> f64 {
    if b.is_finite() && (!a.is_finite() || b > a) {
        b
    } else {
        a
    }
}

/// One pass of [`dedupe_by_roman_hanji_span`]: collapse candidates equal on
/// `(reading(c), displayed_hanji, consumed_span)`, lowest source rank surviving
/// while inheriting the colliding group's best `user_weight` and `context_rank`.
fn dedupe_by_reading(
    out: &mut Vec<RawCandidate>,
    khinsiann_in_hanji: bool,
    han_lo_in_word_joiner: Option<&str>,
    reading: fn(&RawCandidate) -> &str,
) {
    use std::borrow::Cow;
    use std::collections::{HashMap, HashSet};
    type DedupeKey<'a> = (&'a str, Option<Cow<'a, str>>, ConsumedSpan);
    struct GroupWinner {
        rank: u8,
        idx: usize,
        best_user_weight: f64,
        best_context_rank: u8,
    }
    // key (borrowed from `out` when no display transform runs) → winning group state.
    let mut best: HashMap<DedupeKey<'_>, GroupWinner> = HashMap::with_capacity(out.len());
    for (i, c) in out.iter().enumerate() {
        let rank = source_tier_rank(c.bitmask, c.is_custom);
        let key = (
            reading(c),
            collision_hanji(c, khinsiann_in_hanji, han_lo_in_word_joiner),
            c.consumed_span,
        );
        // Strictly lower rank replaces; equal rank keeps the earlier index
        // (no replace) → deterministic tie-break. Best weight/context rank
        // always merges across the colliding group.
        best.entry(key)
            .and_modify(|slot| {
                if rank < slot.rank {
                    slot.rank = rank;
                    slot.idx = i;
                }
                slot.best_user_weight = best_weight(slot.best_user_weight, c.user_weight);
                slot.best_context_rank = slot.best_context_rank.min(c.context_rank);
            })
            .or_insert(GroupWinner {
                rank,
                idx: i,
                best_user_weight: c.user_weight,
                best_context_rank: c.context_rank,
            });
    }
    if best.len() == out.len() {
        return; // no duplicates — common production path, skip rebuild.
    }
    let updates: Vec<(usize, f64, u8)> = best
        .into_values()
        .map(|w| (w.idx, w.best_user_weight, w.best_context_rank))
        .collect();
    let mut winners: HashSet<usize> = HashSet::with_capacity(updates.len());
    for (idx, weight, context_rank) in updates {
        out[idx].user_weight = weight;
        out[idx].context_rank = context_rank;
        winners.insert(idx);
    }
    let mut idx = 0usize;
    out.retain(|_| {
        let keep = winners.contains(&idx);
        idx += 1;
        keep
    });
}

/// The canonical TL a custom entry's stored `roman` takes under
/// `input_mode` — the TL half of its `(hanji, canonical TL)` identity, read
/// in [`phonetics::api::stored_roman_mode`].
fn custom_canonical_tl(roman: &str, input_mode: phonetics::InputMode) -> String {
    let mode = phonetics::api::stored_roman_mode(roman, input_mode);
    if mode != phonetics::InputMode::Tps && phonetics::api::contains_tps(roman) {
        let tl = phonetics::api::custom_search_reading(roman);
        return phonetics::api::canonical_tl_form(&tl, phonetics::InputMode::Tl);
    }
    phonetics::api::canonical_tl_form(roman, mode)
}

/// A custom entry's `roman` in the spelling a dictionary row carries, so the
/// recase, the sentence join and the POJ render treat both alike: TL in TL and
/// TPS mode, whichever spelling was saved. POJ mode keeps a Latin spelling as
/// saved (the POJ render reads it), TPS keeps Bopomofo, English keeps all.
/// A spelling already in TL stays byte for byte: the dictionary's own `hùi`
/// would come back as `huì` and list beside the row it was copied from.
fn custom_candidate_roman(roman: &str, input_mode: phonetics::InputMode) -> String {
    use phonetics::InputMode;
    let is_bopomofo = phonetics::api::contains_tps(roman);
    let is_tl_with_marks = || {
        phonetics::api::tl_literal_custom_reading(roman).is_some()
            && !roman.bytes().any(|byte| byte.is_ascii_digit())
    };
    let converts = match input_mode {
        InputMode::Tl | InputMode::Sh => !is_tl_with_marks(),
        InputMode::Poj => is_bopomofo,
        InputMode::Tps => !is_bopomofo && !is_tl_with_marks(),
        InputMode::English => false,
    };
    if converts {
        phonetics::api::custom_display_roman(roman, InputMode::Tl, false)
    } else {
        roman.to_owned()
    }
}

impl CustomEntry {
    /// The word this entry commits and counts as under `input_mode`: its
    /// Hanji, or its canonical TL when it has none.
    pub fn word(&self, input_mode: phonetics::InputMode) -> String {
        self.hanji
            .clone()
            .unwrap_or_else(|| custom_canonical_tl(&self.roman, input_mode))
    }
}

#[cfg(test)]
mod record_to_candidate_carrier_tests {
    //! v3.5.8 Phase 9 Item 5 — `record_to_candidate` populates the
    //! `roman` + `hanji` sidechannels alongside `display_text` so the
    //! proto3 wire carries both for dual-line UI render. These tests
    //! pin the field-population rule for Hanji, roman-only and mixed-script
    //! records.
    use super::*;
    use crate::continuous::COVERAGE_KIND_FULL;

    fn record(tl: &str, hanji: Option<&str>) -> DictionaryRecord {
        DictionaryRecord {
            rowid: 1,
            bitmask: 0,
            frequency: 0,
            syllable_count: 1,
            kautian_subtag: 0,
            walker_cost: 0,
            hanji: hanji.map(str::to_owned),
            tl: tl.to_owned(),
        }
    }

    #[test]
    fn hant_record_emits_roman_and_some_hanji() {
        let cand = record_to_candidate(
            record("tâi-uân", Some("臺灣")),
            0,
            (0, 7),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
        );
        assert_eq!(cand.roman, "tâi-uân");
        assert_eq!(cand.hanji.as_deref(), Some("臺灣"));
        assert_eq!(cand.display_text, "臺灣");
        // R2: identity sidechannel = canonical TL even though display_text
        // is the hanji. This is what the platform round-trips into the
        // NextWord association as `next_tl`/`prev_tl`.
        assert_eq!(cand.canonical_tl, "tâi-uân");
    }

    #[test]
    fn tailo_record_emits_roman_and_none_hanji() {
        // `hanji = None` → TAILO path; `display_text` falls back to TL,
        // `roman` stays equal to TL, `hanji` is wire-absent
        // (proto3 `optional` distinguishes None from Some("")).
        let cand = record_to_candidate(
            record("tāi", None),
            0,
            (0, 3),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
        );
        assert_eq!(cand.roman, "tāi");
        assert_eq!(cand.hanji, None);
        assert_eq!(cand.display_text, "tāi");
    }

    #[test]
    fn mixed_record_emits_roman_and_hanji_with_latin() {
        // MIXED = hanji string contains Latin letters after NFKD.
        // `display_text` keeps the MIXED hanji string verbatim;
        // `roman` still equals the pure TL romanization.
        let cand = record_to_candidate(
            record("hip-siòng", Some("hip相")),
            0,
            (0, 9),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
        );
        assert_eq!(cand.roman, "hip-siòng");
        assert_eq!(cand.hanji.as_deref(), Some("hip相"));
        assert_eq!(cand.display_text, "hip相");
    }
}

#[cfg(test)]
mod item12_custom_dedupe_tests {
    //! v3.5.8 Phase 9 Item 12 — `custom_dictionary.db` synthesis +
    //! `(canonical_tl, hanji)` dedupe. Pins Codex pre-impl decisions D1
    //! (dual `(canonical_tl, hanji)` key — the word identity since 2026-10-07), D2 (lowest `source_tier_rank`
    //! winner, rank-tie → earlier insertion), D3 (full-buffer span),
    //! D4 (`frequency = 0`, `syllable_count` from the TL, `is_custom` drives
    //! rank 0). Spec: `docs/engine/continuous-commit-and-display.md`
    //! §10.10.
    use super::*;
    use crate::continuous::{COVERAGE_KIND_FULL, COVERAGE_KIND_PARTIAL_PREFIX};
    use ranking::{CandidateSortKey, CONTEXT_RANK_NONE};

    /// Minimal non-custom `dict.bin`-shaped candidate. `bitmask` picks
    /// the source rank; all sort-noise dims are neutralized so a test
    /// isolates the dedupe / source-rank axis.
    fn dict_cand(roman: &str, hanji: Option<&str>, bitmask: u16) -> RawCandidate {
        RawCandidate {
            rowid: NO_ROWID,
            consumed_span: (0, 6),
            syllable_count: 1,
            display_text: hanji.unwrap_or(roman).to_owned(),
            roman: roman.to_owned(),
            hanji: hanji.map(str::to_owned),
            canonical_tl: roman.to_owned(),
            score: 1.0,
            frequency: 100,
            walker_cost: WALKER_COST_UNPRICED,
            bitmask,
            user_weight: 0.0,
            context_rank: CONTEXT_RANK_NONE,
            coverage_kind: COVERAGE_KIND_FULL,
            is_custom: false,
        }
    }

    #[test]
    fn custom_entry_to_candidate_hant_shape() {
        // D3 + D4: full-buffer span, freq 0, syll from the TL, is_custom true,
        // coverage_kind passed through, display = hanji.
        // `input_mode = Tl` for hanji-present cases — canonicalize
        // path doesn't execute (hanji is always preferred).
        let c = custom_entry_to_candidate(
            &CustomEntry {
                roman: "tâi-gí".to_owned(),
                hanji: Some("台語".to_owned()),
            },
            (0, 9),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Tl,
        );
        assert!(c.is_custom);
        assert_eq!(c.consumed_span, (0, 9));
        assert_eq!(c.frequency, 0);
        assert_eq!(c.syllable_count, 2);
        assert_eq!(c.roman, "tâi-gí");
        assert_eq!(c.hanji.as_deref(), Some("台語"));
        assert_eq!(c.display_text, "台語");
        // R2 (Codex BLOCK): identity sidechannel populated for
        // hanji-PRESENT custom entries too — `(hanji, canonical-TL)` is
        // the word identity, NOT gated on hanji absence.
        assert_eq!(c.canonical_tl, "tâi-gí");
        assert_eq!(c.coverage_kind, COVERAGE_KIND_FULL);
    }

    #[test]
    fn custom_entry_to_candidate_tailo_when_no_hanji() {
        // hanji None → display falls back to `canonical_tl_form(roman,
        // mode)`. Fixture uses canonical-TL `guá` so the fold is
        // observably identity (TL form is idempotent through the
        // rewrite chain). Mode TAILO; partial-prefix coverage
        // honored (D6).
        let c = custom_entry_to_candidate(
            &CustomEntry {
                roman: "gu\u{00e1}".to_owned(),
                hanji: None,
            },
            (0, 3),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_PARTIAL_PREFIX,
            phonetics::InputMode::Tl,
        );
        assert_eq!(c.display_text, "gu\u{00e1}");
        assert_eq!(c.hanji, None);
        assert_eq!(c.coverage_kind, COVERAGE_KIND_PARTIAL_PREFIX);
        assert!(c.is_custom);
    }

    #[test]
    fn custom_entry_to_candidate_poj_form_in_tl_mode_folds_canonical_tl() {
        // PR #310 r3278520895 (Codex bot P2): a POJ-form custom entry
        // (`góa`, hanji absent) loaded while the active input mode
        // is `Tl` must still fold to canonical TL `guá` for the
        // `display_text` commit key — otherwise the same word coming
        // through `dict.bin` (writing `record.tl = "guá"`) keys into
        // a different `user_frequency.db` bucket and learning splits
        // cross-mode.
        let c = custom_entry_to_candidate(
            &CustomEntry {
                roman: "g\u{00f3}a".to_owned(), // POJ display form
                hanji: None,
            },
            (0, 3),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Tl,
        );
        assert_eq!(c.roman, "gu\u{00e1}", "roman shows the TL spelling");
        assert_eq!(
            c.display_text, "gu\u{00e1}",
            "display_text must fold to canonical TL even in Tl mode"
        );
        // R2: identity sidechannel folds the raw POJ-form roman to
        // canonical TL — NOT the raw `góa`. This is the TL the NextWord
        // association learns, matching a dict.bin commit's `record.tl`.
        assert_eq!(c.canonical_tl, "gu\u{00e1}");
    }

    #[test]
    fn custom_entry_to_candidate_poj_form_roman_folds_to_canonical_tl_display() {
        // v3.5.9 B-4 (Codex pre-impl BLOCK #1 corrected to α''): a
        // hanji-absent custom entry stored in POJ display form
        // (`góa`, the POJ ASCII used in custom_dictionary.db when the
        // user typed in POJ mode) must surface a TL canonical
        // `display_text` so the `user_frequency.db` commit key
        // collides with the TL-mode equivalent. `roman` itself is left
        // raw — see `composing::shadow::custom_toneless_key`, which
        // needs the POJ-form roman to match POJ lattice keys.
        let c = custom_entry_to_candidate(
            &CustomEntry {
                roman: "g\u{00f3}a".to_owned(), // POJ `góa` (TL would be `guá`)
                hanji: None,
            },
            (0, 3),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Poj,
        );
        assert_eq!(c.roman, "g\u{00f3}a", "roman must stay raw POJ form");
        assert_eq!(
            c.display_text, "gu\u{00e1}",
            "display_text must be canonical TL `guá` for cross-mode freq-key collision"
        );
        assert_eq!(c.hanji, None);
    }

    #[test]
    fn custom_entry_to_candidate_bopomofo_stored_folds_canonical_tl_across_all_tones() {
        let cases: &[(&str, &str, &str)] = &[
            // ㄘㆮˋ → TL tsháinn (tshainn2) / POJ chháiⁿ (chhainn2)
            ("ㄘㆮˋ", "tsháinn", "chháiⁿ"),
            // ˪ (tone 3) and ˫ (tone 7)
            ("ㄘㆮ˪", "tshàinn", "chhàiⁿ"),
            ("ㄘㆮ˫", "tshāinn", "chhāiⁿ"),
            // Entering-tone codas (-p ㆴ / -t ㆵ / -k ㆻ / -h ㆷ, typed via ㄅ/ㄉ/ㄍ/ㄏ keys)
            ("ㄘㄚㆴ", "tshap", "chhap"),
            ("ㄘㄚㆵ", "tshat", "chhat"),
            ("ㄘㄚㆻ", "tshak", "chhak"),
            ("ㄘㄚㆷ", "tshah", "chhah"),
            // Entering-tone codas + ˙ (U+02D9 / U+0307) in tone 8
            ("ㄘㄚㆴ˙", "tsha̍p", "chha̍p"),
            ("ㄘㄚㆴ\u{0307}", "tsha̍p", "chha̍p"),
            ("ㄘㄚㆵ˙", "tsha̍t", "chha̍t"),
            ("ㄘㄚㆵ\u{0307}", "tsha̍t", "chha̍t"),
            ("ㄘㄚㆻ˙", "tsha̍k", "chha̍k"),
            ("ㄘㄚㆻ\u{0307}", "tsha̍k", "chha̍k"),
            ("ㄘㄚㆷ˙", "tsha̍h", "chha̍h"),
            ("ㄘㄚㆷ\u{0307}", "tsha̍h", "chha̍h"),
        ];
        for &(tps_roman, expected_tl, expected_poj) in cases {
            for mode in [phonetics::InputMode::Tl, phonetics::InputMode::Poj] {
                let c = custom_entry_to_candidate(
                    &CustomEntry {
                        roman: tps_roman.to_owned(),
                        hanji: None,
                    },
                    (0, 7),
                    &FrequencyMap::new(),
                    0,
                    ContextRanks::empty(),
                    COVERAGE_KIND_FULL,
                    mode,
                );
                assert_eq!(
                    c.canonical_tl, expected_tl,
                    "canonical_tl for {tps_roman} in {mode:?}"
                );
                assert_eq!(
                    c.display_text, expected_tl,
                    "display_text for {tps_roman} in {mode:?}"
                );
                assert_eq!(c.roman, expected_tl, "roman for {tps_roman} in {mode:?}");
                assert_eq!(
                    phonetics::api::tl_display_to_poj_display(&c.roman),
                    expected_poj,
                    "POJ display render for {tps_roman}"
                );
            }
        }

        // Dedupe + user_frequency alignment with a dict.bin `tsháinn` row.
        let mut freq_map = FrequencyMap::new();
        freq_map.insert(
            "彩".to_owned(),
            "tsháinn".to_owned(),
            ranking::FrequencyData {
                count: 5,
                last_used_ms: 1_000,
                ..Default::default()
            },
        );
        let mut dict = dict_cand("tsháinn", Some("彩"), 1 << 0);
        dict.consumed_span = (0, 8);
        let custom = custom_entry_to_candidate(
            &CustomEntry {
                roman: "ㄘㆮˋ".to_owned(),
                hanji: Some("彩".to_owned()),
            },
            (0, 8),
            &freq_map,
            2_000,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Poj,
        );
        assert!(
            custom.user_weight > 0.0,
            "TPS-stored custom row must hit `(hanji, canonical_tl)` frequency bucket"
        );
        let mut out = vec![dict, custom];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(
            out.len(),
            1,
            "TPS-stored custom row must dedupe against TL dict row"
        );
        assert!(out[0].is_custom);
    }

    #[test]
    fn dedupe_custom_wins_over_dict_collision() {
        // D2: same `(canonical_tl, hanji)` from a high-freq `dict.bin` entry
        // (kautian, rank 1) and a custom entry (rank 0). The custom
        // survivor wins regardless of the dict entry's higher freq /
        // earlier insertion.
        let mut out = vec![
            dict_cand("tâi-gí", Some("台語"), 1 << 0), // kautian, rank 1
            custom_entry_to_candidate(
                &CustomEntry {
                    roman: "tâi-gí".to_owned(),
                    hanji: Some("台語".to_owned()),
                },
                (0, 6),
                &FrequencyMap::new(),
                0,
                ContextRanks::empty(),
                COVERAGE_KIND_FULL,
                phonetics::InputMode::Tl,
            ),
        ];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(out.len(), 1, "collision must collapse to one");
        assert!(out[0].is_custom, "custom (rank 0) must win the collision");
    }

    fn custom_cand(roman: &str, hanji: Option<&str>) -> RawCandidate {
        custom_entry_to_candidate(
            &CustomEntry {
                roman: roman.to_owned(),
                hanji: hanji.map(str::to_owned),
            },
            (0, 6),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Tl,
        )
    }

    #[test]
    fn dedupe_collapses_a_decomposed_custom_roman_by_identity() {
        // 2026-10-07: an imported custom roman in NFD (`li` + U+0301) is
        // the dictionary's NFC `lí`; only `canonical_tl` sees it.
        let mut out = vec![
            dict_cand("l\u{ed}", Some("李"), 1 << 0),
            custom_cand("li\u{301}", Some("李")),
        ];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(out.len(), 1);
        assert!(out[0].is_custom);
    }

    #[test]
    fn dedupe_collapses_a_byte_equal_custom_roman_whose_identity_is_rewritten() {
        // `canonical_tl_form` moves the tone mark of a few dictionary TLs
        // (`hùi` → `huì`) while a dict row keeps its TL verbatim as
        // `canonical_tl`, so a custom row copied byte for byte from the
        // dictionary meets it only on the raw roman.
        let custom = custom_cand("hùi", Some("卉"));
        assert_ne!(custom.canonical_tl, "hùi", "fixture precondition");
        let mut out = vec![dict_cand("hùi", Some("卉"), 1 << 0), custom];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(out.len(), 1);
        assert!(out[0].is_custom);
    }

    #[test]
    fn dedupe_collapses_a_hanji_less_custom_word_with_the_shipped_one() {
        // 2026-11-07: the custom store empties a Hanji column repeating the
        // roman (`lán,lán` → `lán,`), so the custom word meets the shipped
        // hanzi-less `lán` on `(canonical_tl, None)`.
        let mut out = vec![dict_cand("lán", None, 1 << 0), custom_cand("lán", None)];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(out.len(), 1);
        assert!(out[0].is_custom);
    }

    #[test]
    fn dedupe_keeps_a_custom_latin_form_beside_the_shipped_hanji_less_word() {
        // 2026-11-09: a Latin Hanji other than the roman (`lán,Lán`) is the
        // user's chosen written form and is stored, so it stays a second
        // candidate — the accepted cost of keeping `KTV` / `Tâi-lâm`.
        let mut out = vec![
            dict_cand("lán", None, 1 << 0),
            custom_cand("lán", Some("Lán")),
        ];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn dedupe_dual_key_preserves_roman_variants() {
        // D1: same hanji, different reading → distinct `(canonical_tl, hanji)`
        // keys, both survive (single `display_text` key would wrongly
        // collapse them).
        let mut out = vec![
            dict_cand("tâi-gí", Some("台語"), 1 << 0),
            dict_cand("tâi-gír", Some("台語"), 1 << 0),
        ];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(
            out.len(),
            2,
            "roman variants of same hanji must both survive"
        );
    }

    #[test]
    fn dedupe_rank_tie_keeps_earlier_insertion_and_order() {
        // D2 tie-break: two same-rank non-custom collisions keep the
        // earlier-inserted one; unrelated entries keep insertion order
        // so the downstream `CandidateSortKey.stable_idx` stays deterministic.
        let mut first = dict_cand("a", Some("甲"), 1 << 0);
        first.frequency = 10; // earlier insertion, lower freq
        let mut second = dict_cand("a", Some("甲"), 1 << 0);
        second.frequency = 999; // later insertion, higher freq — must lose
        let other = dict_cand("b", Some("乙"), 1 << 0);
        let mut out = vec![first, other.clone(), second];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].frequency, 10, "rank tie keeps earlier insertion");
        assert_eq!(out[1].roman, "b", "non-duplicate keeps its position");
    }

    #[test]
    fn dedupe_noop_when_no_duplicates() {
        let mut out = vec![
            dict_cand("a", Some("甲"), 1 << 0),
            dict_cand("b", Some("乙"), 1 << 0),
        ];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn dedupe_span_aware_keeps_same_word_at_different_spans() {
        // v3.5.8 S2 (Codex pre-impl Q1d): the same `(canonical_tl, hanji)` at
        // DIFFERENT `consumed_span`s must both survive — once the
        // whole-sentence walker / path-step candidates exist the same
        // word legitimately recurs at different spans. The pre-S2
        // pair-only key would have wrongly collapsed these.
        let mut a = dict_cand("tâi", Some("台"), 1 << 0);
        a.consumed_span = (0, 3);
        let mut b = dict_cand("tâi", Some("台"), 1 << 0);
        b.consumed_span = (6, 9);
        let mut out = vec![a, b];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(
            out.len(),
            2,
            "same (roman,hanji) at different spans must both survive"
        );
    }

    #[test]
    fn dedupe_span_aware_still_collapses_custom_vs_dict_at_full_buffer() {
        // Regression guard for Codex Q1d: the Item-12 custom-vs-`dict.bin`
        // collapse must NOT regress under the span-augmented key. Both
        // are emitted at the SAME full-buffer span `(0, raw_len)` in
        // production (`fetch_candidates_for_keys_with_barriers`), so the triple key
        // still collides and custom (rank 0) still wins.
        let mut dict = dict_cand("tâi-gí", Some("台語"), 1 << 0);
        dict.consumed_span = (0, 6);
        let custom = custom_entry_to_candidate(
            &CustomEntry {
                roman: "tâi-gí".to_owned(),
                hanji: Some("台語".to_owned()),
            },
            (0, 6),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Tl,
        );
        let mut out = vec![dict, custom];
        dedupe_by_roman_hanji_span(&mut out, false, None);
        assert_eq!(out.len(), 1, "same-span custom/dict collision collapses");
        assert!(out[0].is_custom, "custom (rank 0) still wins the collision");
    }

    #[test]
    fn custom_khinsiann_collides_with_builtin_only_when_khinsiann_in_hanji_enabled() {
        let mut dict = dict_cand("ē-kì--tit", Some("會記得"), 1 << 0);
        dict.consumed_span = (0, 6);
        let custom = custom_entry_to_candidate(
            &CustomEntry {
                roman: "ē-kì--tit".to_owned(),
                hanji: Some("會記--得".to_owned()),
            },
            (0, 6),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Tl,
        );

        let mut on = vec![dict.clone(), custom.clone()];
        dedupe_by_roman_hanji_span(&mut on, true, None);
        assert_eq!(on.len(), 1, "same displayed 會記--得 merges into 1 cell");
        assert!(on[0].is_custom, "custom (rank 0) wins collision");

        let mut off = vec![dict, custom];
        dedupe_by_roman_hanji_span(&mut off, false, None);
        assert_eq!(
            off.len(),
            2,
            "when khinsiann_in_hanji is off, custom 會記--得 stays separate from builtin 會記得"
        );
    }

    #[test]
    fn custom_han_lo_in_word_collides_with_builtin_only_when_joiner_matches() {
        let mut dict = dict_cand("siánn-mih", Some("啥mih"), 1 << 0);
        dict.consumed_span = (0, 8);
        let custom_cand = |hanji: &str| {
            custom_entry_to_candidate(
                &CustomEntry {
                    roman: "siánn-mih".to_owned(),
                    hanji: Some(hanji.to_owned()),
                },
                (0, 8),
                &FrequencyMap::new(),
                0,
                ContextRanks::empty(),
                COVERAGE_KIND_FULL,
                phonetics::InputMode::Tl,
            )
        };

        let hyphen = custom_cand("啥-mih");
        let mut match_hyphen = vec![dict.clone(), hyphen.clone()];
        dedupe_by_roman_hanji_span(&mut match_hyphen, false, Some("-"));
        assert_eq!(match_hyphen.len(), 1, "same displayed 啥-mih merges");
        assert!(match_hyphen[0].is_custom, "custom (rank 0) wins collision");

        for joiner in [Some(" "), None] {
            let mut separate = vec![dict.clone(), hyphen.clone()];
            dedupe_by_roman_hanji_span(&mut separate, false, joiner);
            assert_eq!(
                separate.len(),
                2,
                "custom 啥-mih stays separate under joiner {joiner:?}"
            );
        }

        let spaced = custom_cand("啥 mih");
        let mut match_space = vec![dict.clone(), spaced.clone()];
        dedupe_by_roman_hanji_span(&mut match_space, false, Some(" "));
        assert_eq!(match_space.len(), 1, "same displayed 啥 mih merges");
        assert!(match_space[0].is_custom, "custom (rank 0) wins collision");

        for joiner in [Some("-"), None] {
            let mut separate = vec![dict.clone(), spaced.clone()];
            dedupe_by_roman_hanji_span(&mut separate, false, joiner);
            assert_eq!(
                separate.len(),
                2,
                "custom 啥 mih stays separate under joiner {joiner:?}"
            );
        }
    }

    #[test]
    fn dedupe_collision_inherits_best_user_weight_and_context_rank() {
        use ranking::{CONTEXT_RANK_BUNDLED, CONTEXT_RANK_NONE, CONTEXT_RANK_USER};

        let mut builtin = dict_cand("siánn-mih", Some("啥mih"), 1 << 0);
        builtin.consumed_span = (0, 8);
        builtin.user_weight = 50.0;
        builtin.context_rank = CONTEXT_RANK_USER;
        let mut custom = custom_entry_to_candidate(
            &CustomEntry {
                roman: "siánn-mih".to_owned(),
                hanji: Some("啥-mih".to_owned()),
            },
            (0, 8),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Tl,
        );
        custom.user_weight = 0.0;
        custom.context_rank = CONTEXT_RANK_NONE;
        let mut custom_wins = vec![builtin, custom];
        dedupe_by_roman_hanji_span(&mut custom_wins, false, Some("-"));
        assert_eq!(custom_wins.len(), 1);
        assert!(custom_wins[0].is_custom);
        assert_eq!(custom_wins[0].user_weight, 50.0);
        assert_eq!(custom_wins[0].context_rank, CONTEXT_RANK_USER);

        let mut builtin_unweighted = dict_cand("siánn-mih", Some("啥mih"), 1 << 0);
        builtin_unweighted.consumed_span = (0, 8);
        builtin_unweighted.user_weight = 0.0;
        builtin_unweighted.context_rank = CONTEXT_RANK_NONE;
        let mut learned = dict_cand("siánn-mih", Some("啥-mih"), 0);
        learned.consumed_span = (0, 8);
        learned.user_weight = 30.0;
        learned.context_rank = CONTEXT_RANK_BUNDLED;
        let mut builtin_wins = vec![builtin_unweighted, learned];
        dedupe_by_roman_hanji_span(&mut builtin_wins, false, Some("-"));
        assert_eq!(builtin_wins.len(), 1);
        assert!(!builtin_wins[0].is_custom);
        assert_eq!(builtin_wins[0].hanji.as_deref(), Some("啥mih"));
        assert_eq!(builtin_wins[0].user_weight, 30.0);
        assert_eq!(builtin_wins[0].context_rank, CONTEXT_RANK_BUNDLED);

        let mut builtin_low = dict_cand("siánn-mih", Some("啥mih"), 1 << 0);
        builtin_low.consumed_span = (0, 8);
        builtin_low.user_weight = 10.0;
        builtin_low.context_rank = CONTEXT_RANK_BUNDLED;
        let mut custom_high = custom_entry_to_candidate(
            &CustomEntry {
                roman: "siánn-mih".to_owned(),
                hanji: Some("啥-mih".to_owned()),
            },
            (0, 8),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Tl,
        );
        custom_high.user_weight = 80.0;
        custom_high.context_rank = CONTEXT_RANK_USER;
        let mut custom_keeps_own = vec![builtin_low, custom_high];
        dedupe_by_roman_hanji_span(&mut custom_keeps_own, false, Some("-"));
        assert_eq!(custom_keeps_own.len(), 1);
        assert!(custom_keeps_own[0].is_custom);
        assert_eq!(custom_keeps_own[0].user_weight, 80.0);
        assert_eq!(custom_keeps_own[0].context_rank, CONTEXT_RANK_USER);
    }

    #[test]
    fn is_custom_forces_source_rank_zero_in_sortkey() {
        // The `is_custom` axis must reach `CandidateSortKey` via
        // `source_tier_rank(bitmask, is_custom)` — a custom candidate
        // (no source bits) sorts ahead of a default-source dict
        // candidate when every prior dim is equal.
        let custom = custom_entry_to_candidate(
            &CustomEntry {
                roman: "x".to_owned(),
                hanji: Some("某".to_owned()),
            },
            (0, 3),
            &FrequencyMap::new(),
            0,
            ContextRanks::empty(),
            COVERAGE_KIND_FULL,
            phonetics::InputMode::Tl,
        );
        // Default-source dict candidate: same span (tier 0), same
        // score/freq/recency so only `source_rank` differs.
        let mut dict = dict_cand("y", Some("乙"), 0); // no known source bit → rank 5
        dict.consumed_span = (0, 3);
        dict.frequency = 0;
        dict.score = custom.score;
        let k_custom = CandidateSortKey::new(&custom.rank_facts(), 3, 0);
        let k_dict = CandidateSortKey::new(&dict.rank_facts(), 3, 1);
        assert!(
            k_custom < k_dict,
            "is_custom → source_rank 0 must outrank default source rank"
        );
    }
}
