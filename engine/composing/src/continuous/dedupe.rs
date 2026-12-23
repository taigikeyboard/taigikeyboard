//! Candidate dedupes: after a render pass, across fetch batches, and the
//! TPS same-Hanji collapse.

use lexicon::{ConsumedSpan, RawCandidate};

/// v3.5.8 — collapse continuous candidates that became identical only
/// after a render pass (POJ render, Syllable Separator, typed separators).
/// The pre-render dedupe (`lexicon::dedupe_by_roman_hanji_span`) collapses
/// `(hanji, consumed_span)` + (`roman` or the word identity `canonical_tl`)
/// (2026-10-07),
/// so a hanji-bearing custom entry stored in POJ display form
/// (`roman = "gô͘"`) and a `dict.bin` entry in TL (`roman = "gôo"`) for
/// the same 吳 at one span already collapse there. Two DIFFERENT
/// identities can still render to one visible string — e.g. two
/// separator forms of one reading that a Syllable Separator setting
/// draws identically — and this pass collapses that visible duplicate.
/// The `HashSet::retain` first-wins rule keeps whichever row sits earlier
/// in the **current candidate vector** at the moment this fn runs
/// (post-sort, post whole-sentence prepend), so the prepended
/// best-walk-path candidate at index 0 is never dropped. It is
/// behavior-neutral whenever `hanji` is `Some` and both rows store that
/// spelling: `display_text` (the commit / `user_frequency.db` key) is that
/// hanji for BOTH the custom and the `dict.bin` candidate. In POJ mode a
/// custom row saved as `親chiâⁿ` and the dictionary's `親tsiânn` (shown as
/// `親chiâⁿ`) also collide; the earlier row wins and its `display_text`
/// is what the pick counts under.
///
/// B-4 deliberately leaves `entry.roman` raw (the walker /
/// `custom_toneless_key` need it in the user's native form so POJ-family
/// lattice keys match against POJ-form custom roman per
/// `composing::shadow::custom_toneless_key`); the identity sidechannel
/// `canonical_tl` is what the pre-render dedupe compares instead. Called
/// when a render pass can make two identities look alike: POJ mode, a
/// Syllable Separator joiner, or rendered typed separators — for plain
/// TL/English the render is identity so the pre-render dedupe already
/// settled every key. A Hanji-only display (TPS, or Hanji-first without
/// brackets) has its own post-render collapse, [`dedupe_same_commit_hanji`]:
/// two `dict.bin` rows differing only in tone (e.g. `灣 / uan` vs `灣 / uân`
/// at the same TPS-toneless key `ㄨㄢ`) survive the pre-render dedupe yet
/// render identically there.
pub(super) fn dedupe_rendered_continuous(candidates: &mut Vec<RawCandidate>) {
    retain_first_by_key(candidates, |c| {
        Some((c.roman.clone(), c.hanji.clone(), c.consumed_span))
    });
}

/// Keeps the first candidate seen per `key`; a candidate whose key is `None`
/// is always kept. The one body behind every post-sort "first-seen wins"
/// pass (rendered / TPS-hanji / Romanization Only roman), so their survivor rule cannot
/// drift.
pub(crate) fn retain_first_by_key<K: std::hash::Hash + Eq>(
    candidates: &mut Vec<RawCandidate>,
    key: impl Fn(&RawCandidate) -> Option<K>,
) {
    let mut seen = std::collections::HashSet::with_capacity(candidates.len());
    candidates.retain(|c| key(c).is_none_or(|k| seen.insert(k)));
}

/// Cross-batch exclude: drop from `batch` every candidate already in
/// `existing` — the same word identity `(canonical_tl, hanji,
/// consumed_span)` (Core Principle #6), or the same recased `(roman,
/// hanji, consumed_span)`.
pub(super) fn retain_absent_from(existing: &[RawCandidate], batch: &mut Vec<RawCandidate>) {
    retain_absent_from_slices(&[existing], batch);
}

/// Like [`retain_absent_from`], excluding rows present in any slice of
/// `existing`.
///
/// The per-fetch `dedupe_by_roman_hanji_span` inside the lexicon does not span
/// batches, so a dict row reachable through two fetches of the same buffer
/// (Step 4b extension vs the FULL block, Step 4c abbreviation vs a partial
/// hit — including lower-ranked readings absorbed into retained prefix groups
/// by [`dedupe_same_commit_hanji_and_truncate`]) would otherwise show twice.
/// Identity catches a custom row whose stored roman differs from the dict row's
/// only in form (NFD import, POJ spelling); the recased roman still catches a
/// walker slot 0, whose `canonical_tl` went through `canonical_tl_form` while a
/// dict row's is verbatim. Borrowed keys — `existing` slices are not mutated
/// during the retain, so the set holds `&str` slices into them and costs no
/// per-keystroke `String` allocs.
pub(super) fn retain_absent_from_slices(
    existing: &[&[RawCandidate]],
    batch: &mut Vec<RawCandidate>,
) {
    if batch.is_empty() {
        return;
    }
    // One set holds both spellings of every existing row: a canonical TL
    // equal to another row's recased roman, at the same hanji and span, is
    // the same word either way.
    let seen: std::collections::HashSet<(&str, Option<&str>, ConsumedSpan)> = existing
        .iter()
        .flat_map(|slice| slice.iter())
        .flat_map(|x| {
            [x.canonical_tl.as_str(), x.roman.as_str()]
                .map(|reading| (reading, x.hanji.as_deref(), x.consumed_span))
        })
        .collect();
    batch.retain(|x| {
        !seen.contains(&(x.canonical_tl.as_str(), x.hanji.as_deref(), x.consumed_span))
            && !seen.contains(&(x.roman.as_str(), x.hanji.as_deref(), x.consumed_span))
    });
}

/// Collapse candidates that commit identical Hanji text: drop duplicate rows
/// sharing `(hanji, consumed_span)` whenever every cell commits the same plain
/// Hanji text (TPS layout with brackets off, OR Hanji-first Side-by-Side/DualRow
/// with Annotate in Brackets off).
///
/// In those modes two rows sharing `(hanji, consumed_span)` with different
/// readings (e.g. `轉去 / tńg--khì` and `轉去 / tńg-khì`, or TPS tone variants
/// `灣 / uan` and `灣 / uân` under `tps:ㄨㄢ`) render the exact same primary
/// Hanji text and commit the exact same string. Keeping only the highest-ranked
/// (first-seen) candidate avoids duplicate Hanji cells.
///
/// Excluded when:
/// - `output_both_scripts` is true (`轉去 (tńg-khì)` vs `轉去 (tńg--khì)` commit
///   different strings);
/// - Output Script is Romanization (`!renders_hanji_first()`) or
///   `RomanOnly` / `Combined` (`is_single_script_display()`; Combined already
///   dedupes Hanji cells and needs each distinct Roman cell).
///
fn commit_hanji_key(cand: &RawCandidate) -> Option<(String, ConsumedSpan)> {
    cand.hanji
        .as_deref()
        .filter(|h| !h.is_empty())
        .map(|h| (h.to_owned(), cand.consumed_span))
}

/// Runs block-locally in Steps 2a and 4b via
/// [`dedupe_same_commit_hanji_and_truncate`] BEFORE `PARTIAL_PREFIX_OUTPUT_CAP`
/// truncation (so duplicate-Hanji variants do not burn cap slots while absorbed
/// rows from retained prefix groups stay in Step 4c's overlap exclusion set),
/// in Step 4c BEFORE Step 4d's merge sort (trimming duplicate visible Hanji
/// early before Step 4d/Step 5 — sound because Step 4d's merge sort is stable,
/// so each block's first-seen winner is the same row Step 5 would keep), and
/// again in Step 5 across the merged list after the walker slot-0 prepend,
/// Step 4d re-sort, and presentation passes. `consumed_span` stays in the key
/// so a partial prefix candidate vs full-buffer candidate with the same Hanji
/// remains reachable. `hanji = None` or empty Hanji passes through untouched.
pub(super) fn dedupe_same_commit_hanji(candidates: &mut Vec<RawCandidate>) {
    retain_first_by_key(candidates, commit_hanji_key);
}

/// Collapse duplicate `(hanji, consumed_span)` rows and truncate to `cap`,
/// returning the duplicate rows absorbed into groups that survived `cap`.
///
/// Used by Steps 2a and 4b so Step 4c's [`retain_absent_from_slices`] still
/// excludes abbreviation twins of lower-ranked readings whose Hanji group
/// was retained in the prefix block — including duplicates appearing past
/// the `cap`-th kept group — while leaving groups dropped by `cap`
/// unexcluded.
pub(super) fn dedupe_same_commit_hanji_and_truncate(
    candidates: &mut Vec<RawCandidate>,
    cap: usize,
) -> Vec<RawCandidate> {
    let mut retained_keys: std::collections::HashSet<(String, ConsumedSpan)> =
        std::collections::HashSet::with_capacity(cap.min(candidates.len()));
    let mut kept = Vec::with_capacity(cap.min(candidates.len()));
    let mut absorbed = Vec::new();
    for cand in std::mem::take(candidates) {
        match commit_hanji_key(&cand) {
            Some(k) => {
                if retained_keys.contains(&k) {
                    absorbed.push(cand);
                } else if kept.len() < cap {
                    retained_keys.insert(k);
                    kept.push(cand);
                }
            }
            None => {
                if kept.len() < cap {
                    kept.push(cand);
                }
            }
        }
    }
    *candidates = kept;
    absorbed
}

/// Whether `config` (in active buffer `mode`) displays and commits Hanji alone
/// per candidate cell, making duplicate `(hanji, consumed_span)` rows commit the
/// exact same text.
pub(super) fn should_dedupe_commit_hanji(
    config: &protos::engine::AppConfig,
    mode: phonetics::InputMode,
) -> bool {
    config.commits_plain_hanji(mode == phonetics::InputMode::Tps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lexicon::dictionary_reader::NO_ROWID;
    use lexicon::COVERAGE_KIND_FULL;
    use ranking::WALKER_COST_UNPRICED;

    fn mk(roman: &str, hanji: Option<&str>, span: (u32, u32)) -> RawCandidate {
        RawCandidate {
            rowid: NO_ROWID,
            consumed_span: span,
            syllable_count: 1,
            display_text: hanji.map(String::from).unwrap_or_else(|| roman.to_string()),
            roman: roman.to_string(),
            hanji: hanji.map(String::from),
            canonical_tl: roman.to_string(),
            score: 0.0,
            frequency: 0,
            walker_cost: WALKER_COST_UNPRICED,
            bitmask: 0,
            user_weight: 0.0,
            context_rank: ranking::CONTEXT_RANK_NONE,
            space_tone_rank: 0,
            coverage_kind: COVERAGE_KIND_FULL,
            is_custom: false,
        }
    }

    #[test]
    fn dedupe_rendered_continuous_drops_post_render_collision_keeping_first() {
        // Post-render: a custom entry stored `gô͘` and a dict.bin entry
        // stored `gôo`; both already rendered to `gô͘` here, same hanji
        // + span ⇒ a visible duplicate. First-wins keeps index 0 so the
        // prepended whole-sentence best candidate is never dropped.
        let mut collide = vec![
            mk("gô\u{0358}", Some("鵝"), (0, 6)), // dict, rendered
            RawCandidate {
                is_custom: true, // custom, rendered
                ..mk("gô\u{0358}", Some("鵝"), (0, 6))
            },
        ];
        dedupe_rendered_continuous(&mut collide);
        assert_eq!(collide.len(), 1);
        assert!(
            !collide[0].is_custom,
            "first-wins must keep the earlier (index-0) row"
        );
        // Distinct on ANY of (roman, hanji, consumed_span) ⇒ untouched
        // (the S2 same-word-different-span invariant survives).
        let mut keep = vec![
            mk("go\u{0358}", Some("鵝"), (0, 6)),
            mk("go\u{0358}", Some("吳"), (0, 6)), // different hanji
            mk("go\u{0358}", Some("鵝"), (0, 3)), // different span
            mk("sa\u{207f}", None, (0, 6)),       // different roman
        ];
        let before = keep.len();
        dedupe_rendered_continuous(&mut keep);
        assert_eq!(keep.len(), before, "distinct keys must all survive");
    }

    #[test]
    fn dedupe_same_commit_hanji_collapses_same_hanji_same_span() {
        // TPS `ㄨㄢ` (灣/uan + 灣/uân) or TL Hanji-first (轉去/tńg--khì +
        // 轉去/tńg-khì): same hanji, same span, different roman ⇒ first-wins.
        let mut visible_dup = vec![mk("uan", Some("灣"), (0, 6)), mk("uân", Some("灣"), (0, 6))];
        dedupe_same_commit_hanji(&mut visible_dup);
        assert_eq!(visible_dup.len(), 1);
        assert_eq!(visible_dup[0].roman, "uan", "first-wins keeps top-ranked");
    }

    #[test]
    fn dedupe_same_commit_hanji_keeps_distinct_spans() {
        // Same hanji at different `consumed_span` is a legitimate partial
        // vs full-buffer surface — must NOT collapse (mirrors the S2
        // invariant pinned by `lexicon::dedupe_by_roman_hanji_span`).
        let mut spans = vec![mk("uan", Some("灣"), (0, 3)), mk("uan", Some("灣"), (0, 6))];
        let before = spans.len();
        dedupe_same_commit_hanji(&mut spans);
        assert_eq!(
            spans.len(),
            before,
            "distinct spans must all survive (partial vs full-buffer)"
        );
    }

    #[test]
    fn dedupe_same_commit_hanji_passes_through_none_and_empty_hanji() {
        // Hanji-absent rows render as TPS / roman in the UI and are
        // unique by roman — always survive regardless of repetition on
        // any other axis.
        let mut roman_only = vec![
            mk("ㄉㄞ", None, (0, 3)),
            mk("ㄉㄞ", None, (0, 3)),     // duplicate roman, both kept
            mk("ㄨㄢ", Some(""), (0, 3)), // empty hanji also passes
        ];
        let before = roman_only.len();
        dedupe_same_commit_hanji(&mut roman_only);
        assert_eq!(roman_only.len(), before, "None / empty hanji all pass");
    }

    #[test]
    fn should_dedupe_commit_hanji_gates_on_output_script_and_brackets() {
        use phonetics::InputMode;
        use protos::engine::{AppConfig, CandidateDisplayMode};

        let mk_cfg =
            |input_mode: &str, is_hanji_first: bool, brackets: bool, mode: CandidateDisplayMode| {
                AppConfig {
                    input_mode: input_mode.to_owned(),
                    is_hanji_first,
                    output_both_scripts: brackets,
                    candidate_display_mode: mode as i32,
                    ..AppConfig::default()
                }
            };

        assert!(should_dedupe_commit_hanji(
            &mk_cfg("tl", true, false, CandidateDisplayMode::SideBySide),
            InputMode::Tl
        ));
        assert!(!should_dedupe_commit_hanji(
            &mk_cfg("tl", true, true, CandidateDisplayMode::SideBySide),
            InputMode::Tl
        ));
        assert!(!should_dedupe_commit_hanji(
            &mk_cfg("tl", false, false, CandidateDisplayMode::SideBySide),
            InputMode::Tl
        ));
        assert!(!should_dedupe_commit_hanji(
            &mk_cfg("tl", true, false, CandidateDisplayMode::Combined),
            InputMode::Tl
        ));
        assert!(!should_dedupe_commit_hanji(
            &mk_cfg("tl", true, false, CandidateDisplayMode::RomanOnly),
            InputMode::Tl
        ));
        assert!(should_dedupe_commit_hanji(
            &mk_cfg("tps", false, false, CandidateDisplayMode::SideBySide),
            InputMode::Tps
        ));
        assert!(!should_dedupe_commit_hanji(
            &mk_cfg("tps", false, true, CandidateDisplayMode::SideBySide),
            InputMode::Tps
        ));
    }

    #[test]
    fn dedupe_same_commit_hanji_and_truncate_records_only_retained_group_duplicates() {
        let mut rows = vec![
            mk("a-má", Some("阿嬤"), (0, 2)),  // 0: Group A winner (kept)
            mk("a-mà", Some("阿嬤"), (0, 2)),  // 1: Group A dup before cap fills (absorbed)
            mk("a-bî", Some("阿眉"), (0, 2)),  // 2: Group B winner (fills cap=2)
            mk("a-móo", Some("阿某"), (0, 2)), // 3: Group C winner outside cap (dropped)
            mk("a-mā", Some("阿嬤"), (0, 2)),  // 4: Group A dup past cap (still absorbed!)
            mk("a-môo", Some("阿某"), (0, 2)), // 5: Group C second reading outside cap (dropped)
            mk("empty", Some(""), (0, 2)),     // 6: empty hanji outside cap (dropped, not absorbed)
            mk("none", None, (0, 2)),          // 7: None hanji outside cap (dropped, not absorbed)
        ];
        let absorbed = dedupe_same_commit_hanji_and_truncate(&mut rows, 2);

        let kept_pairs: Vec<(Option<&str>, &str)> = rows
            .iter()
            .map(|r| (r.hanji.as_deref(), r.canonical_tl.as_str()))
            .collect();
        assert_eq!(
            kept_pairs,
            vec![(Some("阿嬤"), "a-má"), (Some("阿眉"), "a-bî")]
        );

        let absorbed_pairs: Vec<(Option<&str>, &str)> = absorbed
            .iter()
            .map(|r| (r.hanji.as_deref(), r.canonical_tl.as_str()))
            .collect();
        assert_eq!(
            absorbed_pairs,
            vec![(Some("阿嬤"), "a-mà"), (Some("阿嬤"), "a-mā")]
        );

        // `hanji = None` / `Some("")` within cap survive untouched and absorb nothing.
        let mut unkeyed = vec![mk("r1", None, (0, 2)), mk("r2", Some(""), (0, 2))];
        let unkeyed_absorbed = dedupe_same_commit_hanji_and_truncate(&mut unkeyed, 2);
        assert!(unkeyed_absorbed.is_empty());
        assert_eq!(unkeyed.len(), 2);
    }

    #[test]
    fn retain_absent_from_slices_excludes_across_multiple_slices() {
        let existing = vec![mk("a-má", Some("阿嬤"), (0, 2))];
        let absorbed = vec![RawCandidate {
            canonical_tl: "a-mà".to_string(),
            roman: "A-MÀ".to_string(),
            ..mk("a-mà", Some("阿嬤"), (0, 2))
        }];
        let mut batch = vec![
            mk("a-má", Some("阿嬤"), (0, 2)), // matches `existing`
            mk("a-mà", Some("阿嬤"), (0, 2)), // matches `absorbed` via canonical_tl
            RawCandidate {
                canonical_tl: "other-tl".to_string(),
                roman: "A-MÀ".to_string(),
                ..mk("other-tl", Some("阿嬤"), (0, 2))
            }, // matches `absorbed` via recased roman
            mk("a-móo", Some("阿某"), (0, 2)), // outside retained prefix set -> kept
        ];
        retain_absent_from_slices(&[&existing, &absorbed], &mut batch);
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].hanji.as_deref(), Some("阿某"));
        assert_eq!(batch[0].canonical_tl, "a-móo");
    }
}
