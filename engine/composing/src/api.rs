//! Public façade for the composing crate. Defines `Engine`, `EngineState`,
//! `Phase`, `Intent`, and `ComposingError`. Implementation of state
//! transitions lives in `transition.rs`; this module is the stable surface
//! that `requests.rs` and external crates consume.

pub use crate::conversion::{Conversion, ConversionFrequency, ConvertedSegment};
use crate::handle::{ListContext, PendingSnapshot};
use crate::nailed::combined_display;
pub use crate::nailed::NailedSegment;
use crate::WordListStart;
use protos::engine::{AppConfig, ComposingResponse};
use thiserror::Error;

/// Composition phase. `Idle` means no preedit; every composition is
/// `Continuous { raw, caret, nailed }` (the v3.5.8 multi-segment state) from
/// its first keystroke — the former single-segment `Composing` phase only
/// ever lived between that keystroke and the platform's former `EnterContinuous`
/// (removed R12, 2026-10-01). A Continuous phase is never empty in both
/// `raw` and `nailed`.
///
/// `caret` is the editing position inside the pending `raw`: a UTF-8 byte
/// offset on a char boundary, `0..=raw.len()`. Every mutator edits there;
/// only `Intent::MoveCaret` (desktop navigation or mobile flick input)
/// moves it away from `raw.len()`. Under a conversion it is never inside a
/// converted word. It lives beside `raw` rather than on
/// `EngineState` so replacing the phase can never leave a stale offset.
///
/// `conversion` is the Hanji conversion of the pending `raw`
/// (`crate::conversion`), kept beside it for the same reason. Only a
/// mutation whose `AppConfig` asks for one (`hanji_conversion`) on a TPS
/// buffer stores it, so every TL / POJ and mobile composition carries `None`.
/// A request that does not ask for it is shown the glyphs even while the
/// state holds one. It changes what the preedit shows, never what a commit
/// writes.
///
/// **Model B (mainstream-aligned, see `docs/engine/continuous-commit-and-display.md`
/// §10):** `nailed` segments are **NOT** in the host document. The whole
/// composition — `Σ nailed[i].display_text` followed by the derived display
/// of the pending `raw` tail — lives in **one** marked / composing region
/// until a hard finalize (Enter / final-commit / external-suggestion commit).
/// A candidate tap *nails* a segment inside the composition; only a hard
/// finalize writes literal text to the document. Reset/abort clears the
/// whole region and drops all `nailed` (nothing was written).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    /// No active composition.
    Idle,
    /// Active multi-segment continuous composition.
    Continuous {
        /// Pending tail input not yet nailed into a segment.
        raw: String,
        /// UTF-8 byte offset of the editing caret inside `raw` (`0..=raw.len()`).
        caret: usize,
        /// Segments already committed into the marked composition region.
        nailed: Vec<NailedSegment>,
        /// Optional Hanji conversion over `raw` for TPS desktop preedit display.
        conversion: Option<Conversion>,
    },
}

/// One move of `Intent::MoveCaret`: a step left / right, or a jump to the
/// start / end of the pending tail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaretDirection {
    /// Move the caret one position to the left.
    Left,
    /// Move the caret one position to the right.
    Right,
    /// Jump to the start of the pending tail (`0`).
    Start,
    /// Jump to the end of the pending tail (`raw.len()`).
    End,
}

/// Which rendering of a pick the document gets — the wire `CommitScript`
/// minus `UNSPECIFIED`, which a commit is ignored under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitScript {
    /// What the output settings lead with (Enter / a tap).
    Lead,
    /// The other script of the lead (desktop Output the Other Script); a
    /// one-script pick writes its one script.
    Other,
    /// A §42 split Hanji cell.
    Hanji,
    /// A §42 split romanization cell.
    Roman,
}

/// One pick the engine counts on the R5 path — the triple each platform's
/// tap handler recorded itself: the canonical display text (the identity
/// sidechannel, never the document rendering), the canonical TL, and the
/// Hanji when the pick carried one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    /// Canonical display text used as the frequency identity key.
    pub display_text: String,
    /// Canonical TL reading of the picked candidate.
    pub canonical_tl: String,
    /// Optional Hanji text when the pick carried Hanji.
    pub hanji: Option<String>,
    /// The pick was a whole-buffer abbreviation row (`si` → 所以), counted
    /// apart from the word's reading picks ([`ListedAbbreviations`]).
    pub abbreviation: bool,
}

/// What a `FetchAtPos` list was built from: the pending tail, the segments
/// nailed before it, and the `ListingScope` (desktop TPS conversion anchor,
/// caret-scoped prefix `raw[..caret]`, or the last nailed segment).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListingBasis {
    raw: String,
    nailed: Vec<NailedSegment>,
    scope: ListingScope,
}

/// Which slice of `Phase::Continuous` a `FetchAtPos` lists and a
/// `CommitContinuous` picks against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ListingScope {
    /// Desktop TPS inline Hanji conversion (`AppConfig.hanji_conversion`, H4).
    Conversion(WordListStart),
    /// Standard continuous composing: the pending prefix `raw[..caret]`
    /// (empty list when `caret == 0` and nothing is nailed).
    CaretPrefix(usize),
    /// Standard continuous composing at `caret == 0` with segments nailed:
    /// the last nailed segment's `raw_text` alone (in-composition reselection).
    LastNailedSegment,
}

impl ListingScope {
    /// Resolves the active scope of `phase` under `config`; `None` when idle.
    pub(crate) fn of(phase: &Phase, config: &AppConfig) -> Option<Self> {
        let Phase::Continuous {
            raw,
            caret,
            nailed,
            conversion,
        } = phase
        else {
            return None;
        };
        if let Some(start) =
            crate::conversion::word_list_start(nailed, raw, *caret, conversion.as_ref(), config)
        {
            return Some(Self::Conversion(start));
        }
        if *caret == 0 && !nailed.is_empty() {
            Some(Self::LastNailedSegment)
        } else {
            Some(Self::CaretPrefix(*caret))
        }
    }
}

impl ListingBasis {
    /// The basis a list of `phase` is built from under `config`; `None` when
    /// idle (nothing is listed).
    pub(crate) fn of(phase: &Phase, config: &AppConfig) -> Option<Self> {
        let (raw, nailed) = Self::tail(phase)?;
        let scope = ListingScope::of(phase, config)?;
        Some(Self {
            raw: raw.to_owned(),
            nailed: nailed.to_vec(),
            scope,
        })
    }

    /// Whether a list of `phase` under `config` is built from this basis —
    /// [`of`](Self::of) compared without building one.
    pub(crate) fn matches(&self, phase: &Phase, config: &AppConfig) -> bool {
        Self::tail(phase).is_some_and(|(raw, nailed)| self.raw == raw && self.nailed == nailed)
            && ListingScope::of(phase, config) == Some(self.scope)
    }

    /// Deterministic non-zero 63-bit FNV-1a fingerprint of this basis (`raw`,
    /// every `NailedSegment` field matched by [`matches`](Self::matches), and
    /// `scope`). Bit 63 stays clear so the value stays positive in Kotlin
    /// signed `Long`, Swift `UInt64`, and Rust `u64`.
    pub(crate) fn token(&self) -> u64 {
        const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const PRIME: u64 = 0x0100_0000_01b3;
        fn feed_byte(h: &mut u64, b: u8) {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(PRIME);
        }
        fn feed_u64(h: &mut u64, v: u64) {
            for b in v.to_le_bytes() {
                feed_byte(h, b);
            }
        }
        fn feed_str(h: &mut u64, s: &str) {
            feed_u64(h, s.len() as u64);
            for b in s.as_bytes() {
                feed_byte(h, *b);
            }
        }
        fn feed_opt_str(h: &mut u64, s: Option<&str>) {
            match s {
                Some(s) => {
                    feed_byte(h, 1);
                    feed_str(h, s);
                }
                None => feed_byte(h, 0),
            }
        }

        let mut h = OFFSET;
        feed_str(&mut h, &self.raw);
        feed_u64(&mut h, self.nailed.len() as u64);
        for seg in &self.nailed {
            let NailedSegment {
                display_text,
                canonical_text,
                raw_text,
                association_tl,
                hanji,
                raw_span,
                syllable_count,
                is_picked,
                picked_while_paused,
            } = seg;
            feed_str(&mut h, display_text);
            feed_str(&mut h, canonical_text);
            feed_str(&mut h, raw_text);
            feed_str(&mut h, association_tl);
            feed_opt_str(&mut h, hanji.as_deref());
            feed_u64(&mut h, raw_span.0 as u64);
            feed_u64(&mut h, raw_span.1 as u64);
            feed_byte(&mut h, *syllable_count);
            feed_byte(&mut h, u8::from(*is_picked));
            feed_byte(&mut h, u8::from(*picked_while_paused));
        }
        match self.scope {
            ListingScope::Conversion(WordListStart::InTail(start)) => {
                feed_byte(&mut h, 1);
                feed_u64(&mut h, start as u64);
            }
            ListingScope::Conversion(WordListStart::LastNailed) => {
                feed_byte(&mut h, 2);
            }
            ListingScope::CaretPrefix(caret) => {
                feed_byte(&mut h, 3);
                feed_u64(&mut h, caret as u64);
            }
            ListingScope::LastNailedSegment => {
                feed_byte(&mut h, 4);
            }
        }
        (h & 0x7fff_ffff_ffff_ffff).max(1)
    }

    /// Where a list of `phase` starts under `config`
    /// ([`crate::conversion::word_list_start`]); `None` when idle or outside a
    /// TPS Hanji conversion.
    pub(crate) fn start_of(phase: &Phase, config: &AppConfig) -> Option<WordListStart> {
        match phase {
            Phase::Continuous {
                raw,
                caret,
                nailed,
                conversion,
            } => {
                crate::conversion::word_list_start(nailed, raw, *caret, conversion.as_ref(), config)
            }
            Phase::Idle => None,
        }
    }

    /// The pending tail and the segments nailed before it; `None` when idle.
    fn tail(phase: &Phase) -> Option<(&str, &[NailedSegment])> {
        match phase {
            Phase::Continuous { raw, nailed, .. } => Some((raw, nailed)),
            Phase::Idle => None,
        }
    }
}

/// The whole-buffer abbreviation rows a `FetchAtPos` listed (§46) — the
/// candidates with `COVERAGE_KIND_ABBREV`, custom-dictionary ones included —
/// and the basis they were listed for.
///
/// A fetch changes no composing state; it only records these rows beside it
/// (`Engine::remember_listing`, through `EngineHandle::remember_listing`
/// re-checked under the mutex for a fetch answered from a clone) for the pick
/// that follows to count itself by (`Usage::abbreviation`). A record is kept
/// only when it was built from the state the engine holds now — a fetch
/// answered from an older copy (a worker-thread fetch landing after the next
/// keystroke, or one from an older generation) is dropped — and a matching
/// one always replaces the record, an empty one included.
///
/// A pick is an abbreviation pick only when it names one of these rows under
/// the same basis (`transition::commit_continuous`); a row the list showed as
/// a reading (a full or prefix row of the same word, whose abbreviation twin
/// the list dropped, `continuous::assemble`) is not here, so its pick counts
/// where that row ranks. No record for the state the pick is made in (no
/// fetch, a new generation) counts a reading pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedAbbreviations {
    basis: ListingBasis,
    /// `(consumed span end, display text, canonical TL)` per row — the end
    /// in the coordinates a pick's `consumed_bytes` uses (the spans the
    /// fetch answered).
    rows: Vec<(u32, String, String)>,
}

impl ListedAbbreviations {
    pub(crate) fn new(basis: ListingBasis, rows: Vec<(u32, String, String)>) -> Self {
        Self { basis, rows }
    }

    /// Whether a pick of `(display_text, canonical_tl)` ending at
    /// `consumed_bytes`, made in `phase`, names a listed abbreviation row.
    pub(crate) fn lists(
        &self,
        phase: &Phase,
        config: &AppConfig,
        consumed_bytes: usize,
        display_text: &str,
        canonical_tl: &str,
    ) -> bool {
        self.basis.matches(phase, config)
            && self.rows.iter().any(|(end, display, tl)| {
                *end as usize == consumed_bytes && display == display_text && tl == canonical_tl
            })
    }
}

impl Phase {
    /// Pending-tail display form rendered through the derived-display chain
    /// (POJ doubletap → tone marks → nasal-case adjust; TPS pass-through).
    /// For `Phase::Continuous` this is strictly the pending `raw` tail, not
    /// the original keystroke history nor the nailed prefix; for
    /// `Phase::Idle` it is the empty string.
    ///
    /// **Model B (§10):** this is **no longer the composing-buffer surface** —
    /// it is one internal *component* of it. The composing buffer the host
    /// renders is [`Phase::composing_display`] (`Σ nailed.display_text` +
    /// this pending-tail form). `raw_input` remains the still-editable raw
    /// tail used by span-local candidate fetch and by callers that need the
    /// pending-only form.
    ///
    /// User-typed hyphens are preserved as conversion boundaries (the
    /// derived-display chain splits on `-` for tone-mark application); the
    /// engine does NOT validate whether each chunk is a real syllable, and
    /// does NOT auto-insert hyphens. See §10.2 amendment 2026-05-13.
    pub fn raw_input(&self, config: &AppConfig) -> String {
        match self {
            Phase::Idle => String::new(),
            Phase::Continuous { raw, .. } => crate::derived::derived_display(raw, config),
        }
    }

    /// The composing-buffer surface the host renders in its single
    /// marked / composing region (`docs/engine/continuous-commit-and-display.md`
    /// §10.2 / §10.4 invariant I1, Model B) — except while a Hanji
    /// `conversion` is shown, when the preedit carries the converted tail
    /// and this stays the text a commit writes.
    ///
    /// - `Idle` → empty string.
    /// - `Continuous { raw, nailed, .. }` → `Σ nailed[i].display_text`
    ///   concatenated with the derived display of the pending `raw` tail.
    ///   Nailed segments are **not** in the document; they are part of the
    ///   marked region until a hard finalize.
    ///
    /// §10.2 segmented-spacing contract: adjacent pieces (nailed segments,
    /// and the nailed prefix ↔ pending tail) are joined by a single space
    /// when both meeting edges are romanization (or `output_both_scripts`
    /// annotates every pick in brackets); Hanji, Bopomofo, and Hanji↔roman
    /// script transitions join with no separator. See
    /// [`has_word_space_boundary_with_han_lo`] / [`nailed_prefix`]. This is the exact
    /// string a hard finalize (Enter / final-commit) writes to the
    /// document, so the separator policy applies identically there.
    ///
    /// [`has_word_space_boundary_with_han_lo`]: crate::nailed::has_word_space_boundary_with_han_lo
    /// [`nailed_prefix`]: crate::nailed::nailed_prefix
    ///
    /// Public only for `tests/raw_input_pending_tail.rs`.
    #[doc(hidden)]
    pub fn composing_display(&self, config: &AppConfig) -> String {
        match self {
            Phase::Idle => String::new(),
            Phase::Continuous { raw, nailed, .. } => combined_display(nailed, raw, config),
        }
    }
}

/// Engine state — the platform no longer shadows this.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineState {
    /// Current composition phase (`Idle` or `Continuous`).
    pub phase: Phase,
    /// Two-slot auto-space provenance FSM state (D9).
    pub(crate) auto_space: crate::auto_space::AutoSpaceState,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            auto_space: crate::auto_space::AutoSpaceState::default(),
        }
    }
}

/// The user's own rows a `FetchAtPos` ranks with, for the pending buffer.
/// The engine reads them from its user-data stores (`dispatch` crate,
/// `user_data::handle_composing`); no platform sends them
/// (`docs/architecture/user-data-engine-roadmap.md` P9). Empty = neutral:
/// no boost, no custom or learned candidates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserRows {
    /// The learned counts for the candidates a neutral fetch offered, keyed
    /// by the `(display_text, canonical_tl)` pair.
    pub frequency: ranking::FrequencyMap,
    /// The custom-dictionary entries matching the buffer — raw stored
    /// `(roman, hanji)` columns. `roman` may be TL or POJ display form
    /// (whichever the user typed, v3.5.9 B-4): the lattice / dedupe axis
    /// treats it as raw (`shadow::custom_toneless_key` canonicalizes per
    /// mode) and only the synthesized commit key folds it to canonical TL.
    pub custom: Vec<lexicon::CustomEntry>,
    /// The learned phrases (§50) matching the buffer, most-learned first —
    /// the order decides which of two separator forms of one reading wins.
    pub learned: Vec<lexicon::LearnedEntry>,
    /// The learned phrases (§50) whose abbreviation face (§46) is the whole
    /// buffer (`kkhl` → 記起來 `kì--khí-lâi`) and that `learned` does not
    /// already hold, most-learned first: the abbreviation block's only
    /// (Step 4c), never a reading's row or a walker edge.
    pub abbreviated_learned: Vec<lexicon::LearnedEntry>,
    /// The custom-dictionary entries filed under an edge of the buffer's
    /// sentence walk that `custom` does not already hold (`m̄知影` inside
    /// `guamtsaiiann`): the walker's edge pick only, never a listed row — a
    /// row of the list covers the whole buffer.
    pub edge_custom: Vec<lexicon::CustomEntry>,
    /// The learned phrases (§50) filed under an edge of the buffer's sentence
    /// walk that `learned` does not already hold, most-learned first: the
    /// walker's edge pick only, never a listed row.
    pub edge_learned: Vec<lexicon::LearnedEntry>,
}

/// One finalized multi-segment composition eligible for learning (§50).
/// `dispatch::user_data::learning` resolves it against enabled bundled
/// dictionaries and the custom dictionary before deciding whether to
/// create a learned phrase or increment frequency on an existing entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearnedComposition {
    /// Assembled `(hanji, canonical_tl)` phrase eligible for learning.
    pub entry: lexicon::LearnedEntry,
    /// The composition holds a word picked in romanization (Hàn-Lô lām,
    /// `我` + `tsia̍h`): when learned as a new phrase, count it once as
    /// picked too, so the next composition of its reading leads with it (§50).
    pub counts_as_picked: bool,
    /// Whether any segment opened with a user-typed `-` / `--` separator
    /// (or a non-initial segment carried a dictionary `--` prefix), requiring
    /// exact separator equality when deduplicating against existing entries.
    pub has_explicit_separator: bool,
}

/// Every learning side-effect emitted by a composing transition: the
/// picked segment's usage (R5) and, on a finalized multi-segment
/// composition, the assembled composition (§50).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComposingLearning {
    /// Multi-segment composition emitted when a composition finalizes.
    pub composition: Option<LearnedComposition>,
    /// Individual segment pick emitted for user-frequency counting.
    pub usage: Option<Usage>,
}

/// What a mutating intent produced: the response the platform gets and the
/// learning effects (`ComposingLearning`: picked usage and/or finalized
/// composition). The engine keeps both in its own stores (`dispatch` crate,
/// `user_data::learning`); neither crosses the FFI.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// Composing response encoded back to the platform.
    pub response: ComposingResponse,
    /// Learning side-effects extracted for the user-data stores.
    pub learning: ComposingLearning,
}

impl From<ComposingResponse> for Applied {
    fn from(response: ComposingResponse) -> Self {
        Self {
            response,
            learning: ComposingLearning::default(),
        }
    }
}

/// A candidate accepted by a commit-and-insert key. Values come from the
/// same fetched candidate as an ordinary `CommitContinuous` pick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContinuousPick {
    /// Canonical display text of the candidate (`hanji` or romanization).
    pub canonical_text: String,
    /// Canonical TL reading used for NextWord association learning.
    pub association_tl: String,
    /// Optional Hanji text carried by the candidate.
    pub hanji: Option<String>,
    /// Number of bytes consumed from the pending raw tail.
    pub consumed_bytes: usize,
    /// Number of syllables represented by the picked candidate.
    pub syllable_count: u8,
    /// Target script selected for committing this pick (`None` ignores commit).
    pub script: Option<CommitScript>,
    /// Display romanization of the candidate.
    pub roman: String,
    /// Optional non-zero `ListingBasis` fingerprint echoed from `FetchAtPos`.
    pub listing_token: Option<u64>,
}

/// What a `ComposingRequest` asks the engine to do. Decoded from
/// `protos::engine::ComposingRequest::method` inside `requests::handle`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    /// Begin a new continuous composition with initial raw `text`.
    Start {
        /// Initial raw text to place in the composition buffer.
        text: String,
    },
    /// Insert keystroke `ch` at the caret in the active composition.
    Append {
        /// Raw text chunk (character or key string) to insert.
        ch: String,
    },
    /// Append a syllable hyphen `-` at the caret.
    AppendHyphen,
    /// Delete one character or unnail/delete backward from the caret.
    DeleteBackward,
    /// Commit the raw typed composition as-is and return to `Idle`.
    CommitRaw,
    /// Commit the current preedit, then insert literal external `text`.
    CommitPreeditThenInsertExternal {
        /// Literal external text (such as punctuation or space) to insert after the preedit.
        text: String,
    },
    /// Accept a highlighted candidate (when present), finish the composition
    /// as shown and append the literal with its auto space in one write.
    ConfirmCompositionThenInsert {
        /// Optional highlighted continuous candidate to accept before inserting `text`.
        candidate: Option<ContinuousPick>,
        /// Literal text to append after confirming the composition.
        text: String,
    },
    /// Abort the active composition and return to `Idle` without committing.
    Reset,
    /// v3.5.8 Phase 6 — pure read of span-local continuous-input
    /// candidates for the current `Phase::Continuous { raw }` starting
    /// at `position` (always `0` in v3.5.8; non-zero short-circuits
    /// to an empty candidate list). Resolved by `requests::handle`
    /// outside the `transition::apply` pure path because the fetch
    /// needs lexicon state — see `requests::handle_fetch_at_pos`.
    /// `transition.rs` only sees this variant via a defensive snapshot
    /// arm; production callers always go through dispatch. It records the
    /// abbreviation rows it listed ([`ListedAbbreviations`]).
    ///
    /// `now_ms` is the platform wall clock (epoch-ms) the recency ranking
    /// reads; `user_rows` the user's own data the fetch ranks with
    /// ([`UserRows`]) — the engine reads them from its stores, a wire
    /// request decodes with none.
    ///
    /// The `dictionary.bin` source filter the fetch applies, the same as Tab3
    /// browse, is the request config's `dictionary_sources`, resolved when the
    /// fetch is answered (`crate::requests::source_filter_bitmask`).
    /// §34 / S22 — `literal_roman_candidate_disabled` gates the always-on
    /// preedit-literal roman candidate (index-0 `derived_display` WYSIWYG row
    /// for Hanji-romanization one-tap). Decoded verbatim from `FetchAtPos`; OFF suppresses
    /// only the §34 forced prepend, not the natural roman candidates. Full
    /// wire/sentinel contract: the `FetchAtPos` proto comment.
    FetchAtPos {
        /// Platform wall clock in Unix epoch milliseconds used for recency decay.
        now_ms: i64,
        /// Suppresses the §34 forced prepend of the preedit-literal roman candidate.
        literal_roman_candidate_disabled: bool,
        /// User frequency, custom dictionary, and learned-phrase rows for ranking.
        user_rows: UserRows,
        /// The previous word's continuations, user-learned and bundled
        /// (`dispatch::context`), ranked into the candidate order (§56).
        /// Empty = no context. The platform sends none; a proto decode
        /// leaves it empty.
        context: ranking::ContextRanks,
    },
    /// Commit a candidate segment in `Phase::Continuous` using the active
    /// `ListingScope` (`CaretPrefix`, `LastNailedSegment`, or desktop TPS
    /// `Conversion`). In `CaretPrefix(scope_len)`, the engine nails
    /// `pending[..consumed_bytes]`; in `LastNailedSegment`, it replaces
    /// `nailed.last().raw_text[..consumed_bytes]` and keeps any unconsumed
    /// slice ahead of `pending`. Finalization happens only when `new_pending`
    /// is empty (not merely `consumed_bytes >= pending.len()`). Under
    /// `Conversion`, the pick never finalizes. When `listing_token` is
    /// `Some`, a mismatch against the live `ListingBasis` ignores the pick.
    /// The engine resolves what the pick writes itself (R5,
    /// `commit_text::resolve_commit_text`).
    CommitContinuous {
        /// v3.5.8 Phase 9 Bug 1 (Option A): canonical key for freq/NextWord.
        /// Empty → the commit is ignored.
        canonical_text: String,
        /// v3.6.1 R2: canonical TL of the committed candidate. Becomes the
        /// NextWord `roman` arg (→ `prev_tl`/`next_tl`); empty → engine
        /// falls back to the raw committed slice (TPS-OOV).
        association_tl: String,
        /// Learned phrases (§50): the picked candidate's hanji, `None` when
        /// the pick carried none (contract on the `CommitContinuous` proto).
        hanji: Option<String>,
        /// Bytes consumed from the active scope's raw slice by this pick.
        consumed_bytes: usize,
        /// Number of syllables represented by the picked candidate.
        syllable_count: u8,
        /// Which rendering of the pick the document gets; `None` (the wire's
        /// `UNSPECIFIED`, or a script newer than this engine) ignores the
        /// commit.
        script: Option<CommitScript>,
        /// The pick's display romanization (`CandidateMessage.roman`).
        roman: String,
        /// Optional non-zero `ListingBasis` fingerprint echoed from `FetchAtPos`.
        listing_token: Option<u64>,
    },
    /// A NextWord prediction tap (D1) — contract on the `CommitPrediction` proto.
    CommitPrediction {
        /// `None` (the wire's `UNSPECIFIED`, or a newer script) ignores it.
        script: Option<CommitScript>,
        /// The prediction's display romanization; empty for Hanji-only.
        roman: String,
        /// The Hanji half, as shown; empty ignores the tap.
        hanji: String,
        /// The canonical TL the usage is counted under.
        canonical_tl: String,
        /// The stored Hanji spelling the usage is counted under; empty ignores
        /// the tap.
        canonical_text: String,
    },
    /// Desktop Telex scheme — one tone letter applied
    /// to the pending tail (`telex::apply_telex_key`). Unknown keys and
    /// edits that change nothing answer with a no-op.
    TelexKey {
        /// Typed desktop Telex tone key.
        key: String,
    },
    /// One TPS key at the caret — auto-correct, replacement and insertion in
    /// one step, or the Space separator; see the `TpsKey` proto comment.
    TpsKey {
        /// Typed TPS symbol or separator key.
        key: String,
    },
    /// Mobile ↻ key, one ring per board key; see the `TpsCycle` proto comment.
    TpsCycle {
        /// Key-ring sequences used to cycle the glyph before the caret.
        rings: Vec<Vec<String>>,
    },

    /// Desktop / Web manual conversion of the TPS glyph before the caret.
    TpsManualConvert {
        /// When true, `ㄧ` cycles through `ㆳ` (`ㄧ → ㆪ → ㆳ → ㄧ`).
        include_inn_variant: bool,
    },
    /// Mobile GoodTaigi: atomically insert or remove a single ASCII `-`
    /// immediately before `suffix` at the end of the pending tail and place the
    /// caret at the end of the updated tail, emitting one `UpdatePreedit` and
    /// one `RefreshCandidates`.
    EditBoundaryBeforeSuffix {
        /// Expected suffix at the end of the pending tail.
        suffix: String,
        /// `true` removes the `-` before `suffix`; `false` inserts one.
        remove: bool,
    },
    /// Composing caret — step one char inside the pending tail, one word over
    /// a converted word, or jump to the tail's start / end; see the
    /// `MoveCaret` proto comment for the contract (outside a TPS Hanji
    /// conversion, emits `RefreshCandidates` and un-nails with
    /// `UnnailedCaret::AfterIt`; under one, emits no refetch unless stepping
    /// left from `0` with a segment nailed, which re-opens with
    /// `UnnailedCaret::BeforeIt` and emits `RefreshCandidates`).
    /// `None` is a wire direction the engine does not know (unspecified or
    /// newer than this build) and steps nowhere.
    MoveCaret {
        /// Caret step or jump direction (`None` is a no-op).
        direction: Option<CaretDirection>,
    },
    /// Desktop, under a Hanji conversion — commit the composition as the
    /// preedit shows it; see the `CommitAsShown` proto comment.
    CommitAsShown,
    /// Desktop, under a Hanji conversion — commit the glyphs of the whole
    /// composition as typed; see the `CommitAsTyped` proto comment.
    CommitAsTyped,
    /// Ask the engine how an idle key interacts with `idle_arm` and `host_cursor`.
    ResolveIdleKey(protos::engine::ResolveIdleKey),
    /// Clear both `idle_arm` and `composing_arm` on caret jump, reset, focus loss, or mode switch.
    DisarmAutoSpace,
    /// Notify the engine after an external commit so `idle_arm` updates cleanly.
    RecordExternalCommit {
        /// Text written externally to the host document.
        text: String,
    },
}

impl Intent {
    /// `true` for intents that only read composing state (a fetch records
    /// [`ListedAbbreviations`] beside it). `requests::query_listing` answers
    /// them from `&Engine`; `EngineHandle` runs them against a clone with its
    /// locks released and never lets them reset state on a generation
    /// mismatch (a stale worker-thread fetch must not wipe a newer context).
    pub fn is_read_only(&self) -> bool {
        matches!(self, Intent::FetchAtPos { .. })
    }
}

/// Errors produced while decoding or dispatching a composing request.
#[derive(Debug, Error)]
pub enum ComposingError {
    /// Request arrived without a `method` oneof set.
    #[error("composing request missing method")]
    MissingMethod,
}

/// State machine. Held inside `Mutex<Engine>` at the FFI boundary.
///
/// `listed` ([`ListedAbbreviations`]) sits beside the state, not in it: a
/// record of what the user was shown, never composing state a transition
/// changes.
#[derive(Clone, Debug, Default)]
pub struct Engine {
    state: EngineState,
    listed: Option<ListedAbbreviations>,
}

impl Engine {
    /// Creates a composing engine in `Phase::Idle`.
    pub fn new() -> Self {
        Self::default()
    }

    /// The response a fresh (Idle) engine gives: what a generation-mismatch
    /// reset would have produced. `EngineHandle` answers read-only intents
    /// carrying a stale generation with this instead of resetting.
    pub fn idle_snapshot(config: &AppConfig) -> ComposingResponse {
        Self::default().snapshot(config)
    }

    /// Pure read — no state mutation, no effects emitted. Used by the
    /// `FetchAtPos` read path and the generation-mismatch idle snapshot. `config` is the request's `AppConfig` so
    /// `Preedit.display_text` reflects the caller's actual mode/toggles
    /// (per Codex PR #197 r3169707395).
    pub fn snapshot(&self, config: &AppConfig) -> ComposingResponse {
        crate::transition::snapshot(&self.state, config)
    }

    /// What a `FetchAtPos` ranks against (`PendingSnapshot`): the text it
    /// lists (under a TPS Hanji conversion, `crate::WordListStart::listed`;
    /// otherwise `raw[..caret]`, or the last nailed segment's `raw_text` when
    /// `caret == 0` with segments nailed) and the word that text follows — the
    /// converted word ending where it starts, else the segment nailed before
    /// it — when that is a word (`NailedSegment::context_word`). With no
    /// segment before it, the list starts the composition and follows the
    /// committed context (§56); anything else before it — glyphs — cuts the
    /// context.
    pub fn pending_snapshot(&self, config: &AppConfig) -> PendingSnapshot {
        let Phase::Continuous {
            raw,
            nailed,
            conversion,
            ..
        } = &self.state.phase
        else {
            return PendingSnapshot {
                listed_raw: String::new(),
                context: ListContext::Committed,
            };
        };
        let Some(scope) = ListingScope::of(&self.state.phase, config) else {
            return PendingSnapshot {
                listed_raw: String::new(),
                context: ListContext::Committed,
            };
        };
        let (listed_raw, list_start, nailed_before) = match scope {
            ListingScope::Conversion(start) => {
                let (listed_raw, list_start) = start.listed(nailed, raw);
                // The segments nailed before the listed text: the last nailed
                // segment's list reads that segment itself.
                let nailed_before = match start {
                    WordListStart::LastNailed => {
                        nailed.split_last().map_or(&[][..], |(_, rest)| rest)
                    }
                    WordListStart::InTail(_) => &nailed[..],
                };
                (listed_raw, list_start, nailed_before)
            }
            ListingScope::CaretPrefix(caret) => (raw[..caret].to_string(), 0, &nailed[..]),
            ListingScope::LastNailedSegment => {
                let (listed_raw, nailed_before) = match nailed.split_last() {
                    Some((last, rest)) => (last.raw_text.clone(), rest),
                    None => (String::new(), &[][..]),
                };
                (listed_raw, 0, nailed_before)
            }
        };
        let segment_before = if list_start == 0 {
            nailed_before.last().cloned()
        } else {
            conversion
                .as_ref()
                .and_then(|conversion| conversion.word_ending_at(list_start))
                .map(|word| word.nailed_as_shown(raw, &[]))
        };
        let context = match segment_before {
            None if list_start == 0 => ListContext::Committed,
            segment => segment
                .and_then(|segment| segment.context_word())
                .map_or(ListContext::Cut, |(word, roman)| {
                    ListContext::Word(word, roman)
                }),
        };
        PendingSnapshot {
            listed_raw,
            context,
        }
    }

    /// Where the list of the word before the caret starts — in the pending
    /// tail, or at the last nailed segment — under a Hanji conversion the
    /// request asks for (`crate::conversion::word_list_start`); `None` for the
    /// whole tail's list. A pick resolves the same start
    /// (`transition::commit_continuous`).
    pub fn word_list_start(&self, config: &AppConfig) -> Option<WordListStart> {
        ListingBasis::start_of(&self.state.phase, config)
    }

    /// The basis a list fetched now is built from under `config`
    /// ([`ListingBasis`]); `None` when idle.
    pub(crate) fn listing_basis(&self, config: &AppConfig) -> Option<ListingBasis> {
        ListingBasis::of(&self.state.phase, config)
    }

    /// Records the rows a `FetchAtPos` listed ([`ListedAbbreviations`]) when
    /// they were listed for the state held now; `None` (not composing)
    /// records nothing.
    pub fn remember_listing(&mut self, listing: Option<ListedAbbreviations>, config: &AppConfig) {
        if let Some(listing) = listing.filter(|l| l.basis.matches(&self.state.phase, config)) {
            self.listed = Some(listing);
        }
    }

    /// Apply `intent` against the current state, mutate, and return the
    /// resulting response (preedit + ordered effects + is_composing). Delegates to the pure transition table in
    /// `transition.rs`.
    pub fn apply(&mut self, intent: Intent, config: &AppConfig) -> ComposingResponse {
        self.apply_learning(intent, config).response
    }

    /// [`apply`](Self::apply), with the phrase a final commit taught (§50).
    pub fn apply_learning(&mut self, intent: Intent, config: &AppConfig) -> Applied {
        self.apply_ranked(intent, config, None)
    }

    /// [`apply_learning`](Self::apply_learning), a Hanji conversion walk
    /// ranking with the user's learned counts `frequency` supplies (H5);
    /// `None` walks neutral.
    pub fn apply_ranked(
        &mut self,
        intent: Intent,
        config: &AppConfig,
        frequency: Option<&dyn ConversionFrequency>,
    ) -> Applied {
        self.apply_ranked_with_cursor(intent, config, frequency, None)
    }

    /// [`apply_ranked`](Self::apply_ranked), forwarding platform-supplied
    /// [`protos::engine::HostCursorContext`] to the auto-space provenance FSM.
    pub fn apply_ranked_with_cursor(
        &mut self,
        intent: Intent,
        config: &AppConfig,
        frequency: Option<&dyn ConversionFrequency>,
        host_cursor: Option<&protos::engine::HostCursorContext>,
    ) -> Applied {
        let mut applied = crate::transition::apply(
            &mut self.state,
            intent,
            config,
            frequency,
            self.listed.as_ref(),
            host_cursor,
        );
        crate::transition::mark_taught_next_word(&mut applied.response);
        applied
    }

    /// Pure-Rust observability of the engine's `EngineState`. Returns a
    /// clone so callers cannot mutate internal state. Phase 4 adds this so
    /// `tests/continuous_phase.rs` can assert `Phase::Continuous`'s
    /// `nailed` / `raw` fields without a corresponding proto carrier
    /// (the proto-side response shape lands in Phase 6). `#[doc(hidden)]`
    /// because this is a Phase-4-internal escape hatch — production
    /// callers should reach state through `apply` / `snapshot`'s
    /// `ComposingResponse` carrier (Codex post-impl note 1).
    #[doc(hidden)]
    pub fn snapshot_state(&self) -> EngineState {
        self.state.clone()
    }

    /// Idempotent reset. Called from the generation-mismatch path inside
    /// `requests::handle`. NOT public API — external callers always go
    /// through `requests::handle`. The user-initiated `Intent::Reset` path
    /// goes through `apply(Intent::Reset, ...)`, which emits the
    /// `ClearPreeditWithoutCommit + ClearCandidates` effects when
    /// composing; this helper is silent (no effects) for the
    /// generation-mismatch drop. Call site is `EngineHandle::handle`.
    pub(crate) fn reset(&mut self) {
        self.state = EngineState::default();
        self.listed = None;
    }
}
