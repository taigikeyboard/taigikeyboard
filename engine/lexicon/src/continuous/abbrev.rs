//! Whole-buffer abbreviation fetch (`*-abbrev:` key family).

use crate::dictionary_reader::{DictionaryReader, Filter};
use ranking::sort_by_candidate_key;

use super::candidate::{dedupe_by_roman_hanji_span, merge_user_abbreviations, record_to_candidate};
use super::{ContinuousFetchCtx, RawCandidate, COVERAGE_KIND_ABBREV};

/// Leading separator constraint typed before an abbreviation buffer (§52
/// boundary-0 rule): a single leading `-` rejects readings that open with
/// `--` (`--tńg-khì`), whereas no leading hyphen or `--`+ admits both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AbbrevLeadingBoundary {
    /// No leading hyphen before the abbreviation buffer.
    #[default]
    Absent,
    /// Single leading `-` (rejects readings opening with `--`).
    Plain,
    /// Leading `--` (or more hyphens), admitting both plain and khinsiann-opening readings.
    Khinsiann,
}

/// One chunk of a segmented TL/POJ or TPS abbreviation buffer:
/// - [`Unit`](Self::Unit): a valid §46 leading spelling unit (`ng`, `ts`, `kh`,
///   `k`, `a`, or 1 TPS glyph `ㄍ`, `ㄧ`, `ㄅ`, `ㄇ`, …), pinned to **exactly 1
///   syllable** so multi-letter initials and TPS digraph/palatalization cases
///   (`ts-h` vs `t-s-h`, `ng-hk` vs `n-g-h-k`, `ㄙ ㄧ` vs `ㄒㄧ`) never leak
///   wrong syllable splits.
/// - [`Cluster`](Self::Cluster): a non-syllable multi-unit sequence (`hk`,
///   `sh`, `khl`, `btsp`, `ㄎㄌ`, `ㄏㄍ`, …), matching contiguous syllables
///   whose concatenated leading units equal the cluster (**>= 2 syllables** for
///   TL/POJ; **exactly `cluster.chars().count()` syllables** for TPS).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AbbrevSegment {
    /// Single leading spelling unit (`ng`, `ts`, `kh`, `k`, `a`, or 1 TPS glyph) matching exactly 1 syllable.
    Unit(String),
    /// Multi-unit cluster (`hk`, `sh`, `khl`, `ㄎㄌ`, ...) matching >= 2 contiguous syllables in TL/POJ, or exactly its glyph count in TPS.
    Cluster(String),
}

impl AbbrevSegment {
    fn as_chunk(&self) -> (&str, bool) {
        match self {
            Self::Unit(unit) => (unit.as_str(), true),
            Self::Cluster(cluster) => (cluster.as_str(), false),
        }
    }

    fn syllable_bounds(&self) -> (usize, usize) {
        match self {
            Self::Unit(_) => (1, 1),
            Self::Cluster(cluster) => (2, cluster.len()),
        }
    }
}

/// Per-segment constraint for a segmented TL/POJ or TPS abbreviation buffer
/// (e.g. `k-i-p`, `ng-hk`, `k--khl`, `ㄍ ㄧ ㄅ`, `ㄍ--ㄎ-ㄌ`, `ㄫ ㄏㄍ`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbbrevSegments {
    /// Expected unit/cluster per separator-split chunk (length >= 2).
    pub parts: Vec<AbbrevSegment>,
    /// Boundary kind after chunk `i` (`len == parts.len() - 1`): `true` when
    /// the separator run carried `--`+ (requiring khinsiann `--`), `false` for
    /// a plain `-` or TPS Space (matching `-`, space, or `--`).
    pub khinsiann_after: Vec<bool>,
}

impl AbbrevSegments {
    fn syllable_count_bounds(&self) -> (usize, usize) {
        self.parts.iter().fold((0, 0), |(min, max), part| {
            let (pmin, pmax) = part.syllable_bounds();
            (min + pmin, max + pmax)
        })
    }

    fn tps_syllable_count(&self) -> Option<usize> {
        self.parts.iter().try_fold(0usize, |sum, part| {
            let count = match part {
                AbbrevSegment::Unit(unit) => (unit.chars().count() == 1).then_some(1)?,
                AbbrevSegment::Cluster(cluster) => {
                    let count = cluster.chars().count();
                    (count >= 2).then_some(count)?
                }
            };
            sum.checked_add(count)
        })
    }
}

/// Parsed query for [`fetch_abbrev_candidates`]: the `*-abbrev:` FST key plus
/// optional leading-boundary and per-segment filters for separated or
/// leading-hyphen TL/POJ and TPS inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbbrevQuery {
    /// Full `*-abbrev:` FST key looked up in `prefix_index`.
    pub fst_key: String,
    /// Boundary-0 constraint before the first syllable.
    pub leading: AbbrevLeadingBoundary,
    /// Per-segment filters for separated TL/POJ or TPS inputs, if any.
    pub segments: Option<AbbrevSegments>,
}

impl AbbrevQuery {
    /// Unhyphenated abbreviation query with no leading-hyphen constraint.
    pub fn unhyphenated(fst_key: impl Into<String>) -> Self {
        Self {
            fst_key: fst_key.into(),
            leading: AbbrevLeadingBoundary::Absent,
            segments: None,
        }
    }

    pub(super) fn needs_reading_check(&self) -> bool {
        self.leading == AbbrevLeadingBoundary::Plain || self.segments.is_some()
    }

    /// Whether a canonical TL reading (`record.tl`, `custom_search_reading` /
    /// `custom_tps_reading`, or `learned.canonical_tl`) satisfies this query's
    /// leading boundary-0 polarity, per-chunk leading units/clusters, syllable
    /// count, and `--` khinsiann boundaries under `mode`.
    pub fn admits_tl_reading(&self, tl_reading: &str, mode: phonetics::InputMode) -> bool {
        if self.leading == AbbrevLeadingBoundary::Plain
            && phonetics::reading_opens_khinsiann(tl_reading)
        {
            return false;
        }
        let Some(segments) = &self.segments else {
            return true;
        };
        let needs_khinsiann = segments.khinsiann_after.iter().any(|&req| req);
        if needs_khinsiann && !tl_reading.contains("--") {
            return false;
        }
        let mut khinsiann_flags: Option<Vec<bool>> = None;
        let mut on_boundary = |chunk_idx: usize, next_syll_idx: usize| {
            if !segments
                .khinsiann_after
                .get(chunk_idx)
                .copied()
                .unwrap_or(false)
            {
                return true;
            }
            let flags = khinsiann_flags
                .get_or_insert_with(|| phonetics::tl_syllable_khinsiann_flags(tl_reading));
            flags.get(next_syll_idx).copied().unwrap_or(false)
        };
        let total_syllables = match mode {
            phonetics::InputMode::Tl | phonetics::InputMode::Poj => {
                let eval_reading: std::borrow::Cow<'_, str> = if mode == phonetics::InputMode::Poj {
                    let (min, max) = segments.syllable_count_bounds();
                    let count = phonetics::abbrev_syllable_count(tl_reading);
                    if !(min..=max).contains(&count) {
                        return false;
                    }
                    std::borrow::Cow::Owned(phonetics::api::tl_display_to_poj_display(tl_reading))
                } else {
                    std::borrow::Cow::Borrowed(tl_reading)
                };
                phonetics::matches_abbrev_chunks(
                    &eval_reading,
                    segments.parts.iter().map(AbbrevSegment::as_chunk),
                    &mut on_boundary,
                )
            }
            phonetics::InputMode::Tps => {
                let Some(expected) = segments.tps_syllable_count() else {
                    return false;
                };
                if phonetics::tps_syllable_count(tl_reading) != expected {
                    return false;
                }
                phonetics::matches_tps_abbrev_chunks(
                    tl_reading,
                    segments.parts.iter().map(AbbrevSegment::as_chunk),
                    &mut on_boundary,
                )
            }
            phonetics::InputMode::Sh | phonetics::InputMode::English => return false,
        };
        let Some(total_syllables) = total_syllables else {
            return false;
        };
        if let Some(flags) = khinsiann_flags {
            if flags.len() != total_syllables {
                return false;
            }
        }
        true
    }
}

/// Whole-buffer abbreviation lookup — dictionary rows indexed under
/// `query.fst_key` in the abbreviation family (`tl-abbrev:ss` → 鎖匙 `só-sî`,
/// `tl-abbrev:kip` filtered by `k-i-p` → 教育部 `kàu-io̍k-pōo`,
/// `tps-abbrev:ㄙㄒ` → 鎖匙, `tps-abbrev:ㄍㄧㄅ` filtered by `ㄍ ㄧ ㄅ` → 教育部;
/// `create_fst.py` emits one `*-abbrev:` key per ≥ 2-syllable row,
/// `dictionary/common/abbrev.py`). `behavioral-invariants.md` §46.
///
/// The family tag owns the joined leading-unit key; when `query` carries a
/// leading boundary-0 constraint or per-segment boundaries (`AbbrevQuery`),
/// hydrated dictionary, custom, and learned readings are filtered by
/// [`AbbrevQuery::admits_tl_reading`] (bypassing the phonetic [`TonePin`]).
/// Caller gate: `composing::shadow::abbrev_query`.
///
/// Per row: source `filter`, reading check, then `record_to_candidate` with
/// [`COVERAGE_KIND_ABBREV`] at `consumed_span = (0, raw_len)`;
/// `syllable_count` stays the record's (鎖匙 = 2). Sorted by the same
/// [`CandidateSortKey`]; **uncapped** — the caller excludes rows already on
/// screen (`retain_absent_from`) and collapses duplicate visible Hanji when
/// plain-Hanji display is active, without truncating the abbreviation block.
/// A custom entry, or a learned phrase the store
/// matched (`ctx.abbreviated_learned` / `ctx.learned`), whose abbreviation face
/// matches `query` joins the block the same way (`merge_user_abbreviations`);
/// the phonetic fetches never offer it on an acronym. Hydration is
/// uncapped: `tl-abbrev:tt` resolves ~8.5k rowids and a rank-blind cap in
/// rowid order would drop the frequent words the sort exists to surface.
///
/// [`CandidateSortKey`]: ranking::CandidateSortKey
/// [`TonePin`]: super::TonePin
pub fn fetch_abbrev_candidates(
    query: &AbbrevQuery,
    raw_len: u32,
    ctx: &ContinuousFetchCtx<'_>,
) -> Vec<RawCandidate> {
    let filter = Filter::from_enabled_bitmask(ctx.enabled_sources_bitmask);
    // A TPS key answers every reading of the pressed keys (§35): the
    // auto-correct writes the second initial of `ㄉㄋ` (電腦) as `ㄣ`. Every
    // glyph of the buffer opens a syllable, so there is no Final-only slot.
    let rowids: Vec<u32> = if crate::tps_pattern::has_ambiguous_glyph(&query.fst_key) {
        ctx.prefix_index
            .lookup_exact_tps_readings(&query.fst_key, &[])
            .into_iter()
            .map(|(_, rowid, _)| rowid)
            .collect()
    } else {
        ctx.prefix_index.lookup_exact(&query.fst_key)
    };
    let mut out: Vec<RawCandidate> = Vec::with_capacity(rowids.len());
    for rowid in rowids {
        let Some(record) = ctx.dict.record(rowid) else {
            continue;
        };
        if !DictionaryReader::passes_filter(record.bitmask, record.kautian_subtag, &filter) {
            continue;
        }
        if query.needs_reading_check() && !query.admits_tl_reading(&record.tl, ctx.mode) {
            continue;
        }
        let effective = DictionaryReader::effective_source_bitmask(
            record.bitmask,
            record.kautian_subtag,
            &filter,
        );
        out.push(record_to_candidate(
            record,
            effective,
            (0, raw_len),
            ctx.freq_map,
            ctx.now_ms,
            ctx.context,
            COVERAGE_KIND_ABBREV,
        ));
    }
    merge_user_abbreviations(&mut out, query, raw_len, ctx);
    dedupe_by_roman_hanji_span(&mut out, ctx.khinsiann_in_hanji, ctx.han_lo_in_word_joiner);
    super::han_lo::add_roman_twins(&mut out, ctx);
    sort_by_candidate_key(out, raw_len, RawCandidate::rank_facts)
}
