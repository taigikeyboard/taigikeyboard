//! `DictionaryReader` — TKDB mmap reader.
//!
//! Binary format (little-endian; canonical spec: `docs/engine/binary-format.md`):
//!     Header: "TKDB" (4) || version u32 || count u32 || build_ts u32
//!             || tokens u64 || vocabulary u64 || alpha f64
//!             || discount f64 || bigram_words u32 || bigram_pairs u32 (56 bytes, v6+)
//!     Offset table: count × u32 (absolute byte offset to each record)
//!     Bigram section (v7): word_of_record count × u32
//!                          || words W × (pair_start u32 || pair_len u32 || total u32)
//!                          || pairs P × u32 (next_word 18 bits || count 14 bits)
//!     Records: bitmask u16 || frequency u32 || hanzi_len u8 || tl_len u8
//!              || syllable_count u8 || kautian_subtag u16 || walker_cost u16
//!              || hanji || tl
//!
//! `syllable_count` is the number of TL syllables in the entry, range 1..=4
//! (capped by `MAX_SYLLABLES` at builder side). `kautian_subtag` (v3) is the
//! per-row kautian subcollection provenance (0 for non-kautian rows).
//! `walker_cost` (v4) is the walker model's −ln p in milli-nats
//! (`dictionary/build/walker_lm.py`). The bigram section (v6, packed pairs since v7) holds the
//! walker's cross-word pair counts per model word `(hanji, tl_num)`
//! (`docs/architecture/bigram-lm-roadmap.md` D6).
//!
//! `lookup` accesses by 1-based rowid. `passes_filter` is the 4-layer
//! (variant excl → khiin excl → kautian-subcollection gate → source-OR)
//! filter. dev (bit 10) is a normal toggleable source in the source-OR
//! mask (dictionary-supplement-file toggle, default on), no longer an unconditional floor.

use mmap_host::MmapHandle;

use crate::error::LexiconError;
use crate::syllable_faces::SyllableFaces;
use crate::walker_model::WalkerModel;

const MAGIC: &[u8; 4] = b"TKDB";
/// magic(4) + version(4) + count(4) + build_timestamp(4) — every version's
/// layout, read before the version check.
const COMMON_HEADER_SIZE: usize = 16;
/// [`COMMON_HEADER_SIZE`] + model metadata: tokens(8) + vocabulary(8) + alpha(8)
/// + bigram discount(8) + bigram word count(4) + bigram pair count(4).
const HEADER_SIZE: usize = COMMON_HEADER_SIZE + 4 * 8 + 2 * 4;
const SUPPORTED_VERSION: u32 = 7;
/// `word_of_record` value of a record whose model word is in no pair.
/// Mirrors `dictionary/build/create_dictionary_bin.py` (`NO_BIGRAM_WORD`).
const NO_BIGRAM_WORD: u32 = u32::MAX;
/// pair_start(4) + pair_len(4) + total(4).
const BIGRAM_WORD_SIZE: usize = 12;
/// One u32: the next word's id above [`BIGRAM_COUNT_BITS`], the pair count below.
const BIGRAM_PAIR_SIZE: usize = 4;
/// Mirrors `dictionary/build/create_dictionary_bin.py` (`BIGRAM_COUNT_BITS`); the
/// writer fails the build on an id or count that does not fit.
const BIGRAM_COUNT_BITS: u32 = 14;
/// bitmask(2) + frequency(4) + hanzi_len(1) + tl_len(1) + syllable_count(1)
/// + kautian_subtag(2) + walker_cost(2).
const RECORD_FIXED_PREFIX: usize = 13;

/// `DictionaryRecord::walker_cost` of a record that is not a dictionary word
/// (a learned phrase): no corpus probability, so the walker's user-entry cost
/// cap prices it (E1 plan D2). Defined by the sort that orders on it.
pub use ranking::WALKER_COST_UNPRICED;

/// `rowid` of a record or candidate that is not a `dictionary.bin` row
/// (custom, learned, the walker's slot-0 synth, the literal roman row):
/// rowids are 1-based, so it never names a record or a bigram word.
pub const NO_ROWID: u32 = 0;

/// Bit positions for the 12-source bitmask. Mirrors
/// `dictionary/common/source_bits.py::SOURCE_BITS` (positions 0-11) +
/// `IS_VARIANT_BIT` at bit 12. Drift causes silent filter divergence.
pub const KAUTIAN_BIT: u16 = 1 << 0;
/// iTaigi.
pub const ITAIGI_BIT: u16 = 1 << 2;
/// Taiwan plant names.
pub const SITBUT_BIT: u16 = 1 << 3;
/// The Taiwanese–Mandarin dictionary (Taihoa).
pub const TAIHOA_BIT: u16 = 1 << 4;
/// The Taiwanese–Japanese dictionary (Taijit).
pub const TAIJIT_BIT: u16 = 1 << 5;
/// Bit flag for the Khiin dictionary source.
pub const KHIIN_BIT: u16 = 1 << 9;
/// Supplementary Word List (`dictionary/supplementary/dev`).
pub const DEV_BIT: u16 = 1 << 10;
/// LKK Han-Lo Recommended Characters (`dictionary/supplementary/lkk`).
pub const LKK_BIT: u16 = 1 << 11;
/// Bit flag marking variant entries (`IS_VARIANT_BIT`).
pub const VARIANT_BIT: u16 = 1 << 12;

/// kautian subcollection subtag (dictionary.bin v3) — a SEPARATE u16 per
/// record (NOT part of `bitmask`) recording which subcollections a kautian
/// row belongs to. Mirrors
/// `dictionary/common/source_bits.py::encode_kautian_subtag`: bit 0 = main,
/// bits 1..=10 = accent_mask (10 dialect columns), bit 11 = name, bit 12 =
/// alt_reading (又唸作); bits 13-15 reserved. Reserved bits are masked off on
/// read so a future writer cannot corrupt the filter AND.
pub const KAUTIAN_SUBTAG_USED_MASK: u16 = (1 << (KAUTIAN_SUBTAG_ALT_READING_BIT + 1)) - 1;
/// Subtag bit positions (mirror `source_bits.py::KAUTIAN_SUBTAG_*`). The
/// ENCODE side (`dictionary_filters::dictionary_filter_bitmask`) packs the wire enable
/// mask from these so the subcollection bit layout lives in Rust only.
pub const KAUTIAN_SUBTAG_MAIN_BIT: u16 = 0;
/// Starting bit shift for the 10 Kautian dialect-accent flags in `kautian_subtag`.
pub const KAUTIAN_SUBTAG_ACCENT_SHIFT: u16 = 1;
/// Number of Kautian dialect-accent bits in `kautian_subtag`.
pub const KAUTIAN_SUBTAG_ACCENT_COUNT: usize = 10;
/// Bit index for Kautian proper-name entries in `kautian_subtag`.
pub const KAUTIAN_SUBTAG_NAME_BIT: u16 = 11;
/// Bit index for Kautian alternate-reading entries in `kautian_subtag`.
pub const KAUTIAN_SUBTAG_ALT_READING_BIT: u16 = 12;

/// Layout: the user's kautian subcollection ENABLE bits ride the high region
/// of `enabled_sources_bitmask` (u32): bits 14..=26 = enable mask in the SAME
/// 13-bit layout as the subtag, so the filter test is one AND. Bit 13 is
/// unused (it was the "gate active" sentinel; every shell now sends the
/// subcollection toggles). `u32::MAX` (the all-enabled sentinel) carries every
/// enable bit; a mask from `dictionary_filter_bitmask` never equals it.
pub const WIRE_KAUTIAN_SUBCOLL_SHIFT: u32 = 14;
/// Unshifted 13-bit mask matching the Kautian subcollection enable bits in `enabled_sources_bitmask`.
pub const WIRE_KAUTIAN_SUBCOLL_MASK: u32 = KAUTIAN_SUBTAG_USED_MASK as u32;

/// One decoded record from `dictionary.bin` (or synthesized for a learned phrase).
#[derive(Debug, Clone)]
pub struct DictionaryRecord {
    /// 1-based rowid this record was read at; `0` for synthetic records outside `dictionary.bin`.
    pub rowid: u32,
    /// Source-attribution bitmask (13 bits: 12 source bits + the variant-marker bit).
    pub bitmask: u16,
    /// Selection frequency, used for candidate ranking (DESC).
    pub frequency: u32,
    /// Optional Hanji text (`None` for romanization-only entries).
    pub hanji: Option<String>,
    /// Canonical TL romanization stored in `dictionary.bin`.
    pub tl: String,
    /// Number of TL syllables in this entry (`1..=4`).
    pub syllable_count: u8,
    /// Kautian subcollection provenance bitmask (`0` for non-Kautian rows).
    pub kautian_subtag: u16,
    /// Walker model cost (`-ln p * 1000` in milli-nats) in the segmented corpus.
    pub walker_cost: u16,
}

/// One previous word's continuations, behind the walker's conditional
/// `p(next | previous)` (`docs/architecture/bigram-lm-roadmap.md` D6),
/// `taigi_typing` held out. Resolved once per previous edge; each next
/// candidate is then one [`DictionaryReader::bigram_pair_count`] probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BigramContinuations {
    /// `C(previous)` = Σ of the previous word's continuation counts (> 0).
    pub total: u32,
    /// `N(previous)` = number of distinct continuations (> 0).
    pub distinct: u32,
    // Index of the word's first pair; `pair_start + distinct ≤ P` (checked).
    pair_start: u32,
}

/// Memory-mapped reader for `dictionary.bin` (TKDB v7 records, walker model metadata, and bigram table).
pub struct DictionaryReader {
    handle: MmapHandle,
    record_count: u32,
    build_timestamp: u32,
    walker_model: WalkerModel,
    bigram_word_count: u32,
    bigram_pair_count: u32,
    // Section offsets, from the header counts once `open` bounds-checked them.
    word_of_record_start: usize,
    bigram_words_start: usize,
    bigram_pairs_start: usize,
    records_start: usize,
    syllable_faces: SyllableFaces,
}

impl std::fmt::Debug for DictionaryReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DictionaryReader")
            .field("record_count", &self.record_count)
            .field("build_timestamp", &self.build_timestamp)
            .finish()
    }
}

/// Decoded source, variant, Khiin, and Kautian-subcollection filter flags.
#[derive(Debug, Clone, Copy)]
pub struct Filter {
    /// All variant entries excluded when false.
    pub variant: bool,
    /// Khiin source excluded when false.
    pub khiin: bool,
    /// All sources enabled when true (skips per-source mask check).
    pub all_enabled: bool,
    /// Per-source enable bitmask (12 bits, low-order = source bit).
    pub enabled_mask: u16,
    /// Enabled kautian subcollections — 13-bit mask, SAME layout as the record
    /// subtag (`main | accent[10] | name | alt_reading`).
    pub kautian_subcoll_mask: u16,
}

impl Filter {
    /// Whether one of a record's sources is switched on.
    pub fn admits_sources(&self, source_bitmask: u16) -> bool {
        self.all_enabled || source_bitmask & self.enabled_mask != 0
    }

    /// Decode a single 32-bit `enabled_sources_bitmask` (the wire format
    /// every platform sends) into the 3-axis filter. Variant + khiin gates
    /// ride bits 12 + 9 of the same mask; bits 0..=11 carry per-source
    /// enables. `u32::MAX` is the "all sources enabled" sentinel that
    /// short-circuits the per-source mask check inside
    /// [`DictionaryReader::passes_filter`].
    /// Pinned by `INVARIANT_LEX_FILTER_BITMASK` in `tests/parity.rs`; the
    /// layout must stay byte-identical to the platform encoders.
    pub fn from_enabled_bitmask(enabled_sources_bitmask: u32) -> Self {
        Self {
            variant: (enabled_sources_bitmask & (1 << 12)) != 0,
            khiin: (enabled_sources_bitmask & (1 << 9)) != 0,
            all_enabled: enabled_sources_bitmask == u32::MAX,
            enabled_mask: (enabled_sources_bitmask & 0x0FFF) as u16,
            kautian_subcoll_mask: ((enabled_sources_bitmask >> WIRE_KAUTIAN_SUBCOLL_SHIFT)
                & WIRE_KAUTIAN_SUBCOLL_MASK) as u16,
        }
    }
}

impl DictionaryReader {
    /// Opens `dictionary.bin` read-only and validates the TKDB v6 header and section bounds.
    pub fn open(path: &std::path::Path) -> Result<Self, LexiconError> {
        let handle = MmapHandle::open_readonly(path).map_err(|source| LexiconError::Mmap {
            path: path.display().to_string(),
            source,
        })?;
        let bytes = handle.as_slice();
        if bytes.len() < COMMON_HEADER_SIZE {
            return Err(LexiconError::InvalidBinary(format!(
                "dictionary.bin: file too small ({} < {COMMON_HEADER_SIZE})",
                bytes.len(),
            )));
        }
        if &bytes[..4] != MAGIC {
            return Err(LexiconError::InvalidBinary(
                "dictionary.bin: TKDB magic mismatch".into(),
            ));
        }
        let version = u32::from_le_bytes(bytes[4..8].try_into().expect("4 bytes"));
        if version != SUPPORTED_VERSION {
            let detail = if (1..SUPPORTED_VERSION).contains(&version) {
                format!(
                    "dictionary.bin: unsupported version {version} (expected {SUPPORTED_VERSION}; \
                     v1/v2/v3/v4/v5/v6→v7 binary layouts are not compatible — rebuild dictionary.bin via \
                     `make dict` then redeploy artifacts in lockstep)"
                )
            } else {
                format!(
                    "dictionary.bin: unsupported version {version} (expected {SUPPORTED_VERSION})"
                )
            };
            return Err(LexiconError::InvalidBinary(detail));
        }
        if bytes.len() < HEADER_SIZE {
            return Err(LexiconError::InvalidBinary(
                "dictionary.bin: model metadata header truncated".into(),
            ));
        }
        let count = u32::from_le_bytes(bytes[8..12].try_into().expect("4 bytes"));
        let build_timestamp = u32::from_le_bytes(bytes[12..16].try_into().expect("4 bytes"));
        let walker_model = WalkerModel::new(
            u64::from_le_bytes(bytes[16..24].try_into().expect("8 bytes")),
            u64::from_le_bytes(bytes[24..32].try_into().expect("8 bytes")),
            f64::from_le_bytes(bytes[32..40].try_into().expect("8 bytes")),
            f64::from_le_bytes(bytes[40..48].try_into().expect("8 bytes")),
        )?;
        let bigram_word_count = u32::from_le_bytes(bytes[48..52].try_into().expect("4 bytes"));
        let bigram_pair_count = u32::from_le_bytes(bytes[52..56].try_into().expect("4 bytes"));

        // One checked chain over the layout, so the stored offsets cannot overflow.
        let section_end = |start: usize, items: u32, size: usize| {
            (items as usize)
                .checked_mul(size)
                .and_then(|len| len.checked_add(start))
        };
        let word_of_record_start = section_end(HEADER_SIZE, count, 4).ok_or_else(|| {
            LexiconError::InvalidBinary("dictionary.bin: offset table too large".into())
        })?;
        if bytes.len() < word_of_record_start {
            return Err(LexiconError::InvalidBinary(format!(
                "dictionary.bin: offset table truncated ({} < {word_of_record_start})",
                bytes.len(),
            )));
        }
        let bigram_words_start = section_end(word_of_record_start, count, 4);
        let bigram_pairs_start = bigram_words_start
            .and_then(|start| section_end(start, bigram_word_count, BIGRAM_WORD_SIZE));
        let records_start = bigram_pairs_start
            .and_then(|start| section_end(start, bigram_pair_count, BIGRAM_PAIR_SIZE));
        let (Some(bigram_words_start), Some(bigram_pairs_start), Some(records_start)) =
            (bigram_words_start, bigram_pairs_start, records_start)
        else {
            return Err(LexiconError::InvalidBinary(
                "dictionary.bin: bigram section too large".into(),
            ));
        };
        if bytes.len() < records_start {
            return Err(LexiconError::InvalidBinary(format!(
                "dictionary.bin: bigram section truncated ({} < {records_start})",
                bytes.len(),
            )));
        }
        Ok(Self {
            handle,
            record_count: count,
            build_timestamp,
            walker_model,
            bigram_word_count,
            bigram_pair_count,
            word_of_record_start,
            bigram_words_start,
            bigram_pairs_start,
            records_start,
            syllable_faces: SyllableFaces::default(),
        })
    }

    /// The key faces of this dictionary's own readings, each syllable derived
    /// once per open dictionary.
    pub(crate) fn syllable_faces(&self) -> &SyllableFaces {
        &self.syllable_faces
    }

    /// The continuations of `previous_rowid`'s model word, so spellings of one
    /// word (`tshut--lâi` / `tshut-lâi`) share them. `None` when the record has
    /// no recorded continuation (`C = 0`): the walker keeps the word's own price there.
    /// Malformed section bytes also yield `None`.
    pub fn bigram_continuations(&self, previous_rowid: u32) -> Option<BigramContinuations> {
        let bytes = self.handle.as_slice();
        let word_pos =
            self.bigram_words_start + self.bigram_word(previous_rowid)? as usize * BIGRAM_WORD_SIZE;
        let pair_start = read_u32(bytes, word_pos)?;
        let distinct = read_u32(bytes, word_pos + 4)?;
        let total = read_u32(bytes, word_pos + 8)?;
        let in_table = pair_start
            .checked_add(distinct)
            .is_some_and(|end| end <= self.bigram_pair_count);
        (distinct > 0 && total > 0 && in_table).then_some(BigramContinuations {
            total,
            distinct,
            pair_start,
        })
    }

    /// `c(previous, next)` for `next_rowid`'s model word; 0 for a pair the
    /// corpus never saw, a next record in no pair, or malformed bytes.
    pub fn bigram_pair_count(&self, continuations: &BigramContinuations, next_rowid: u32) -> u32 {
        let Some(next) = self.bigram_word(next_rowid) else {
            return 0;
        };
        let bytes = self.handle.as_slice();
        // Binary search: a word's pairs are sorted by next word.
        let (mut lo, mut hi) = (
            continuations.pair_start,
            continuations.pair_start + continuations.distinct,
        );
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let pos = self.bigram_pairs_start + mid as usize * BIGRAM_PAIR_SIZE;
            let Some(pair) = read_u32(bytes, pos) else {
                return 0;
            };
            match (pair >> BIGRAM_COUNT_BITS).cmp(&next) {
                std::cmp::Ordering::Equal => return pair & ((1 << BIGRAM_COUNT_BITS) - 1),
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
            }
        }
        0
    }

    /// The record's bigram word id; `None` for an out-of-range rowid, a
    /// record in no pair, or an id beyond the word table.
    fn bigram_word(&self, rowid: u32) -> Option<u32> {
        if rowid == NO_ROWID || rowid > self.record_count {
            return None;
        }
        let pos = self.word_of_record_start + (rowid - 1) as usize * 4;
        let word = read_u32(self.handle.as_slice(), pos)?;
        (word != NO_BIGRAM_WORD && word < self.bigram_word_count).then_some(word)
    }

    /// Returns the number of records stored in `dictionary.bin`.
    pub fn record_count(&self) -> u32 {
        self.record_count
    }

    /// Returns the build timestamp recorded in the TKDB header.
    pub fn build_timestamp(&self) -> u32 {
        self.build_timestamp
    }

    /// Returns the unigram/bigram probability model loaded from the TKDB header.
    pub fn walker_model(&self) -> &WalkerModel {
        &self.walker_model
    }

    /// Read a record by 1-based rowid. Returns `None` if rowid is out of
    /// range or the record bytes are malformed.
    pub fn record(&self, rowid: u32) -> Option<DictionaryRecord> {
        if rowid == NO_ROWID || rowid > self.record_count {
            return None;
        }
        let bytes = self.handle.as_slice();
        let idx = (rowid - 1) as usize;
        let offset_pos = HEADER_SIZE + idx * 4;
        let record_offset = read_u32(bytes, offset_pos)? as usize;
        let record_end = if (idx + 1) < (self.record_count as usize) {
            read_u32(bytes, offset_pos + 4)? as usize
        } else {
            bytes.len()
        };
        if record_offset < self.records_start
            || record_end <= record_offset
            || record_end > bytes.len()
            || record_offset + RECORD_FIXED_PREFIX > record_end
        {
            return None;
        }
        let mut pos = record_offset;
        let bitmask = u16::from_le_bytes(bytes[pos..pos + 2].try_into().ok()?);
        pos += 2;
        let frequency = u32::from_le_bytes(bytes[pos..pos + 4].try_into().ok()?);
        pos += 4;
        let hanzi_len = bytes[pos] as usize;
        pos += 1;
        let tl_len = bytes[pos] as usize;
        pos += 1;
        let syllable_count = bytes[pos];
        pos += 1;
        // v3: kautian subcollection subtag (2 bytes). The RECORD_FIXED_PREFIX
        // bound checked above guarantees these 2 bytes are in range. Reserved
        // bits (13-15) are masked off so they can never affect the filter AND.
        let kautian_subtag =
            u16::from_le_bytes(bytes[pos..pos + 2].try_into().ok()?) & KAUTIAN_SUBTAG_USED_MASK;
        pos += 2;
        // v4: walker cost (2 bytes), inside the same RECORD_FIXED_PREFIX bound.
        let walker_cost = u16::from_le_bytes(bytes[pos..pos + 2].try_into().ok()?);
        pos += 2;
        if pos + hanzi_len + tl_len > record_end {
            return None;
        }
        let hanji = if hanzi_len == 0 {
            None
        } else {
            std::str::from_utf8(&bytes[pos..pos + hanzi_len])
                .ok()
                .map(str::to_string)
        };
        if hanzi_len > 0 && hanji.is_none() {
            return None;
        }
        pos += hanzi_len;
        let tl = std::str::from_utf8(&bytes[pos..pos + tl_len])
            .ok()?
            .to_string();

        Some(DictionaryRecord {
            rowid,
            bitmask,
            frequency,
            hanji,
            tl,
            syllable_count,
            kautian_subtag,
            walker_cost,
        })
    }

    /// kautian subcollection gate (DD6) — the SINGLE source of truth for both
    /// the filter (below) and the emitted `source_bitmask` (ranking tier) at
    /// every call site. When the kautian source is enabled AND this is a
    /// kautian-source row, the kautian bit (bit 0) is CLEARED unless at least
    /// one of the row's subcollections (main / accent / name / alt_reading) is enabled. Other
    /// source bits are never touched, so a multi-source row stays visible via
    /// its other sources and inherits the other source's ranking tier. Rows
    /// without the kautian bit pass through unchanged, and so does every row
    /// while the kautian source is off: the source-OR drops kautian-only rows
    /// then, and a multi-source row keeps its kautian ranking tier.
    pub fn effective_source_bitmask(
        record_bitmask: u16,
        record_subtag: u16,
        filter: &Filter,
    ) -> u16 {
        if (filter.enabled_mask & KAUTIAN_BIT) == 0 || (record_bitmask & KAUTIAN_BIT) == 0 {
            return record_bitmask;
        }
        if (record_subtag & filter.kautian_subcoll_mask) != 0 {
            record_bitmask
        } else {
            record_bitmask & !KAUTIAN_BIT
        }
    }

    /// Filter: variant exclusion → khiin exclusion → kautian subcollection gate
    /// → source-OR. `record_subtag` is `DictionaryRecord.kautian_subtag`
    /// (0 for non-kautian rows). The source-OR runs on the
    /// [`Self::effective_source_bitmask`] so a fully-disabled kautian row drops
    /// only its kautian contribution. dev (bit 10) is carried in
    /// `enabled_mask` like any other source.
    pub fn passes_filter(record_bitmask: u16, record_subtag: u16, filter: &Filter) -> bool {
        if !filter.variant && (record_bitmask & VARIANT_BIT) != 0 {
            return false;
        }
        if !filter.khiin && (record_bitmask & KHIIN_BIT) != 0 {
            return false;
        }
        // dev (bit 10) is a normal toggleable source carried in `enabled_mask`
        // — no longer an unconditional floor (dictionary-supplement-file toggle, default on).
        filter.admits_sources(Self::effective_source_bitmask(
            record_bitmask,
            record_subtag,
            filter,
        ))
    }
}

fn read_u32(bytes: &[u8], pos: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(pos..pos.checked_add(4)?)?.try_into().ok()?,
    ))
}

#[cfg(test)]
mod tests {
    //! kautian subcollection filter (v3) — pure-logic acceptance matrix
    //! driving `from_enabled_bitmask` / `effective_source_bitmask` /
    //! `passes_filter` via hand-built wire masks. Binary-layout round-trip
    //! lives in `tests/dictionary_reader_v4.rs`.
    use super::*;

    const TAIGITV: u16 = 1 << 1;

    // subtag / wire-subcoll shared 13-bit layout: bit 0 = main,
    // bits 1..=10 = accent, bit 11 = name, bit 12 = alt_reading.
    const SUB_MAIN: u16 = 1 << 0;
    const SUB_NAME: u16 = 1 << 11;
    fn sub_accent(i: u16) -> u16 {
        1u16 << (1 + i)
    }

    // Low source bits: kautian (0) + dev (10, always-on).
    const SRC_KAUTIAN_DEV: u32 = (1 << 0) | (1 << 10);

    /// Build an `enabled_sources_bitmask`: low source bits plus the
    /// subcollection enable mask in the high region.
    fn wire(source_bits: u32, subcoll_mask: u16) -> u32 {
        source_bits
            | (subcoll_mask as u32 & WIRE_KAUTIAN_SUBCOLL_MASK) << WIRE_KAUTIAN_SUBCOLL_SHIFT
    }

    #[test]
    fn from_enabled_bitmask_decodes_subcoll_high_bits() {
        // No high bits: mask 0, low-bit decode unaffected.
        let f = Filter::from_enabled_bitmask(SRC_KAUTIAN_DEV);
        assert_eq!(f.kautian_subcoll_mask, 0);
        assert_eq!(f.enabled_mask, (1 << 0) | (1 << 10));

        // main|name enabled.
        let f = Filter::from_enabled_bitmask(wire(SRC_KAUTIAN_DEV, SUB_MAIN | SUB_NAME));
        assert_eq!(f.kautian_subcoll_mask, SUB_MAIN | SUB_NAME);

        // u32::MAX → all_enabled + every subcollection bit.
        let f = Filter::from_enabled_bitmask(u32::MAX);
        assert!(f.all_enabled);
        assert_eq!(f.kautian_subcoll_mask, WIRE_KAUTIAN_SUBCOLL_MASK as u16);
    }

    #[test]
    fn effective_bitmask_passes_through_with_kautian_off() {
        // kautian source off: a multi-source row keeps its kautian tier bit
        // whatever the subcollection mask says.
        let f = Filter::from_enabled_bitmask(u32::from(TAIGITV));
        assert_eq!(
            DictionaryReader::effective_source_bitmask(KAUTIAN_BIT | TAIGITV, sub_accent(0), &f),
            KAUTIAN_BIT | TAIGITV
        );
    }

    #[test]
    fn effective_bitmask_drops_kautian_when_subcoll_disabled() {
        // Only main enabled; accent-only kautian row → kautian cleared.
        let f = Filter::from_enabled_bitmask(wire(SRC_KAUTIAN_DEV, SUB_MAIN));
        assert_eq!(
            DictionaryReader::effective_source_bitmask(KAUTIAN_BIT, sub_accent(0), &f),
            0
        );
        // Headword row (main set) survives.
        assert_eq!(
            DictionaryReader::effective_source_bitmask(KAUTIAN_BIT, SUB_MAIN, &f),
            KAUTIAN_BIT
        );
    }

    #[test]
    fn effective_bitmask_multi_source_keeps_other_source() {
        // DD6: kautian dropped, taigitv preserved.
        let f = Filter::from_enabled_bitmask(wire(SRC_KAUTIAN_DEV, SUB_MAIN));
        assert_eq!(
            DictionaryReader::effective_source_bitmask(KAUTIAN_BIT | TAIGITV, sub_accent(0), &f),
            TAIGITV
        );
    }

    #[test]
    fn effective_bitmask_non_kautian_untouched() {
        let f = Filter::from_enabled_bitmask(wire(SRC_KAUTIAN_DEV, SUB_MAIN));
        assert_eq!(
            DictionaryReader::effective_source_bitmask(TAIGITV, 0, &f),
            TAIGITV
        );
    }

    #[test]
    fn passes_filter_main_only_drops_accent_keeps_headword() {
        let f = Filter::from_enabled_bitmask(wire(SRC_KAUTIAN_DEV, SUB_MAIN));
        assert!(!DictionaryReader::passes_filter(
            KAUTIAN_BIT,
            sub_accent(0),
            &f
        ));
        assert!(DictionaryReader::passes_filter(KAUTIAN_BIT, SUB_MAIN, &f));
        // DD6: word that is BOTH headword AND accent stays visible via main.
        assert!(DictionaryReader::passes_filter(
            KAUTIAN_BIT,
            SUB_MAIN | sub_accent(0),
            &f
        ));
    }

    #[test]
    fn passes_filter_accent_enabled_matches_accent_row() {
        let f = Filter::from_enabled_bitmask(wire(SRC_KAUTIAN_DEV, sub_accent(3)));
        assert!(DictionaryReader::passes_filter(
            KAUTIAN_BIT,
            sub_accent(3),
            &f
        ));
        assert!(!DictionaryReader::passes_filter(
            KAUTIAN_BIT,
            sub_accent(0),
            &f
        ));
    }

    #[test]
    fn passes_filter_name_enabled_matches_name_row() {
        let f = Filter::from_enabled_bitmask(wire(SRC_KAUTIAN_DEV, SUB_NAME));
        assert!(DictionaryReader::passes_filter(KAUTIAN_BIT, SUB_NAME, &f));
        assert!(!DictionaryReader::passes_filter(KAUTIAN_BIT, SUB_MAIN, &f));
    }

    #[test]
    fn passes_filter_multi_source_disabled_kautian_survives_via_other() {
        // kautian + taigitv + dev enabled; only main subcollection on; row is
        // an accent-only kautian|taigitv entry → survives via taigitv (DD6).
        let src = (1 << 0) | (1 << 1) | (1 << 10);
        let f = Filter::from_enabled_bitmask(wire(src, SUB_MAIN));
        assert!(DictionaryReader::passes_filter(
            KAUTIAN_BIT | TAIGITV,
            sub_accent(0),
            &f
        ));
    }

    #[test]
    fn passes_filter_all_enabled_short_circuits() {
        let f = Filter::from_enabled_bitmask(u32::MAX);
        assert!(DictionaryReader::passes_filter(
            KAUTIAN_BIT,
            sub_accent(0),
            &f
        ));
    }
}
