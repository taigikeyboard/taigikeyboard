//! Continuous candidate ordering: the thirteen-field [`CandidateSortKey`] the
//! candidate list and the walker's edge pick share, the [`CandidateRankFacts`]
//! it reads, and its NaN-safe score wrapper.

use std::cell::Cell;
use std::cmp::{Ordering, Reverse};

use crate::{source_tier_rank, CONTEXT_RANK_NONE};

/// The thirteen comparison fields, in the order [`CandidateSortKey`] uses when
/// [`set_dev_sort_order`] has not been called. Names are what
/// [`CandidateSortKey::deciding_field`] returns.
const SORT_FIELDS: [&str; 13] = [
    "tier",
    "preference_class",
    "coverage_kind",
    "user_weight",
    "abbreviation",
    "space_tone",
    "context_rank",
    "walker_cost",
    "score",
    "frequency",
    "coverage",
    "source_rank",
    "stable_idx",
];

thread_local! {
    /// Field indices in comparison order. The default is `0..13`, which is
    /// [`SORT_FIELDS`]. Each thread keeps its own copy, so a web test does
    /// not change a desktop engine running in another thread.
    static DEV_SORT_ORDER: Cell<[u8; 13]> = const { Cell::new([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]) };
}

/// Install a comparison order for this thread. `fields` is a permutation of
/// `SORT_FIELDS`. Returns `false` and keeps the current order when it is
/// not. Official input methods never call this.
pub fn set_dev_sort_order(fields: &[&str]) -> bool {
    let Some(order) = order_from_names(fields) else {
        return false;
    };
    DEV_SORT_ORDER.with(|cell| cell.set(order));
    true
}

/// Restore this thread to `SORT_FIELDS`.
pub fn reset_dev_sort_order() {
    DEV_SORT_ORDER.with(|cell| cell.set([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]));
}

fn order_from_names(fields: &[&str]) -> Option<[u8; 13]> {
    if fields.len() != SORT_FIELDS.len() {
        return None;
    }
    let mut order = [0u8; 13];
    let mut seen = [false; 13];
    for (place, name) in fields.iter().enumerate() {
        let dim = SORT_FIELDS.iter().position(|field| field == name)?;
        if seen[dim] {
            return None;
        }
        seen[dim] = true;
        order[place] = u8::try_from(dim).unwrap_or(0);
    }
    Some(order)
}

fn active_order() -> [u8; 13] {
    DEV_SORT_ORDER.with(|cell| cell.get())
}

/// [`CandidateRankFacts::coverage_kind`] of a full-syllable hit: the typed
/// span is the record's whole toneless reading.
pub const COVERAGE_KIND_FULL: u8 = 0;

/// [`CandidateRankFacts::coverage_kind`] of a partial-prefix hit: the typed
/// span is a strict prefix of the record's reading. Ranks below
/// [`COVERAGE_KIND_FULL`] within a tier; a whole-input extension still leads
/// a front-segment full syllable (`docs/engine/continuous-input-ranking.md`).
pub const COVERAGE_KIND_PARTIAL_PREFIX: u8 = 1;

/// [`CandidateRankFacts::coverage_kind`] of a whole-buffer abbreviation hit:
/// the typed buffer (`ss`, `tk`, `thng`, `ㄙㄒ`) equals the record's
/// per-syllable-initial face. The `abbreviation` field, compared right after
/// `user_weight`, ranks it below every reading of its preference class and
/// selection weight: an acronym-shaped buffer that is also a valid syllable
/// or onset (`thng`, `ts`, `kh`) is a reading at least as often as it is an
/// abbreviation, so a never-picked dictionary abbreviation trails the
/// never-picked readings. librime likewise penalises a user phrase reached
/// through an abbreviation
/// (`references/librime/src/rime/dict/user_dictionary.cc:239`). The
/// preference class comes first (ranking-lab proposal, 2026-11): a word the
/// user picked through the abbreviation itself (its own `abbrev_count`,
/// apart from its reading picks) leads every never-picked reading, and so
/// does a custom word the user filed (`thng` → a custom 退伍 `thui-ńg`
/// before 湯 / 糖, which reversed USER 2026-10-16). Among picked words the
/// selection weight decides before the abbreviation does.
pub const COVERAGE_KIND_ABBREV: u8 = 2;

/// The candidate fields the continuous sort reads — everything
/// [`CandidateSortKey::new`] needs besides the buffer length and the
/// insertion index. Built by `lexicon::RawCandidate::rank_facts`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CandidateRankFacts {
    /// `COVERAGE_KIND_*`: full syllable `0` < partial prefix `1`
    /// < abbreviation `2`.
    pub coverage_kind: u8,
    /// Raw-buffer byte span `(start, end)` the candidate consumes.
    pub consumed_span: (u32, u32),
    /// Time-decayed user-selection weight; `0.0` = never selected.
    pub user_weight: f64,
    /// `1` when the reading disagrees with a syllable typed as an unmarked
    /// tone (`lexicon::RawCandidate::space_tone_rank`), else `0`.
    pub space_tone_rank: u8,
    /// `CONTEXT_RANK_*` — previous-word continuation layer.
    pub context_rank: u8,
    /// `dict.bin` corpus cost (`−ln p`, milli-nats); [`WALKER_COST_UNPRICED`]
    /// for a candidate the corpus does not price (custom, learned, synthesized).
    pub walker_cost: u16,
    /// [`crate::calculate_continuous_score`].
    pub score: f32,
    /// Raw dictionary frequency.
    pub frequency: u32,
    /// Dictionary source bitmask (`dict.bin` source bits).
    pub bitmask: u16,
    /// `true` for a custom-dictionary entry (source rank 0).
    pub is_custom: bool,
}

/// [`CandidateRankFacts::walker_cost`] of a candidate the corpus does not price
/// (custom, learned, synthesized): it sorts after every priced candidate of
/// its tier unless user weight or the context lifts it (E1 P5b) — a
/// never-selected custom word is led by `preference_class` first.
pub const WALKER_COST_UNPRICED: u16 = u16::MAX;

/// The [`CandidateSortKey`] sort every continuous fetch
/// ends with. `stable_idx` is the pre-sort element position, stamped via
/// `enumerate()` BEFORE the sort rather than inside the key extractor so
/// it stays the caller's insertion order.
pub fn sort_by_candidate_key<T>(
    items: Vec<T>,
    raw_len: u32,
    facts: impl Fn(&T) -> CandidateRankFacts,
) -> Vec<T> {
    let mut indexed: Vec<(CandidateSortKey, T)> = items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            (
                CandidateSortKey::new(&facts(&item), raw_len, i as u32),
                item,
            )
        })
        .collect();
    indexed.sort_by_key(|(key, _)| *key);
    indexed.into_iter().map(|(_, item)| item).collect()
}

/// A partial prefix sorts after a full syllable or an abbreviation, which
/// share one rank. The stored [`COVERAGE_KIND_ABBREV`] ordinal stays `2`
/// so a caller can still tell the three kinds apart.
fn coverage_kind_rank(kind: u8) -> u8 {
    u8::from(kind == COVERAGE_KIND_PARTIAL_PREFIX)
}

/// `0` = selected (`user_weight > 0`, any source), `1` = a never-selected
/// custom-dictionary word, `2` = every other word. The user's picks lead
/// the words they filed, which lead the rest (USER 2026-10-16: a bulk-filed
/// custom 屢 `lí` must not bury 你 the user keeps picking). Within a match
/// kind, selected words then order by `user_weight` — a custom word gets no
/// extra lift once picked.
fn preference_class(facts: &CandidateRankFacts) -> u8 {
    if facts.user_weight > 0.0 {
        0
    } else if facts.is_custom {
        1
    } else {
        2
    }
}

/// v3.5.8 Phase 9.1 — CandidateSortKey
///
/// Encodes the lexicographic sort policy pinned in
/// `docs/releases/v3.5.8/plan.md` § Phase 9 (+ whole-sentence lattice + walker S8). Field
/// order in this struct is `SORT_FIELDS`, which `Ord` compares in turn
/// unless [`set_dev_sort_order`] installed another order; `Reverse<T>` flips
/// individual dimensions whose policy is descending. NaN-safe because floats are wrapped in `NonNanF64`
/// which coerces NaN to `f64::MIN` at construction.
///
/// Order: tier, preference_class, coverage_kind, -user_weight, abbreviation,
/// space_tone, context_rank, walker_cost, -score, -freq, -coverage,
/// source_rank, stable_idx. The ranking-lab proposal (2026-11) moved `abbreviation` from
/// second to after `-user_weight`, so a word picked through its abbreviation
/// can lead the never-picked readings of its letters. Bigram P5 (§56) added
/// `context_rank` between `-user_weight` and `-score`; E1 P5a added
/// `walker_cost` below it for the walker's edge pick, and P5b made the
/// candidate list read it too, so the list and slot 0 share one scale. S8 moved `-coverage` from
/// dim 3 (above score) down to dim 6 (a weak tiebreak below
/// score/freq): the slot-0 whole-sentence walker now owns phrase
/// priority, so longest-coverage-first inside a tier only buried the
/// short single-syllable first-segment candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandidateSortKey {
    /// Leading dim: `0` = Tier 0 (the candidate consumes the whole input),
    /// `1` = Tier 1 (only its front). A word covering everything typed —
    /// an exact word, a strict-prefix extension whose final syllable the
    /// input reaches (§43), a whole abbreviation — leads every word
    /// covering only a front segment (`taiuanl` → 台灣人 before 台灣;
    /// `docs/engine/continuous-input-ranking.md`).
    tier: u8,
    /// [`preference_class`]: selected words, then never-selected custom
    /// words, then the rest — whatever their full/partial match kind or
    /// corpus cost ("the word I put in shows up", but below the words the
    /// user actually picks). The list synthesizes custom words whole-input,
    /// so there class `1` only appears in Tier 0; the walker's edge pick
    /// meets them at the edge's span.
    preference_class: u8,
    /// Within a tier: a partial prefix sorts after a full syllable or an
    /// abbreviation, which tie ([`coverage_kind_rank`]). The stored ordinal
    /// stays full `0`, prefix `1`, abbreviation `2`.
    coverage_kind: u8,
    /// Descending: [`CandidateRankFacts::user_weight`] — orders the
    /// selected words (`preference_class` already put every one of them
    /// before the never-selected). `f64` so two selections seconds apart do
    /// not collapse into a tie.
    neg_user_weight: Reverse<NonNanF64>,
    /// `1` for an abbreviation hit ([`COVERAGE_KIND_ABBREV`], which says why),
    /// `0` for a reading: among words of one preference class and selection
    /// weight, every reading leads, custom or not.
    abbreviation: u8,
    /// Ascending: [`CandidateRankFacts::space_tone_rank`] — the readings whose
    /// space-closed syllables carry the unmarked tone the space writes precede
    /// the rest (`ㄍㆲ`␣`ㄍㄛ˪` → 公告 before 廣告, §17 case 4). Below
    /// `user_weight` so a word the user picked still leads; above
    /// `context_rank` because it is what the user typed, not a guess. `0`
    /// everywhere outside such a span, and for a word covering only the front
    /// of the input: tier 1 sorts words of every length together, where the
    /// rank would sink 台語 (`ㄉㄞ`␣`ㆣㄧˋ`…) below every rare single `tai1`.
    space_tone: u8,
    /// Ascending: [`CandidateRankFacts::context_rank`] — a continuation of the
    /// previous word (user-learned first, then bundled) precedes the rest
    /// (§56). Below `user_weight` so a selected word still beats every
    /// never-selected one; above `score` so the context is more than a
    /// tie-break. All-`CONTEXT_RANK_NONE` (no context) changes nothing.
    context_rank: u8,
    /// Ascending: [`CandidateRankFacts::walker_cost`] — the word the corpus
    /// writes most first, in the list and in the walker's edge pick alike
    /// (E1 P5a / P5b, `docs/architecture/unified-word-frequency-roadmap.md`).
    /// Equal costs (corpus-unseen words share one smoothed cost; nearby counts
    /// round to one milli-nat) fall to `score` and the dimensions below. An
    /// unpriced candidate (a learned phrase) sorts after every priced one
    /// unless a dimension above decides (`preference_class` decides for a
    /// custom word).
    walker_cost: u16,
    /// Descending: higher `freq × syll_bias × boost` wins.
    neg_score: Reverse<NonNanF64>,
    /// Descending: raw freq as a secondary tie-break independent of
    /// the syllable-biased score.
    neg_freq: Reverse<u32>,
    /// Descending: longer coverage wins — but only as a weak tiebreak
    /// AFTER `neg_score` / `neg_freq`. v3.5.8 whole-sentence lattice + walker S8
    /// relocated this from dim 3 to here. The slot-0 whole-sentence
    /// walker owns phrase priority, so a graded longest-coverage-first
    /// rule inside a tier only buried the short single-syllable
    /// first-segment candidate the user wants for segment-by-segment
    /// selection. Coverage now separates two candidates only when their
    /// score AND freq are equal — aligned with librime's per-segment
    /// menu, which keeps multi-length candidates but never lets a
    /// longer code-length bury a shorter strict match
    /// (`references/librime/src/rime/gear/script_translator.cc`
    /// `kNumExactMatchOnTop`).
    neg_coverage: Reverse<u32>,
    /// Ascending: `custom=0, kautian=1, taigitv=2, stti=3, kungge=4,
    /// default=5` per [`source_tier_rank`].
    source_rank: u8,
    /// Insertion index — deterministic by caller-provided `keys`
    /// order × `prefix_index.lookup_exact` FST byte-sort.
    stable_idx: u32,
}

impl CandidateSortKey {
    /// Builds a sort key from `facts` for a composition of `raw_len` bytes and tie-break index `stable_idx`.
    pub fn new(facts: &CandidateRankFacts, raw_len: u32, stable_idx: u32) -> Self {
        let (start, end) = facts.consumed_span;
        let coverage_bytes = end.saturating_sub(start);
        // v3.5.8 Phase 9 Item 12 — `is_custom` is carried on the
        // candidate (`record_to_candidate` → false, dict.bin source
        // bits; `custom_entry_to_candidate` → true, forces rank 0).
        let source_rank = source_tier_rank(facts.bitmask, facts.is_custom);
        let covers_input = end == raw_len;
        Self {
            tier: u8::from(!covers_input),
            preference_class: preference_class(facts),
            coverage_kind: facts.coverage_kind,
            neg_user_weight: Reverse(NonNanF64::new(facts.user_weight)),
            abbreviation: u8::from(facts.coverage_kind == COVERAGE_KIND_ABBREV),
            space_tone: if covers_input {
                facts.space_tone_rank
            } else {
                0
            },
            context_rank: facts.context_rank,
            walker_cost: facts.walker_cost,
            neg_score: Reverse(NonNanF64::new(f64::from(facts.score))),
            neg_freq: Reverse(facts.frequency),
            neg_coverage: Reverse(coverage_bytes),
            source_rank,
            stable_idx,
        }
    }

    /// [`CandidateSortKey::new`] with the context dimension neutral — the
    /// context-free order the walker's edge pick anchors on (§56).
    pub fn without_context(facts: &CandidateRankFacts, raw_len: u32, stable_idx: u32) -> Self {
        Self {
            context_rank: CONTEXT_RANK_NONE,
            ..Self::new(facts, raw_len, stable_idx)
        }
    }

    /// The first dimension on which `self` sorts ahead of `other`, in the
    /// order this thread is comparing ([`set_dev_sort_order`], or
    /// `SORT_FIELDS`). Equal keys answer `stable_idx`.
    pub fn deciding_field(&self, other: &Self) -> &'static str {
        for dim in active_order() {
            if self.cmp_dim(other, dim) != Ordering::Equal {
                return SORT_FIELDS[usize::from(dim)];
            }
        }
        "stable_idx"
    }

    fn cmp_dim(&self, other: &Self, dim: u8) -> Ordering {
        match dim {
            0 => self.tier.cmp(&other.tier),
            1 => self.preference_class.cmp(&other.preference_class),
            2 => {
                coverage_kind_rank(self.coverage_kind).cmp(&coverage_kind_rank(other.coverage_kind))
            }
            3 => self.neg_user_weight.cmp(&other.neg_user_weight),
            4 => self.abbreviation.cmp(&other.abbreviation),
            5 => self.space_tone.cmp(&other.space_tone),
            6 => self.context_rank.cmp(&other.context_rank),
            7 => self.walker_cost.cmp(&other.walker_cost),
            8 => self.neg_score.cmp(&other.neg_score),
            9 => self.neg_freq.cmp(&other.neg_freq),
            10 => self.neg_coverage.cmp(&other.neg_coverage),
            11 => self.source_rank.cmp(&other.source_rank),
            _ => self.stable_idx.cmp(&other.stable_idx),
        }
    }
}

impl PartialOrd for CandidateSortKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for CandidateSortKey {
    fn cmp(&self, other: &Self) -> Ordering {
        for dim in active_order() {
            let compared = self.cmp_dim(other, dim);
            if compared != Ordering::Equal {
                return compared;
            }
        }
        Ordering::Equal
    }
}

/// `f64` newtype with a total order via [`f64::total_cmp`] after
/// coercing `NaN` to [`f64::MIN`]. Lets [`CandidateSortKey`] derive `Ord`
/// without a hand-written comparator, while still defending against
/// `NaN` leakage from a contract-violating `user_freq_boost`
/// ([`crate::calculate_continuous_score`] docs).
#[derive(Debug, Clone, Copy)]
struct NonNanF64(f64);

impl NonNanF64 {
    fn new(v: f64) -> Self {
        Self(if v.is_nan() { f64::MIN } else { v })
    }
}

impl PartialEq for NonNanF64 {
    fn eq(&self, other: &Self) -> bool {
        self.0.total_cmp(&other.0) == std::cmp::Ordering::Equal
    }
}

impl Eq for NonNanF64 {}

impl PartialOrd for NonNanF64 {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NonNanF64 {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

#[cfg(test)]
mod tests {
    //! Hermetic unit tests for the v3.5.8 Phase 9.1 `CandidateSortKey`
    //! policy. Hermetic-fixture regression tests (`taiuantaigi` / `e` /
    //! `taixyz` acceptance matrix) live in
    //! `engine/lexicon/tests/span_local_fetch.rs`.
    use super::*;
    use crate::{CONTEXT_RANK_BUNDLED, CONTEXT_RANK_USER};

    /// Kautian source bit (1 << 0) — source rank 1.
    const KAUTIAN_BIT: u16 = 1 << 0;

    /// The cost every corpus-unseen word shares at α 10 — one value for
    /// every fixture, so tests of the other dimensions see a cost tie.
    const UNSEEN_WALKER_COST: u16 = 13_181;

    /// Convenience builder so each test only specifies the dimensions
    /// it exercises. Fields not exercised default to neutral values:
    /// `bitmask = 0` (→ source rank = default = 5), `user_weight = 0.0`
    /// (never selected = the cold-start default), no context, the shared
    /// unseen corpus cost.
    fn cand(
        span_start: u32,
        span_end: u32,
        score: f32,
        frequency: u32,
        bitmask: u16,
    ) -> CandidateRankFacts {
        cand_with_user_weight(span_start, span_end, score, frequency, bitmask, 0.0)
    }

    fn cand_with_user_weight(
        span_start: u32,
        span_end: u32,
        score: f32,
        frequency: u32,
        bitmask: u16,
        user_weight: f64,
    ) -> CandidateRankFacts {
        CandidateRankFacts {
            coverage_kind: COVERAGE_KIND_FULL,
            consumed_span: (span_start, span_end),
            user_weight,
            space_tone_rank: 0,
            context_rank: CONTEXT_RANK_NONE,
            walker_cost: UNSEEN_WALKER_COST,
            score,
            frequency,
            bitmask,
            is_custom: false,
        }
    }

    /// v3.5.8 Phase 9 Item 10 — partial-prefix variant for the
    /// `coverage_kind` dim. Never selected, so tests isolate the
    /// coverage_kind axis without mixing in user preference.
    fn cand_partial(
        span_start: u32,
        span_end: u32,
        score: f32,
        frequency: u32,
        bitmask: u16,
    ) -> CandidateRankFacts {
        CandidateRankFacts {
            coverage_kind: COVERAGE_KIND_PARTIAL_PREFIX,
            ..cand(span_start, span_end, score, frequency, bitmask)
        }
    }

    /// Abbreviation variant for the `abbreviation` dim, never selected.
    fn cand_abbreviation(
        span_start: u32,
        span_end: u32,
        score: f32,
        frequency: u32,
        bitmask: u16,
    ) -> CandidateRankFacts {
        CandidateRankFacts {
            coverage_kind: COVERAGE_KIND_ABBREV,
            ..cand(span_start, span_end, score, frequency, bitmask)
        }
    }

    fn cand_with_context(score: f32, context_rank: u8) -> CandidateRankFacts {
        CandidateRankFacts {
            context_rank,
            ..cand(0, 3, score, score as u32, 0)
        }
    }

    fn key(facts: &CandidateRankFacts, raw_len: u32, stable_idx: u32) -> CandidateSortKey {
        CandidateSortKey::new(facts, raw_len, stable_idx)
    }

    /// §17 case 4: the typed unmarked tone beats the previous word's context
    /// and the corpus, never a word the user picked or filed.
    #[test]
    fn space_tone_sits_between_user_preference_and_context() {
        let disagreeing = CandidateRankFacts {
            space_tone_rank: 1,
            walker_cost: 1,
            ..cand_with_context(900.0, CONTEXT_RANK_USER)
        };
        let agreeing = cand(0, 3, 1.0, 1, 0);
        assert!(key(&agreeing, 3, 1) < key(&disagreeing, 3, 0));
        assert_eq!(
            key(&agreeing, 3, 1).deciding_field(&key(&disagreeing, 3, 0)),
            "space_tone"
        );
        let picked = CandidateRankFacts {
            user_weight: 0.1,
            ..disagreeing
        };
        let custom = CandidateRankFacts {
            is_custom: true,
            ..disagreeing
        };
        assert!(key(&picked, 3, 1) < key(&agreeing, 3, 0));
        assert!(key(&custom, 3, 1) < key(&agreeing, 3, 0));
        // Text typed past the word: words of every length share the tier.
        assert!(key(&disagreeing, 6, 0) < key(&agreeing, 6, 1));
    }

    #[test]
    fn sort_orders_by_key_and_keeps_insertion_order_on_ties() {
        let raw_len: u32 = 3;
        let items = vec![
            ("tie-first", cand(0, 3, 1.0, 1, 0)),
            ("high", cand(0, 3, 100.0, 100, 0)),
            ("tie-second", cand(0, 3, 1.0, 1, 0)),
        ];
        let sorted = sort_by_candidate_key(items, raw_len, |(_, facts)| *facts);
        let order: Vec<&str> = sorted.iter().map(|(name, _)| *name).collect();
        assert_eq!(order, ["high", "tie-first", "tie-second"]);
    }

    #[test]
    fn tier0_full_buffer_beats_tier1_partial_even_when_score_lower() {
        // Phase 9.1 headline behavior: Tier 0 (full buffer) wins over
        // Tier 1 (partial) regardless of raw score. Mirrors the
        // `taiuantaigi` motivation case (`docs/releases/v3.5.8/plan.md` § Phase 9
        // sort_key formula).
        let raw_len: u32 = 11;
        let phrase = cand(0, 11, 15.6, 12, 0); // Tier 0 by span_end == raw_len.
        let single = cand(0, 3, 31281.0, 31281, 0); // Tier 1, dominant score.

        assert!(
            key(&phrase, raw_len, 0) < key(&single, raw_len, 1),
            "Tier 0 phrase must precede Tier 1 single-char in lexicographic sort"
        );
    }

    #[test]
    fn within_tier_higher_score_beats_longer_coverage() {
        // v3.5.8 whole-sentence lattice + walker S8 (was
        // `within_tier_longer_coverage_beats_shorter`, which pinned the
        // pre-S8 policy that caused the `guaikingkahuekhoo` dogfood
        // bug). `-coverage_bytes` is now dim 6, BELOW `-adjusted_score`
        // / `-freq`. A 3-byte coverage with score 1000 must now win
        // over a 6-byte coverage with score 100 when both are Tier 1.
        let raw_len: u32 = 9; // neither span hits full buffer
        let longer = cand(0, 6, 100.0, 100, 0);
        let shorter = cand(0, 3, 1000.0, 1000, 0);

        assert!(key(&shorter, raw_len, 0) < key(&longer, raw_len, 1));
    }

    #[test]
    fn single_syllable_first_segment_not_buried_by_longer_prefix() {
        // Dogfood bug pin (`guaikingkahuekhoo` → 「我」/Guá buried).
        // When no span-local candidate covers the full buffer (the
        // whole-sentence path is the slot-0 walker, prepended
        // separately), a high-freq single-syllable first-segment
        // candidate must rank ABOVE a longer left-anchored prefix
        // candidate of lower freq — so segment-by-segment selection is
        // fast. Both Tier 1; only score/freq vs coverage differ.
        let raw_len: u32 = 17; // guaikingkahuekhoo; no span hits it
        let single = cand(0, 3, 31281.0, 31281, 0); // gua → 我
        let longer_prefix = cand(0, 6, 1379.0, 1379, 0); // a 2-syll prefix
        assert!(
            key(&single, raw_len, 0) < key(&longer_prefix, raw_len, 1),
            "high-freq single-syllable first segment must not be buried \
             below a lower-freq longer prefix"
        );
    }

    #[test]
    fn coverage_breaks_tie_only_when_score_and_freq_equal() {
        // S8: `-coverage_bytes` survives as a weak deterministic
        // tiebreak — when score AND freq are identical, the longer
        // coverage still precedes the shorter one (same Tier 1).
        let raw_len: u32 = 9;
        let longer = cand(0, 6, 100.0, 100, 0);
        let shorter = cand(0, 3, 100.0, 100, 0);

        assert!(key(&longer, raw_len, 0) < key(&shorter, raw_len, 1));
    }

    #[test]
    fn within_same_tier_and_coverage_higher_score_wins() {
        let raw_len: u32 = 4;
        let high = cand(0, 4, 100.0, 100, 0);
        let low = cand(0, 4, 88.0, 80, 0);

        assert!(key(&high, raw_len, 0) < key(&low, raw_len, 1));
    }

    #[test]
    fn source_rank_breaks_ties_when_score_and_freq_match() {
        // Same span, score, freq — only `bitmask` differs.
        // kautian (bit 0, rank 1) should precede an unknown source
        // (rank 5).
        let raw_len: u32 = 3;
        let kautian = cand(0, 3, 100.0, 100, KAUTIAN_BIT);
        let unknown = cand(0, 3, 100.0, 100, 0);

        assert!(key(&kautian, raw_len, 0) < key(&unknown, raw_len, 1));
    }

    // INVARIANT_CONTINUOUS_CONTEXT_RERANK (behavioral-invariants §56): a
    // continuation of the previous word precedes a higher-scored stranger.
    #[test]
    fn context_hit_beats_higher_score() {
        let raw_len: u32 = 3;
        let stranger = cand_with_context(1000.0, CONTEXT_RANK_NONE);
        let bundled = cand_with_context(10.0, CONTEXT_RANK_BUNDLED);
        let user = cand_with_context(1.0, CONTEXT_RANK_USER);
        assert!(key(&bundled, raw_len, 1) < key(&stranger, raw_len, 0));
        assert!(key(&user, raw_len, 2) < key(&bundled, raw_len, 1));
    }

    // INVARIANT_CONTINUOUS_CONTEXT_RERANK: the context never crosses the
    // dimensions above it — coverage kind, tier, user weight.
    #[test]
    fn context_hit_never_crosses_tier_coverage_kind_or_user_weight() {
        let raw_len: u32 = 6;
        let full_stranger = cand(0, 6, 1.0, 1, 0);
        let mut partial_hit = cand_partial(0, 6, 1000.0, 1000, 0);
        partial_hit.context_rank = CONTEXT_RANK_USER;
        assert!(key(&full_stranger, raw_len, 0) < key(&partial_hit, raw_len, 1));

        let tier0_stranger = cand(0, 6, 1.0, 1, 0);
        let mut tier1_hit = cand(0, 3, 1000.0, 1000, 0);
        tier1_hit.context_rank = CONTEXT_RANK_USER;
        assert!(key(&tier0_stranger, raw_len, 0) < key(&tier1_hit, raw_len, 1));

        let selected_stranger = cand_with_user_weight(0, 6, 1.0, 1, 0, 0.1);
        let mut never_selected_hit = cand(0, 6, 1000.0, 1000, 0);
        never_selected_hit.context_rank = CONTEXT_RANK_USER;
        assert!(key(&selected_stranger, raw_len, 0) < key(&never_selected_hit, raw_len, 1));
    }

    // INVARIANT_CONTINUOUS_CONTEXT_RERANK: no context (every rank NONE) is
    // the context-free order, and `without_context` neutralises a hit.
    #[test]
    fn no_context_is_the_context_free_order() {
        let raw_len: u32 = 3;
        let high = cand_with_context(100.0, CONTEXT_RANK_NONE);
        let low = cand_with_context(10.0, CONTEXT_RANK_NONE);
        assert!(key(&high, raw_len, 0) < key(&low, raw_len, 1));
        let low_hit = cand_with_context(10.0, CONTEXT_RANK_USER);
        assert_eq!(
            CandidateSortKey::without_context(&low_hit, raw_len, 1),
            key(&low, raw_len, 1)
        );
    }

    fn cand_with_cost(score: f32, walker_cost: u16) -> CandidateRankFacts {
        CandidateRankFacts {
            walker_cost,
            ..cand(0, 3, score, score as u32, 0)
        }
    }

    // E1 P5a / P5b: the corpus dimension beats the dictionary score and sits
    // below user weight and context.
    #[test]
    fn walker_cost_beats_score_below_user_weight_and_context() {
        let raw_len: u32 = 3;
        let frequent = cand_with_cost(1000.0, 9_000);
        let corpus_common = cand_with_cost(10.0, 5_000);
        assert!(key(&corpus_common, raw_len, 1) < key(&frequent, raw_len, 0));
        let selected = CandidateRankFacts {
            user_weight: 0.1,
            ..cand_with_cost(1.0, 13_000)
        };
        assert!(key(&selected, raw_len, 2) < key(&corpus_common, raw_len, 1));
        let context_hit = CandidateRankFacts {
            context_rank: CONTEXT_RANK_BUNDLED,
            ..cand_with_cost(1.0, 13_000)
        };
        assert!(key(&context_hit, raw_len, 3) < key(&corpus_common, raw_len, 1));
        // Equal cost → the score decides.
        let corpus_equal = cand_with_cost(10.0, 9_000);
        assert!(key(&frequent, raw_len, 0) < key(&corpus_equal, raw_len, 1));
    }

    // E1 P5b: an unpriced candidate (a learned phrase) follows every priced
    // one in its tier unless the user selected it or the context names it.
    #[test]
    fn unpriced_candidate_follows_priced_unless_selected_or_in_context() {
        let raw_len: u32 = 3;
        let unseen = cand_with_cost(1.0, UNSEEN_WALKER_COST);
        let learned = cand_with_cost(0.0, WALKER_COST_UNPRICED);
        assert!(key(&unseen, raw_len, 1) < key(&learned, raw_len, 0));
        let selected_learned = CandidateRankFacts {
            user_weight: 0.1,
            ..learned
        };
        assert!(key(&selected_learned, raw_len, 0) < key(&unseen, raw_len, 1));
        let context_learned = CandidateRankFacts {
            context_rank: CONTEXT_RANK_USER,
            ..learned
        };
        assert!(key(&context_learned, raw_len, 0) < key(&unseen, raw_len, 1));
    }

    // USER 2026-10-12: the user's own word leads its tier — over a priced,
    // in-context full-syllable dictionary word — but never crosses into the
    // tier above it. USER 2026-10-16: a selected word leads it.
    #[test]
    fn custom_word_leads_its_tier_and_only_its_tier() {
        let raw_len: u32 = 3;
        let custom_partial = CandidateRankFacts {
            is_custom: true,
            ..cand_partial(0, 3, 0.0, 0, 0)
        };
        let dictionary_best = CandidateRankFacts {
            context_rank: CONTEXT_RANK_USER,
            ..cand_with_cost(1000.0, 1_000)
        };
        assert!(key(&custom_partial, raw_len, 1) < key(&dictionary_best, raw_len, 0));
        // A Tier-0 dictionary word still leads a custom word that would
        // cover only the front (custom words are whole-input, so this is
        // the comparator's own contract, not a production shape).
        let custom_front = CandidateRankFacts {
            is_custom: true,
            ..cand(0, 2, 0.0, 0, 0)
        };
        assert!(key(&cand(0, 3, 1.0, 1, 0), raw_len, 1) < key(&custom_front, raw_len, 0));
    }

    // USER 2026-10-16: the words the user picks lead the words the user
    // filed — `li2` → 你 (picked) before a never-picked custom 屢 `lí` —
    // and a picked custom word gets no lift over a heavier-picked
    // dictionary word (李 picked 7× before a custom picked 2×).
    #[test]
    fn selected_word_leads_never_selected_custom_word() {
        let raw_len: u32 = 3;
        let custom = CandidateRankFacts {
            is_custom: true,
            ..cand_with_cost(0.0, WALKER_COST_UNPRICED)
        };
        let dictionary_selected = cand_with_user_weight(0, 3, 1.0, 1, 0, 0.1);
        assert!(key(&dictionary_selected, raw_len, 1) < key(&custom, raw_len, 0));
        let custom_selected_light = CandidateRankFacts {
            user_weight: 0.5,
            ..custom
        };
        let dictionary_selected_heavy = cand_with_user_weight(0, 3, 1.0, 1, 0, 2.0);
        assert!(
            key(&dictionary_selected_heavy, raw_len, 1) < key(&custom_selected_light, raw_len, 0)
        );
        // A selected partial-prefix word leads a never-selected custom word
        // and a never-selected full-syllable word alike (accepted by USER).
        let dictionary_partial_selected = CandidateRankFacts {
            user_weight: 0.1,
            ..cand_partial(0, 3, 1.0, 1, 0)
        };
        assert!(key(&dictionary_partial_selected, raw_len, 1) < key(&custom, raw_len, 0));
        assert!(
            key(&dictionary_partial_selected, raw_len, 1) < key(&cand(0, 3, 1.0, 1, 0), raw_len, 0)
        );
    }

    // Ranking-lab proposal (2026-11): the preference class leads the
    // abbreviation, so a never-selected custom word reached through its
    // initials (`thng` → 退伍 `thui-ńg`) leads the never-selected dictionary
    // readings (湯 / 糖), and trails a reading the user picked. A dictionary
    // abbreviation still trails the readings of its class, even with a
    // context hit.
    #[test]
    fn custom_abbreviation_leads_never_selected_readings_and_trails_picks() {
        let raw_len: u32 = 4;
        let custom_abbreviation = CandidateRankFacts {
            is_custom: true,
            ..cand_abbreviation(0, 4, 0.0, 0, 0)
        };
        let dictionary_full_weak = cand(0, 4, 0.001, 1, 0);
        let dictionary_partial_weak = cand_partial(0, 4, 0.001, 1, 0);
        let picked_full = cand_with_user_weight(0, 4, 0.001, 1, 0, 0.1);
        let dictionary_abbreviation = CandidateRankFacts {
            context_rank: CONTEXT_RANK_USER,
            ..cand_abbreviation(0, 4, 0.0, 0, 0)
        };
        let custom = key(&custom_abbreviation, raw_len, 1);
        let full = key(&dictionary_full_weak, raw_len, 0);
        assert!(custom < full);
        assert_eq!(custom.deciding_field(&full), "preference_class");
        assert!(custom < key(&dictionary_partial_weak, raw_len, 0));
        assert!(key(&picked_full, raw_len, 2) < custom);
        let dictionary = key(&dictionary_abbreviation, raw_len, 0);
        assert!(full < dictionary);
        assert_eq!(full.deciding_field(&dictionary), "abbreviation");
    }

    #[test]
    fn stable_idx_breaks_ties_when_all_else_equal() {
        // Identical facts, only the synthetic insertion index varies —
        // earlier index must sort first.
        let raw_len: u32 = 3;
        let a = cand(0, 3, 100.0, 100, 0);
        let b = cand(0, 3, 100.0, 100, 0);

        assert!(key(&a, raw_len, 0) < key(&b, raw_len, 1));
    }

    #[test]
    fn nan_score_is_coerced_to_minimum_not_panic() {
        // Phase 5 NaN-defense invariant preserved: a NaN score loses
        // every comparison instead of poisoning the sort.
        let raw_len: u32 = 3;
        let nan = cand(0, 3, f32::NAN, 100, 0);
        let normal = cand(0, 3, 0.001, 100, 0);

        // NaN coerced to f64::MIN → with Reverse<>, NaN ends up LAST
        // (largest sort key in ascending order).
        assert!(key(&normal, raw_len, 0) < key(&nan, raw_len, 1));
    }

    #[test]
    fn sort_key_reads_user_weight_from_facts() {
        // `CandidateSortKey::new` reads `facts.user_weight` verbatim — no
        // sentinel, no recomputation.
        let raw_len: u32 = 3;
        let never = key(&cand(0, 3, 1.0, 1, 0), raw_len, 0);
        assert_eq!(never.neg_user_weight, Reverse(NonNanF64::new(0.0)));
        let selected = key(&cand_with_user_weight(0, 3, 1.0, 1, 0, 0.1), raw_len, 1);
        assert_eq!(selected.neg_user_weight, Reverse(NonNanF64::new(0.1)));
    }

    #[test]
    fn selected_word_beats_never_selected_regardless_of_score() {
        // Headline behaviour (2026-09-14 更新/敬神 bug): within the same
        // `(coverage_kind, tier)` bucket a word the user selected ONCE
        // (weight 0.1) precedes a never-selected homophone whose
        // dictionary score is 25× higher — user preference is a
        // lexicographic dim above `-score`, not a capped multiplier.
        let raw_len: u32 = 3;
        let selected_rare = cand_with_user_weight(0, 3, 1.1, 1, 0, 0.1);
        let never_common = cand(0, 3, 27.5, 25, 0);
        assert!(
            key(&selected_rare, raw_len, 1) < key(&never_common, raw_len, 0),
            "user_weight > 0 must precede user_weight == 0 whatever the score"
        );
    }

    #[test]
    fn higher_user_weight_beats_lower_when_both_selected() {
        // Two selected homophones: the heavier (more / more recent
        // selections) wins; score only breaks a weight tie.
        let raw_len: u32 = 3;
        let heavy_rare = cand_with_user_weight(0, 3, 1.0, 1, 0, 2.0);
        let light_common = cand_with_user_weight(0, 3, 100.0, 100, 0, 0.5);
        assert!(key(&heavy_rare, raw_len, 1) < key(&light_common, raw_len, 0));
        let tie_high = cand_with_user_weight(0, 3, 100.0, 100, 0, 0.5);
        let tie_low = cand_with_user_weight(0, 3, 1.0, 1, 0, 0.5);
        assert!(key(&tie_high, raw_len, 1) < key(&tie_low, raw_len, 0));
    }

    #[test]
    fn empty_span_yields_zero_coverage_without_panic() {
        // Defensive: a degenerate `(2, 2)` span (consumed_span_end ==
        // start) must produce a key with `neg_coverage = Reverse(0)`,
        // not panic in `saturating_sub`.
        let raw_len: u32 = 4;
        let key = key(&cand(2, 2, 0.0, 0, 0), raw_len, 0);
        assert_eq!(key.neg_coverage, Reverse(0));
        // Tier 1 because end (2) != raw_len (4).
        assert_eq!(key.tier, 1);
    }

    #[test]
    fn coverage_kind_full_beats_partial_within_a_tier() {
        // Item 10: within one tier (both `end == raw_len`) and one
        // preference class, a partial-prefix candidate with MAX freq + MAX
        // score + the heavier user weight + best source rank still loses to
        // a full-syllable candidate with min freq, min score and worst
        // source rank — `coverage_kind` sits above every dimension except
        // `tier` and `preference_class`.
        let raw_len: u32 = 3;
        let full_weak = cand_with_user_weight(0, 3, 0.001, 1, 0, 0.1);
        let mut partial_strong = cand_partial(0, 3, f32::MAX, u32::MAX, KAUTIAN_BIT);
        partial_strong.user_weight = 4.0;
        assert!(
            key(&full_weak, raw_len, 0) < key(&partial_strong, raw_len, 1),
            "Item 10: within a tier, full-syllable precedes partial-prefix"
        );
        let never_full = cand(0, 3, 0.001, 1, 0);
        let never_partial = cand_partial(0, 3, f32::MAX, u32::MAX, KAUTIAN_BIT);
        assert!(key(&never_full, raw_len, 0) < key(&never_partial, raw_len, 1));
    }

    // Ranking-lab proposal (2026-11), the built-in order: `coverage_kind`
    // holds a partial prefix behind a full syllable or an abbreviation, then
    // `user_weight` can lift an abbreviation over a full syllable, and
    // `abbreviation` breaks a weight tie.
    #[test]
    fn a_prefix_trails_and_weight_lifts_an_abbreviation() {
        let raw_len: u32 = 4;
        let full_light = key(&cand_with_user_weight(0, 4, 1.0, 1, 0, 0.1), raw_len, 0);
        let prefix_heavy = key(
            &CandidateRankFacts {
                user_weight: 4.0,
                ..cand_partial(0, 4, f32::MAX, u32::MAX, KAUTIAN_BIT)
            },
            raw_len,
            1,
        );
        let abbrev_light = key(
            &CandidateRankFacts {
                user_weight: 0.1,
                ..cand_abbreviation(0, 4, 1.0, 1, 0)
            },
            raw_len,
            2,
        );
        let abbrev_heavy = key(
            &CandidateRankFacts {
                user_weight: 4.0,
                ..cand_abbreviation(0, 4, 1.0, 1, 0)
            },
            raw_len,
            3,
        );
        assert!(full_light < prefix_heavy);
        assert_eq!(full_light.deciding_field(&prefix_heavy), "coverage_kind");
        assert!(abbrev_light < prefix_heavy);
        assert_eq!(abbrev_light.deciding_field(&prefix_heavy), "coverage_kind");
        assert!(abbrev_heavy < full_light);
        assert_eq!(abbrev_heavy.deciding_field(&full_light), "user_weight");
        assert!(full_light < abbrev_light);
        assert_eq!(full_light.deciding_field(&abbrev_light), "abbreviation");
    }

    // USER 2026-10-12: whole-input coverage leads the match kind — a
    // partial-prefix extension the input reaches into (`taiuanl` →
    // 台灣人) precedes a full-syllable word covering only the front
    // (台灣 `taiuan`), whatever their scores.
    #[test]
    fn whole_input_extension_beats_front_segment_full_word() {
        let raw_len: u32 = 7;
        let extension_weak = cand_partial(0, 7, 0.001, 1, 0);
        let front_strong = cand_with_user_weight(0, 6, f32::MAX, u32::MAX, KAUTIAN_BIT, 4.0);
        assert!(key(&extension_weak, raw_len, 1) < key(&front_strong, raw_len, 0));
    }

    #[test]
    fn within_partial_prefix_inner_dims_still_apply() {
        // Inside the `coverage_kind = 1` bucket the remaining dims still
        // drive ordering — verify with two partials where only `-score`
        // differs.
        let raw_len: u32 = 4;
        let high = cand_partial(0, 4, 100.0, 100, 0);
        let low = cand_partial(0, 4, 1.0, 1, 0);
        assert!(
            key(&high, raw_len, 0) < key(&low, raw_len, 1),
            "inside coverage_kind=1, higher score still wins"
        );
    }

    #[test]
    fn deciding_field_names_the_first_dimension_that_differs() {
        let raw_len: u32 = 6;
        let whole = key(&cand_with_user_weight(0, 6, 1.0, 1, 0, 0.0), raw_len, 1);
        let front = key(&cand_with_user_weight(0, 2, 100.0, 100, 0, 0.0), raw_len, 0);
        assert_eq!(whole.deciding_field(&front), "tier");
        let heavier = key(&cand_with_user_weight(0, 3, 1.0, 1, 0, 0.5), 3, 0);
        let lighter = key(&cand_with_user_weight(0, 3, 1.0, 1, 0, 0.1), 3, 1);
        assert_eq!(heavier.deciding_field(&lighter), "user_weight");
        assert_eq!(heavier.deciding_field(&heavier), "stable_idx");
    }

    #[test]
    fn dev_sort_order_moves_the_deciding_field() {
        let _restore = RestoreOrder;
        let raw_len: u32 = 6;
        let whole = key(&cand_with_user_weight(0, 6, 1.0, 1, 0, 0.0), raw_len, 1);
        let front = key(&cand_with_user_weight(0, 2, 100.0, 100, 0, 0.0), raw_len, 0);
        assert!(whole < front);
        let mut fields = SORT_FIELDS.to_vec();
        fields.retain(|field| *field != "score" && *field != "tier");
        fields.insert(0, "score");
        fields.push("tier");
        assert!(set_dev_sort_order(&fields));
        assert!(front < whole, "the higher score now leads");
        assert_eq!(front.deciding_field(&whole), "score");
        assert!(!set_dev_sort_order(&["tier"]));
        assert!(front < whole, "a rejected order leaves the installed one");
        reset_dev_sort_order();
        assert!(whole < front);
    }

    struct RestoreOrder;

    impl Drop for RestoreOrder {
        fn drop(&mut self) {
            reset_dev_sort_order();
        }
    }
}
