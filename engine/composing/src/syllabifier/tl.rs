//! TL syllabifier — BFS over a `SyllableInventory` returning every span
//! ending reachable from `pos` by a chain of 1..=`max_syllables` valid
//! TL syllables.
//!
//! Why BFS rather than longest-match: `tsua` typed by the user must surface
//! both `珠 (tsu, span=3)` and `紙 / 珠仔 (tsua, span=4)` as Phase 5 candidate
//! sources — pure longest-match (khiin-rs `references/khiin-rs/khiin/src/data/segmenter.rs:122`)
//! would commit to `tsua` and lose the `珠` candidate. Global lattice
//! (librime `src/rime/algo/syllabifier.cc`) is over-built for our scope.
//! BFS with depth cap = canonical middle ground per `docs/releases/v3.5.8/plan.md`
//! § Phase 3 — pure-function syllabifier design decision.

use std::collections::{BTreeSet, VecDeque};

use lexicon::SyllableInventory;
use phonetics::InputMode;

/// Upper bound on a single TL syllable's byte length: max initial
/// `tsh` (3) + max final `uainnh` / `iaunnh` (6) + optional ASCII tone
/// digit (1) = 10 bytes. Sourced from `engine/phonetics/src/tables.rs:13`
/// (TL_INITIALS) and `tables.rs:21-33` (TL_FINALS); revisit if either
/// table grows.
const MAX_SYLLABLE_BYTES: usize = 10;

/// Return every byte offset `e > pos` reachable from `pos` by a chain
/// of 1..=`max_syllables` syllables, where each chain link
/// `input[cur..end]` (after ASCII lowercasing) is a member of the
/// `mode`-family branch of the v3.5.9 B-1 tagged-single-FST syllable
/// inventory (`tl:` for `InputMode::Tl` / `InputMode::English`,
/// `poj:` for `InputMode::Poj`).
///
/// Contract:
/// - Returns ascending, deduplicated byte offsets.
/// - Returns empty `Vec` when `pos > input.len()`, `pos == input.len()`,
///   `max_syllables == 0`, or `pos` is not on a UTF-8 char boundary.
/// - Caller must pass input canonicalized for the chosen `mode`
///   (TL: lowercase ASCII, POJ→TL fold already applied via
///   `phonetics::canonicalize_syllable`; POJ: POJ ASCII via
///   `phonetics::canonicalize_poj_syllable`). Non-matching bytes won't
///   land in the inventory and silently produce no endings — no panic.
///
/// Algorithm: FIFO BFS using `endings` itself as the visited set —
/// `BTreeSet::insert` returns `true` only on first arrival, which under
/// unit edge costs is also the minimum depth. Time: one FST
/// walk of at most `MAX_SYLLABLE_BYTES` bytes per reached position. Allocation: one
/// `to_ascii_lowercase` pass on `input`.
///
/// Public only for the `tests/syllabifier_tl.rs` oracle; no production
/// caller.
#[doc(hidden)]
pub fn valid_span_endings(
    input: &str,
    pos: usize,
    inv: &SyllableInventory,
    mode: InputMode,
    max_syllables: usize,
) -> Vec<usize> {
    // Guard on the raw `input` before allocating the lowercased copy
    // (`to_ascii_lowercase` is byte-length + UTF-8-boundary
    // preserving, so the guard is equivalent either side, but
    // checking first skips the alloc on the early-out paths).
    if max_syllables == 0 || pos >= input.len() || !input.is_char_boundary(pos) {
        return Vec::new();
    }
    valid_span_endings_lowered(
        &input.to_ascii_lowercase(),
        pos,
        inv,
        mode,
        max_syllables,
        &[],
    )
}

/// Pre-lowered variant of [`valid_span_endings`]: the caller has
/// already ASCII-lowercased `lowered`, so this skips the per-call
/// `to_ascii_lowercase()` allocation. The lattice builder calls this
/// once per reachable BFS start against a single lowercased shadow
/// (the public wrapper would otherwise re-lower the whole buffer for
/// every start — Codex PR #284 P1, `r3252344518`). Behavior is
/// identical to [`valid_span_endings`] on already-lowercase ASCII
/// input; the same early guard is repeated here because this is a
/// `pub(crate)` entry point (BFS callers pass `pos == lowered.len()`
/// at chain ends and rely on the guard to terminate).
pub(crate) fn valid_span_endings_lowered(
    lowered: &str,
    pos: usize,
    inv: &SyllableInventory,
    mode: InputMode,
    max_syllables: usize,
    barriers: &[usize],
) -> Vec<usize> {
    if max_syllables == 0 || pos >= lowered.len() || !lowered.is_char_boundary(pos) {
        return Vec::new();
    }

    // §52 — no cut inside a typed-`-` segment that is one syllable: a link
    // may neither start nor end strictly inside one (`siam-` is never
    // `sia|m`).
    let one_syllable = super::one_syllable_segments(lowered, inv, mode, barriers);
    if super::is_inside_any(&one_syllable, pos) {
        return Vec::new();
    }

    let mut endings: BTreeSet<usize> = BTreeSet::new();
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    queue.push_back((pos, 0));

    while let Some((cur, depth)) = queue.pop_front() {
        if depth >= max_syllables {
            continue;
        }
        let upper = (cur + MAX_SYLLABLE_BYTES).min(lowered.len());
        for length in inv.leading_syllable_lengths(mode, &lowered.as_bytes()[cur..upper]) {
            let end = cur + length;
            // §52 — a typed compound / neutral-tone hyphen is an explicit syllable
            // boundary: no single syllable crosses it (`khi|ah` is never
            // `khiah`). Chains still meet AT a barrier, as in TPS.
            if super::crosses_barrier(barriers, cur, end)
                || super::is_inside_any(&one_syllable, end)
            {
                continue;
            }
            if ends_whole_syllable(lowered, end, barriers) && endings.insert(end) {
                queue.push_back((end, depth + 1));
            }
        }
    }

    endings.into_iter().collect()
}

/// `lowered[start..end]` is one syllable of the `mode` family, and not the
/// toneless half of a syllable whose tone digit follows. A digit after a
/// typed `-` (`tai-2`) is no tone of the syllable the `-` closed (§52).
pub(super) fn is_single_syllable(
    lowered: &str,
    inv: &SyllableInventory,
    mode: InputMode,
    start: usize,
    end: usize,
    barriers: &[usize],
) -> bool {
    lowered
        .get(start..end)
        .is_some_and(|syllable| inv.contains_in(mode, syllable))
        && ends_whole_syllable(lowered, end, barriers)
}

/// The syllable ending at `end` is not the toneless half of one whose tone
/// digit follows ([`is_single_syllable`]).
fn ends_whole_syllable(lowered: &str, end: usize, barriers: &[usize]) -> bool {
    barriers.contains(&end) || !is_false_toneless_boundary(lowered.as_bytes(), end)
}

/// True when the FST hit at `..end` is a toneless syllable match that
/// sits immediately before an ASCII tone digit `1..=9`. Such matches
/// are false boundaries — the tone digit belongs to the matched
/// syllable, and the FST will also contain the longer numeric form
/// (e.g. `tai` followed by `5` is really `tai5`). Per
/// `phonetics::syllable.rs:18-20` only digits 1..=9 carry tone
/// meaning; '0' is not a tone marker.
fn is_false_toneless_boundary(bytes: &[u8], end: usize) -> bool {
    let last_is_tone_digit = bytes.get(end - 1).is_some_and(|&b| is_tl_tone_digit(b));
    if last_is_tone_digit {
        return false;
    }
    bytes.get(end).is_some_and(|&b| is_tl_tone_digit(b))
}

/// The ASCII tone digits a TL / POJ syllable can end in: `1..=9`. `0` is
/// not a tone marker (`phonetics::syllable.rs:18-20`), so it never closes
/// a syllable — shared by the false-boundary check above and the §18
/// guard (d) remainder check in `composing::shadow`.
pub(crate) fn is_tl_tone_digit(b: u8) -> bool {
    b.is_ascii_digit() && b != b'0'
}
