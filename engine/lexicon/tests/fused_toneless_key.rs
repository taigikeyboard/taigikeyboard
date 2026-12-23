//! Engine-side contract test for the fused-toneless multi-syllable key
//! used by the Roman toneless lookup path (v3.5.8 continuous input Phase 1b).
//!
//! Background — the v3.5.8 roadmap (`docs/releases/v3.5.8/plan.md` § Phase 1b) originally
//! planned an FST-builder derivation rule that would emit an extra fused
//! toneless variant for every multi-syllable entry. Pre-impl audit on
//! 2026-05-10 (this PR) showed the upstream `notone` CSV stage already
//! produces fused `tl_notone` / `poj_notone` (`dictionary/common/notone.py`
//! strips both `\d` and `-`), and `create_fst.py` indexes those columns
//! directly. So the FST already contains a fused toneless key for every
//! multi-syllable entry without any builder change. Phase 1b is therefore
//! N/A — see roadmap §Phase 1b for the full reasoning.
//!
//! Scope of this contract — Roman toneless lookup with separator-stripped
//! keys ONLY. Out of scope: the `ⁿ` / `o͘` ↔ `nn` / `oo` ASCII-folding
//! mismatch between `tl_notone` and engine input normalization, and TPS
//! bopomofo explicit-tone keys. Both are tracked separately.
//!
//! What this test pins — given a synthetic FST whose multi-syllable entry
//! shares a fused toneless key (`tl:tsua`) with a single-syllable entry,
//! `lexicon::search::search()` must surface BOTH rowids when the user types
//! the toneless input `tsua`. Drives the Phase 3/5 走查範例 Case A
//! (`紙(syll=1) + 珠仔(syll=2)` retrieved from the same toneless input).
//!
//! Regression source-of-truth — if this test breaks, audit
//! `dictionary/common/notone.py::remove_tone` first. The character class
//! `[\d\-]` must continue to strip BOTH digits AND hyphens for multi-syllable
//! `tl_num` (e.g. `tsu1a2`) → fused `tl_notone` (`tsua`).

use lexicon::dictionary_reader::DictionaryReader;
use lexicon::prefix_index::PrefixIndex;
use lexicon::search::{self, SearchParams};
use phonetics::KeyFamily;

use crate::common::{build_tkdb_v4, write_synthetic_fst};
use test_support::write_temp;

/// Toneless input `tsua` must retrieve both the single-syllable `紙` and
/// the multi-syllable `珠仔` from a synthetic FST whose `tl:tsua` key
/// indexes both rowids. Mirrors the production pipeline's behaviour after
/// the upstream notone stage fuses `tsu1a2 → tsua`.
#[test]
fn fused_toneless_key_retrieves_single_and_multi_syllable_entries() {
    // Frequencies kept realistic and non-zero so the post-lookup
    // corpus-cost sort in `search::collect_filtered_sorted` runs against
    // sensible inputs. Assertion is membership + exact set size — an
    // exact+prefix dedup regression that returned duplicates would inflate
    // the set and trip the size check.
    let fst_path = write_synthetic_fst(
        "phase1b-fused-toneless.fst",
        &[("tl:tsua", 1), ("tl:tsua", 2)],
    );
    let dict_bytes = build_tkdb_v4(
        b"TKDB",
        &[
            (0u16, 5_000u32, 1u8, "紙", "tsuá"),
            (0u16, 100u32, 2u8, "珠仔", "tsu-á"),
        ],
    );
    let dict_path = write_temp("phase1b-fused-toneless-dict.bin", &dict_bytes);

    let prefix_index = PrefixIndex::open(&fst_path).expect("open synthetic fst");
    let dict = DictionaryReader::open(&dict_path).expect("open synthetic dict");

    let params = SearchParams {
        input: "tsua".to_string(),
        family: KeyFamily::Tl,
        limit: 10,
        enabled_sources_bitmask: u32::MAX,
    };
    let rows = search::search(&params, &prefix_index, &dict).expect("search succeeds");

    let hanji_results: Vec<&str> = rows.iter().filter_map(|r| r.hanji.as_deref()).collect();
    assert_eq!(
        hanji_results.len(),
        2,
        "exactly the two fixture entries must surface (no dedup regression): {hanji_results:?}",
    );
    assert!(
        hanji_results.contains(&"紙"),
        "single-syllable 紙 must be in results: {hanji_results:?}",
    );
    assert!(
        hanji_results.contains(&"珠仔"),
        "multi-syllable 珠仔 must be retrieved from fused toneless key: {hanji_results:?}",
    );
}

/// POJ mirror of the TL contract — `poj_notone` is also fused upstream
/// (same `remove_tone()` path), so toneless POJ input must retrieve
/// multi-syllable entries through `poj:<fused>` keys.
#[test]
fn fused_toneless_key_works_for_poj_path() {
    let fst_path = write_synthetic_fst(
        "phase1b-fused-toneless-poj.fst",
        &[("poj:chua", 1), ("poj:chua", 2)],
    );
    let dict_bytes = build_tkdb_v4(
        b"TKDB",
        &[
            (0u16, 3_134u32, 1u8, "紙", "chóa"),
            (0u16, 10u32, 2u8, "珠仔", "chu-á"),
        ],
    );
    let dict_path = write_temp("phase1b-fused-toneless-poj-dict.bin", &dict_bytes);

    let prefix_index = PrefixIndex::open(&fst_path).expect("open synthetic fst");
    let dict = DictionaryReader::open(&dict_path).expect("open synthetic dict");

    let params = SearchParams {
        input: "chua".to_string(),
        family: KeyFamily::Poj,
        limit: 10,
        enabled_sources_bitmask: u32::MAX,
    };
    let rows = search::search(&params, &prefix_index, &dict).expect("search succeeds");
    let hanji_results: Vec<&str> = rows.iter().filter_map(|r| r.hanji.as_deref()).collect();
    assert_eq!(hanji_results.len(), 2, "POJ side: {hanji_results:?}");
    assert!(hanji_results.contains(&"珠仔"));
}

/// Pin the FST byte-order behaviour for the fused toneless key — both
/// rowids must be discoverable through `lookup_exact`. We assert on the
/// set of rowids (not order), because `PrefixIndex::lookup_exact` walks
/// the FST in byte order rather than insertion order — see
/// `engine/lexicon/tests/parity.rs` for the shared expectation.
#[test]
fn lookup_exact_returns_all_rowids_under_fused_toneless_key() {
    let fst_path = write_synthetic_fst(
        "phase1b-lookup-exact.fst",
        &[("tl:tsua", 1), ("tl:tsua", 2)],
    );
    let prefix_index = PrefixIndex::open(&fst_path).expect("open synthetic fst");
    let mut rowids: Vec<u32> = prefix_index.lookup_exact("tl:tsua");
    rowids.sort_unstable();
    assert_eq!(rowids, vec![1u32, 2u32]);
}

/// The search page matches TPS glyphs literally, but `ㆤ` before the `ㄫ` key
/// also spells TL `eng` (§35, `phonetics::respell_tps_eng`): `ㆤㆭ` lists both
/// the word filed as `ㄝㄥ` and the literal `ê` + `n̂g`.
#[test]
fn e_before_the_ng_key_also_searches_eng() {
    let fst_path = write_synthetic_fst(
        "tps-eng-search.fst",
        &[("tps:ㄝㄥㄗㄝㄥ", 1), ("tps:ㆤㆭ", 2), ("tps:ㄝㆭ", 3)],
    );
    let dict_bytes = build_tkdb_v4(
        b"TKDB",
        &[
            (0u16, 25u32, 1u8, "永靖", "éng-tsēng"),
            (0u16, 10u32, 2u8, "的黃", "ê-n̂g"),
            (0u16, 10u32, 3u8, "別个", "ee-ng"),
        ],
    );
    let dict_path = write_temp("tps-eng-search-dict.bin", &dict_bytes);
    let prefix_index = PrefixIndex::open(&fst_path).expect("open synthetic fst");
    let dict = DictionaryReader::open(&dict_path).expect("open synthetic dict");
    let listed = |input: &str| -> Vec<String> {
        let params = SearchParams {
            input: input.to_string(),
            family: KeyFamily::Tps,
            limit: 10,
            enabled_sources_bitmask: u32::MAX,
        };
        let mut hanji: Vec<String> = search::search(&params, &prefix_index, &dict)
            .expect("search succeeds")
            .into_iter()
            .filter_map(|row| row.hanji)
            .collect();
        hanji.sort_unstable();
        hanji
    };

    assert_eq!(listed("ㆤㆭㄗㆤㆭ"), ["永靖"]);
    assert_eq!(listed("ㆤㄥㄗㆤㄥ"), ["永靖"]);
    let mut both = vec!["永靖".to_owned(), "的黃".to_owned()];
    both.sort_unstable();
    assert_eq!(listed("ㆤㆭ"), both);
}
