//! Whole-buffer abbreviation candidates end to end (`Start →
//! FetchAtPos`) — `behavioral-invariants.md` §46, USER
//! 2026-09-18 `ss` → 鎖匙 `só-sî`. Step 4c of
//! `composing::continuous::assemble_candidates` + `shadow::abbrev_query` +
//! `lexicon::fetch_abbrev_candidates`; the per-family face checks and the
//! sort live in `lexicon/tests/whole_buffer_abbrev.rs`, this file pins what
//! only the assembled vector shows: block order, cross-batch dedupe, the
//! span-local branch, recase, POJ render, the custom merge.
//!
//! `common::build_dictionary_fst` emits the `*_abbrev` keys like
//! `create_fst.py` does.

use composing::api::{CaretDirection, CommitScript, ContinuousPick};
use composing::{requests, Engine, Intent};
use protos::engine::composing_request::Method;
use protos::engine::{
    AppConfig, Append, CandidateDisplayMode, CandidateMessage, CellScript, CommitContinuous,
    CommitOutcome, FetchAtPos, Start, SyllableSeparator,
};

use crate::common::{
    build_dictionary_fst, build_dictionary_fst_tps_with_abbrev, build_syllables_fst,
    build_syllables_fst_tps, build_tkdb_v4, commit_text, config, config_with_display_mode,
    continuous, empty_association_bin, fetch_at_pos_response, fetch_hanji, fetch_hanji_with_custom,
    fetched_engine, install_lexicon, pick_of, send, Fetch, Row,
};
use lexicon::{CustomEntry, LearnedEntry};
use test_support::{engine_install_lock, write_temp};

/// Abbreviation-only rows under `mk` beyond the ones that are also partial
/// extensions — enough (`物件` + 30 `mó-ka` = 31) to exceed
/// `PARTIAL_PREFIX_OUTPUT_CAP` so tests confirm Step 4c stays uncapped after
/// overlap exclusion.
const MK_ABBREV_ONLY_ROWS: usize = 30;

fn fixture_rows() -> Vec<Row> {
    let mut rows = vec![
        // trace: abbrev "ss" (só + sî), toneless "sosi".
        Row {
            toneless_key: "sosi",
            hanji: "鎖匙",
            tl: "só-sî",
            syll: 2,
            freq: 100,
        },
        // trace: abbrev "ss" too, higher freq → ranks ahead of 鎖匙.
        Row {
            toneless_key: "siansenn",
            hanji: "先生",
            tl: "sian-senn",
            syll: 2,
            freq: 400,
        },
        // trace: single syllable, toneless "tse" — a partial-prefix hit for
        // `ts` that must stay ahead of every abbreviation hit.
        Row {
            toneless_key: "tse",
            hanji: "這",
            tl: "tse",
            syll: 1,
            freq: 27_958,
        },
        // trace: abbrev "tss" (leading units ts + s — `ts` is one unit).
        Row {
            toneless_key: "tsasi",
            hanji: "早時",
            tl: "tsá-sî",
            syll: 2,
            freq: 50,
        },
        // trace: `m` is a valid left-anchored syllable (毋), so buffer `mk`
        // takes the span-local branch; 物件 (abbrev "mk") must still surface.
        Row {
            toneless_key: "m",
            hanji: "毋",
            tl: "m̄",
            syll: 1,
            freq: 39_475,
        },
        Row {
            toneless_key: "mihkiann",
            hanji: "物件",
            tl: "mi̍h-kiānn",
            syll: 2,
            freq: 244,
        },
        // trace: TL abbrev "tsp" (leading units ts + p); POJ display
        // `chia̍h-pn̄g` → POJ abbrev "chp".
        Row {
            toneless_key: "tsiahpng",
            hanji: "食飯",
            tl: "tsia̍h-pn̄g",
            syll: 2,
            freq: 144,
        },
        // trace: abbrev "si" (sóo + í: a vowel-initial syllable keeps its
        // vowel, `derive_abbrev`), toneless "sooi" — `si` lists it as an
        // abbreviation row only.
        Row {
            toneless_key: "sooi",
            hanji: "所以",
            tl: "sóo-í",
            syll: 2,
            freq: 300,
        },
        // trace: abbrev "ai" AND toneless "ai" — `ai` lists it as a reading
        // row and drops the abbreviation twin (`retain_absent_from`).
        Row {
            toneless_key: "ai",
            hanji: "阿姨",
            tl: "a-î",
            syll: 2,
            freq: 300,
        },
        // trace: abbrev "am", toneless "ama" — `am` is a strict prefix of
        // the toneless key, so `am` lists it as a Step 4b prefix row and
        // drops the abbreviation twin.
        Row {
            toneless_key: "ama",
            hanji: "阿嬤",
            tl: "a-má",
            syll: 2,
            freq: 300,
        },
        // trace: issue #1352 disambiguation & boundary fixtures.
        Row {
            toneless_key: "kauiokpoo",
            hanji: "教育部",
            tl: "kàu-io̍k-pōo",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "kip",
            hanji: "級",
            tl: "kip",
            syll: 1,
            freq: 500,
        },
        Row {
            toneless_key: "kip",
            hanji: "急",
            tl: "kip",
            syll: 1,
            freq: 450,
        },
        Row {
            toneless_key: "tsinghu",
            hanji: "政府",
            tl: "tsìng-hú",
            syll: 2,
            freq: 100,
        },
        Row {
            toneless_key: "tsohue",
            hanji: "做伙",
            tl: "tsò-hué",
            syll: 2,
            freq: 231,
        },
        Row {
            toneless_key: "tangsuhue",
            hanji: "董事會",
            tl: "táng-sū-huē",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "pohoo",
            hanji: "保護",
            tl: "pó-hōo",
            syll: 2,
            freq: 100,
        },
        Row {
            toneless_key: "phah",
            hanji: "拍",
            tl: "phah",
            syll: 1,
            freq: 600,
        },
        Row {
            toneless_key: "kauhue",
            hanji: "教會",
            tl: "kàu-huē",
            syll: 2,
            freq: 100,
        },
        Row {
            toneless_key: "khi",
            hanji: "去",
            tl: "khì",
            syll: 1,
            freq: 700,
        },
        Row {
            toneless_key: "nigeh",
            hanji: "年月",
            tl: "nî-ge̍h",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "ng",
            hanji: "黃",
            tl: "n̂g",
            syll: 1,
            freq: 350,
        },
        Row {
            toneless_key: "angenna",
            hanji: "紅嬰仔",
            tl: "âng-enn-á",
            syll: 3,
            freq: 11,
        },
        Row {
            toneless_key: "iokiuiinn",
            hanji: "育幼院",
            tl: "io̍k-iù-īnn",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "angi",
            hanji: "尪姨",
            tl: "ang-î",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "aiiong",
            hanji: "愛用",
            tl: "ài-iōng",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "masiong",
            hanji: "馬上",
            tl: "má-siōng",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "msi",
            hanji: "毋是",
            tl: "m̄ sī",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "kikhilai",
            hanji: "記起來",
            tl: "kì--khí-lâi",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "kngkhilai",
            hanji: "光起來",
            tl: "kng-khí-lâi",
            syll: 3,
            freq: 32,
        },
        Row {
            toneless_key: "hoogua",
            hanji: "予我",
            tl: "hōo--guá",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "hoogua",
            hanji: "戶外",
            tl: "hōo-guā",
            syll: 2,
            freq: 100,
        },
        Row {
            toneless_key: "khilai",
            hanji: "起來",
            tl: "khí-lâi",
            syll: 2,
            freq: 506,
        },
        Row {
            toneless_key: "khilai",
            hanji: "起來",
            tl: "--khí-lâi",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "tngkhi",
            hanji: "返去",
            tl: "tńg-khì",
            syll: 2,
            freq: 257,
        },
        Row {
            toneless_key: "tngkhi",
            hanji: "--tńg-去",
            tl: "--tńg-khì",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "taiuan",
            hanji: "台灣",
            tl: "tâi-uân",
            syll: 2,
            freq: 500,
        },
        Row {
            toneless_key: "ki",
            hanji: "記",
            tl: "kì",
            syll: 1,
            freq: 200,
        },
        Row {
            toneless_key: "ngoohokkiong",
            hanji: "五福宮",
            tl: "ngóo-hok-kiong",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "nagehiki",
            hanji: "藍牙耳機",
            tl: "nâ-gê hī-ki",
            syll: 4,
            freq: 12,
        },
    ];
    // trace: toneless `mk…` AND abbrev "mk" — under buffer `mk` each of
    // these is a Step 4b partial extension (`mk` reaches one glyph into
    // the second syllable, §43 admits it) AND an abbreviation hit. High
    // freq so they lead the abbreviation pool and would eat a pre-exclude
    // cap.
    for (hanji, tl, toneless_key) in [
        ("毋肯", "m̄-khíng", "mkhing"),
        ("毋甘", "m̄-kam", "mkam"),
        ("毋管", "m̄-kuán", "mkuan"),
        ("毋驚", "m̄-kiann", "mkiann"),
        ("毋見", "m̄-kìnn", "mkinn"),
        ("毋過", "m̄-koh", "mkoh"),
        ("毋捌", "m̄-kok", "mkok"),
    ] {
        rows.push(Row {
            toneless_key,
            hanji,
            tl,
            syll: 2,
            freq: 5_000,
        });
    }
    // trace: abbrev "mk" only (toneless `moka` does not start with `mk`).
    for i in 0..MK_ABBREV_ONLY_ROWS {
        rows.push(Row {
            toneless_key: "moka",
            hanji: Box::leak(format!("詞{i}").into_boxed_str()),
            tl: "mó-ka",
            syll: 2,
            freq: 10,
        });
    }
    rows
}

fn install_fixture() {
    let rows = fixture_rows();
    let dict_path = write_temp("dictionary.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association.bin", &empty_association_bin());
    // `m7` makes `m` a lattice syllable (the span-local branch for `mk`);
    // `kip4` + strict prefix `ki3`, `a1`/`e1`/`i1`/`o1`/`u1`, `ng5` exercise
    // standalone-syllable and single-syllable collision cases.
    let syllables_path = build_syllables_fst(&[
        "m7", "tse1", "so2", "si5", "kip4", "ki3", "a1", "e1", "i1", "o1", "u1", "ng5",
    ]);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

fn fetch(raw: &str, input_mode: &str) -> Vec<CandidateMessage> {
    fetch_at_pos_response(&config(input_mode), raw, Fetch::default())
        .continuous
        .map(|c| c.candidates)
        .unwrap_or_default()
}

fn hanji(raw: &str, input_mode: &str) -> Vec<String> {
    fetch_hanji(raw, input_mode, Fetch::default())
}

// INVARIANT_CONTINUOUS_WHOLE_BUFFER_ABBREV (behavioral-invariants.md §46)
#[test]
fn ss_surfaces_abbreviated_words_after_the_literal() {
    let _lock = engine_install_lock();
    install_fixture();
    let cands = fetch("ss", "tl");
    // §34 literal keeps index 0; the abbreviation block follows, higher
    // dictionary frequency first, each committing the whole buffer.
    assert_eq!(
        (cands[0].roman.as_str(), cands[0].hanji.as_deref()),
        ("ss", None)
    );
    assert_eq!(hanji("ss", "tl"), vec!["先生", "鎖匙"], "{cands:?}");
    let sosi = &cands[2];
    assert_eq!(sosi.roman, "só-sî");
    assert_eq!(sosi.consumed_span_end, 2);
}

#[test]
fn abbreviation_block_trails_partial_hits() {
    let _lock = engine_install_lock();
    install_fixture();
    // `ts` is a valid onset and one leading unit: the single-syllable
    // partial hit 這 keeps its place; 早時 abbreviates to `tss`, not `ts`,
    // and 食飯 to `tsp`, so neither joins the `ts` strip.
    assert_eq!(hanji("ts", "tl"), vec!["這"]);
    // `tss` has no syllabic reading: the abbreviation block is all there is.
    assert_eq!(hanji("tss", "tl"), vec!["早時"]);
    assert_eq!(hanji("tsp", "tl"), vec!["食飯"]);
}

#[test]
fn span_local_branch_dedupes_partial_overlap_before_capping() {
    let _lock = engine_install_lock();
    install_fixture();
    // `mk`: `m` is a lattice syllable so the fetch takes the span-local
    // branch (毋); the seven `m̄-k…` rows arrive as Step 4b partial
    // extensions AND as abbreviation hits and must show once; Step 4c is
    // uncapped, so `物件` + all 30 `mó-ka` rows survive alongside them
    // (`7 + 1 + MK_ABBREV_ONLY_ROWS = 38` two-syllable rows).
    // Every two-syllable row covers the whole input, so 毋 — covering only
    // `m` — follows them all (tier first, USER 2026-10-12). Within `tier = 0`,
    // `coverage_kind_rank` puts the Step 4c abbreviation block ahead of the
    // seven Step 4b partial extensions.
    let cands = fetch("mk", "tl");
    let hanji: Vec<&str> = cands.iter().filter_map(|c| c.hanji.as_deref()).collect();
    assert_eq!(hanji.last(), Some(&"毋"), "{hanji:?}");
    assert_eq!(hanji[0], "物件", "abbreviation first: {hanji:?}");
    let partials = &hanji[hanji.len() - 8..hanji.len() - 1];
    assert!(
        partials
            .iter()
            .all(|word| word.starts_with('毋') && word.chars().count() == 2),
        "the partial extensions follow the abbreviations: {hanji:?}"
    );
    let distinct: std::collections::HashSet<&str> = hanji.iter().copied().collect();
    assert_eq!(
        distinct.len(),
        hanji.len(),
        "no candidate shown twice: {hanji:?}"
    );
    let two_syllable = cands.iter().filter(|c| c.syllable_count == 2).count();
    assert_eq!(
        two_syllable,
        7 + 1 + MK_ABBREV_ONLY_ROWS,
        "7 partial overlaps + uncapped abbreviation block; got {hanji:?}"
    );
    let mihkiann = cands
        .iter()
        .find(|c| c.hanji.as_deref() == Some("物件"))
        .expect("物件 via the span-local branch");
    assert_eq!(mihkiann.consumed_span_end, 2);
    assert_eq!(mihkiann.syllable_count, 2, "record's own syllable count");
}

#[test]
fn uppercase_buffer_recases_the_abbreviated_roman() {
    let _lock = engine_install_lock();
    install_fixture();
    let cands = fetch("SS", "tl");
    let sosi = cands
        .iter()
        .find(|c| c.hanji.as_deref() == Some("鎖匙"))
        .expect("鎖匙");
    assert_eq!(sosi.roman, "SÓ-SÎ");
}

#[test]
fn syllabic_and_separated_buffers_get_no_abbreviation_hits() {
    let _lock = engine_install_lock();
    install_fixture();
    // `s` alone: one glyph, no word abbreviates to it; `s s` / `ss2` / `s-`
    // carry spaces, digits or trailing hyphens and stay on the syllable paths.
    for raw in ["s", "s s", "ss2", "s-"] {
        let hanji = hanji(raw, "tl");
        assert!(
            !hanji.iter().any(|h| h == "鎖匙" || h == "先生"),
            "{raw:?} must not surface abbreviation hits; got {hanji:?}"
        );
    }
    // `sosi` (the syllables) reaches 鎖匙 through the toneless key as before.
    assert!(hanji("sosi", "tl").iter().any(|h| h == "鎖匙"));
}

#[test]
fn poj_mode_matches_the_poj_abbreviation_and_renders_poj() {
    let _lock = engine_install_lock();
    install_fixture();
    // POJ `chia̍h-pn̄g` abbreviates to `chp` (TL `tsp` is not a POJ key).
    let cands = fetch("chp", "poj");
    let tsiahpng = cands
        .iter()
        .find(|c| c.hanji.as_deref() == Some("食飯"))
        .unwrap_or_else(|| panic!("食飯 via poj-abbrev:chp; got {cands:?}"));
    assert_eq!(tsiahpng.roman, "chia̍h-pn̄g", "POJ presentation");
    assert_eq!(tsiahpng.canonical_tl, "tsia̍h-pn̄g", "identity stays TL");
    assert!(!hanji("tsp", "poj").iter().any(|h| h == "食飯"));
    assert!(!hanji("chp", "tl").iter().any(|h| h == "食飯"));
    // `ss` is the same acronym in both scripts.
    assert!(hanji("ss", "poj").iter().any(|h| h == "鎖匙"));
}

#[test]
fn tps_initials_match_the_tps_abbreviation() {
    let _lock = engine_install_lock();
    install_fixture();
    let cands = fetch("ㄙㄒ", "tps");
    let sosi = cands
        .iter()
        .find(|c| c.hanji.as_deref() == Some("鎖匙"))
        .unwrap_or_else(|| panic!("鎖匙 via tps:ㄙㄒ; got {cands:?}"));
    assert_eq!(sosi.consumed_span_end, 6, "TPS span is UTF-8 bytes");
    // A tone mark on the tail disqualifies the buffer.
    assert!(!hanji("ㄙㄒˊ", "tps").iter().any(|h| h == "鎖匙"));
}

#[test]
fn custom_entry_sharing_the_abbreviated_word_shows_once() {
    let _lock = engine_install_lock();
    install_fixture();
    // A custom 鎖匙 `só-sî` answers `ss` in the abbreviation block, by the
    // exact-face rule a dictionary row answers to (whole-buffer synth,
    // source rank 0). The dictionary's own 鎖匙 collapses onto it — same
    // `(roman, hanji, span)` — and, as the user's own word, it leads the
    // block (`custom_lead`, USER 2026-10-12).
    let hanji = fetch_hanji_with_custom(
        "ss",
        "tl",
        vec![CustomEntry {
            roman: "só-sî".into(),
            hanji: Some("鎖匙".into()),
        }],
    );
    assert_eq!(
        hanji,
        vec!["鎖匙", "先生"],
        "custom first, dictionary 鎖匙 deduped onto it"
    );
}

#[test]
fn a_learned_phrase_joins_the_block_on_its_own_face_only() {
    let _lock = engine_install_lock();
    install_fixture();
    // trace: `derive_abbrev("sù-sîn")` → `ss` (no fixture row carries 四神).
    // The store hands the phrase over for `ss`; the block takes it as an
    // abbreviation row over the whole buffer.
    let phrase = LearnedEntry {
        hanji: "四神".into(),
        canonical_tl: "sù-sîn".into(),
    };
    let with_phrase = || Fetch {
        abbreviated_learned: vec![phrase.clone()],
        ..Fetch::default()
    };
    let (_, ss) = listed("ss", &config("tl"), with_phrase());
    let row = row_of(&ss, "四神", 2);
    assert_eq!(row.canonical_tl, "sù-sîn");
    // A row handed over for a buffer that is not its face (`ms`, a valid
    // abbreviation shape) fails closed: never listed.
    let (_, ms) = listed("ms", &config("tl"), with_phrase());
    assert!(
        ms.iter().all(|c| c.hanji.as_deref() != Some("四神")),
        "{ms:?}"
    );
}

//
// A pick is an abbreviation pick when it names a row the last fetch listed
// as a whole-buffer abbreviation (`COVERAGE_KIND_ABBREV`) for the same
// composing state — the row whose rank the pick should raise. These fetch
// the list, then pick a row from it, as a platform does.

/// A fresh engine composing `raw` under `config`, and the list a fetch with
/// `fetch` answered (recorded on the engine, `requests::apply`).
fn listed(raw: &str, config: &AppConfig, fetch: Fetch) -> (Engine, Vec<CandidateMessage>) {
    let (engine, response) = fetched_engine(config, raw, fetch);
    let candidates = response
        .continuous
        .map(|c| c.candidates)
        .unwrap_or_default();
    (engine, candidates)
}

/// The first listed cell of `hanji` consuming `end` bytes.
fn row_of<'a>(candidates: &'a [CandidateMessage], hanji: &str, end: u32) -> &'a CandidateMessage {
    candidates
        .iter()
        .find(|c| c.hanji.as_deref() == Some(hanji) && c.consumed_span_end == end)
        .unwrap_or_else(|| panic!("no {hanji} ending at {end}: {candidates:?}"))
}

/// Whether the pick `intent` counted as an abbreviation pick; `None` when it
/// counted nothing.
fn abbreviation(engine: &mut Engine, intent: Intent, config: &AppConfig) -> Option<bool> {
    engine
        .apply_learning(intent, config)
        .learning
        .usage
        .map(|usage| usage.abbreviation)
}

#[test]
fn a_pick_of_a_listed_abbreviation_row_is_an_abbreviation_pick() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let (mut engine, candidates) = listed("si", &config, Fetch::default());
    let sooi = pick_of(row_of(&candidates, "所以", 2), CommitScript::Lead);
    assert_eq!(abbreviation(&mut engine, sooi, &config), Some(true));
}

#[test]
fn a_pick_of_the_words_full_row_is_a_reading_pick() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let (mut engine, candidates) = listed("ai", &config, Fetch::default());
    let ai = pick_of(row_of(&candidates, "阿姨", 2), CommitScript::Lead);
    assert_eq!(abbreviation(&mut engine, ai, &config), Some(false));
}

// The root cause (PR #1057 follow-up): `am` is both 阿嬤's abbreviation and a
// strict prefix of its toneless key `ama`; the list shows the prefix row, so
// the pick must raise the reading weight that row ranks by.
#[test]
fn a_pick_of_the_words_prefix_row_is_a_reading_pick() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let (mut engine, candidates) = listed("am", &config, Fetch::default());
    let ama = pick_of(row_of(&candidates, "阿嬤", 2), CommitScript::Lead);
    assert_eq!(abbreviation(&mut engine, ama, &config), Some(false));
}

#[test]
fn a_word_typed_in_full_is_a_reading_pick() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let (mut engine, candidates) = listed("sooi", &config, Fetch::default());
    let sooi = pick_of(row_of(&candidates, "所以", 4), CommitScript::Lead);
    assert_eq!(abbreviation(&mut engine, sooi, &config), Some(false));
}

#[test]
fn a_pick_with_no_fetch_before_it_is_a_reading_pick() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let (_, candidates) = listed("si", &config, Fetch::default());
    let sooi = pick_of(row_of(&candidates, "所以", 2), CommitScript::Lead);
    let mut unfetched = Engine::new();
    unfetched.apply(Intent::Start { text: "si".into() }, &config);
    assert_eq!(abbreviation(&mut unfetched, sooi, &config), Some(false));
}

// The record is keyed on what the list was built from (tail, nailed, list
// start), not on the keystrokes that led there: typing `a` after `si`
// leaves a record for `si` that a pick under `sia` does not match; deleting
// back to `si` restores the state the list was fetched for, whose list a
// refetch would answer the same, so the pick counts as an abbreviation.
#[test]
fn the_record_matches_the_state_it_was_listed_for() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let (mut engine, candidates) = listed("si", &config, Fetch::default());
    let sooi = pick_of(row_of(&candidates, "所以", 2), CommitScript::Lead);
    let mut typed_on = engine.clone();
    typed_on.apply(Intent::Append { ch: "a".into() }, &config);
    assert_eq!(
        abbreviation(&mut typed_on, sooi.clone(), &config),
        Some(false)
    );
    engine.apply(Intent::Append { ch: "a".into() }, &config);
    engine.apply(Intent::DeleteBackward, &config);
    assert_eq!(abbreviation(&mut engine, sooi, &config), Some(true));
}

// Moving the caret changes the caret-scoped listing basis (`CaretPrefix(2)` →
// `CaretPrefix(1)`): out-of-scope picks are ignored, a fetch at `s|i` replaces
// the record with `CaretPrefix(1)`'s rows, and returning to `si|` without
// refetching no longer matches the overwritten record until fetched again.
#[test]
fn a_caret_move_invalidates_the_record_until_back_in_scope() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let (mut engine, candidates) = listed("si", &config, Fetch::default());
    let sooi = pick_of(row_of(&candidates, "所以", 2), CommitScript::Lead);
    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Left),
        },
        &config,
    );
    assert_eq!(abbreviation(&mut engine, sooi.clone(), &config), None);
    requests::apply(Fetch::default().intent(), &mut engine, &config);
    engine.apply(
        Intent::MoveCaret {
            direction: Some(CaretDirection::Right),
        },
        &config,
    );
    assert_eq!(
        abbreviation(&mut engine.clone(), sooi.clone(), &config),
        Some(false)
    );
    requests::apply(Fetch::default().intent(), &mut engine, &config);
    assert_eq!(abbreviation(&mut engine, sooi, &config), Some(true));
}

// Hanji with Romanization splits a row into a Hanji cell and a roman cell;
// both carry the row's identity, so the roman cell counts as the row does.
#[test]
fn the_roman_cell_of_an_abbreviation_row_is_an_abbreviation_pick() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config_with_display_mode("tl", CandidateDisplayMode::Combined as i32);
    let (mut engine, candidates) = listed("si", &config, Fetch::default());
    let roman_cell = candidates
        .iter()
        .find(|c| c.display_text == "所以" && c.cell_script() == CellScript::Roman)
        .unwrap_or_else(|| panic!("a roman cell of 所以: {candidates:?}"));
    let pick = pick_of(roman_cell, CommitScript::Roman);
    assert_eq!(abbreviation(&mut engine, pick, &config), Some(true));
}

// trace: a custom 你好 `lí-hó` abbreviates to `lh` (`derive_custom_search_keys`
// abbrev form); the custom merge lists it as a whole-buffer
// `COVERAGE_KIND_ABBREV` synth (`merge_user_abbreviations`).
#[test]
fn a_custom_abbreviation_row_is_an_abbreviation_pick() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let fetch = Fetch {
        custom: vec![CustomEntry {
            roman: "lí-hó".into(),
            hanji: Some("你好".into()),
        }],
        ..Fetch::default()
    };
    let (mut engine, candidates) = listed("lh", &config, fetch);
    let pick = pick_of(row_of(&candidates, "你好", 2), CommitScript::Lead);
    assert_eq!(abbreviation(&mut engine, pick, &config), Some(true));
}

#[test]
fn a_pick_confirmed_with_a_literal_counts_as_the_row_does() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let (mut engine, candidates) = listed("si", &config, Fetch::default());
    let row = row_of(&candidates, "所以", 2);
    let confirm = Intent::ConfirmCompositionThenInsert {
        candidate: Some(ContinuousPick {
            canonical_text: row.display_text.clone(),
            association_tl: row.canonical_tl.clone(),
            hanji: row.hanji.clone(),
            consumed_bytes: row.consumed_span_end as usize,
            syllable_count: row.syllable_count as u8,
            script: Some(CommitScript::Lead),
            roman: row.roman.clone(),
            listing_token: None,
        }),
        text: "，".into(),
    };
    assert_eq!(abbreviation(&mut engine, confirm, &config), Some(true));
}

/// The wire pick of 所以's whole-buffer row under `si`.
fn sooi_pick(config: &AppConfig) -> Method {
    let (_, candidates) = listed("si", config, Fetch::default());
    let row = row_of(&candidates, "所以", 2);
    Method::CommitContinuous(CommitContinuous {
        canonical_text: row.display_text.clone(),
        association_tl: row.canonical_tl.clone(),
        hanji: row.hanji.clone(),
        consumed_bytes: row.consumed_span_end,
        syllable_count: row.syllable_count,
        script: protos::engine::CommitScript::Lead as i32,
        roman: row.roman.clone(),
        listing_token: None,
    })
}

#[test]
fn a_new_generation_forgets_the_record() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let sooi = sooi_pick(&config);
    let fetched = |generation_after: u64| {
        let handle = continuous("si", 1, &config);
        send(
            &handle,
            1,
            Method::FetchAtPos(FetchAtPos::default()),
            &config,
        );
        // A new context composes the same buffer again (the drop resets).
        send(
            &handle,
            generation_after,
            Method::Start(Start { text: "si".into() }),
            &config,
        );
        handle
    };
    let same = fetched(1);
    let applied = send(&same, 1, sooi.clone(), &config);
    assert_eq!(applied.learning.usage.map(|u| u.abbreviation), Some(true));
    let reset = fetched(2);
    let applied = send(&reset, 2, sooi, &config);
    assert_eq!(applied.learning.usage.map(|u| u.abbreviation), Some(false));
}

// A worker-thread fetch answers from a clone; one for `s` finishing after the
// main thread typed `i` (and the `si` fetch landed) must not replace the `si`
// record — `si`'s 所以 abbreviation row would be forgotten.
#[test]
fn a_fetch_landing_after_the_state_moved_on_is_dropped() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let sooi = sooi_pick(&config);
    let handle = continuous("s", 1, &config);
    let stale = handle.engine_at(1).expect("generation 1");
    send(
        &handle,
        1,
        Method::Append(Append { char: "i".into() }),
        &config,
    );
    send(
        &handle,
        1,
        Method::FetchAtPos(FetchAtPos::default()),
        &config,
    );
    let (_, listing) = requests::query_listing(&Fetch::default().intent(), &stale, &config);
    let listing = listing.expect("composing `s`");
    handle.remember_listing(1, Some(listing), &config);
    let applied = send(&handle, 1, sooi, &config);
    assert_eq!(applied.learning.usage.map(|u| u.abbreviation), Some(true));
}

// A fetch from an older generation is dropped even when the new generation
// composes the same buffer: the `si` listing it carries matches the state, so
// only the generation check stops it.
#[test]
fn a_fetch_from_an_older_generation_is_dropped() {
    let _lock = engine_install_lock();
    install_fixture();
    let config = config("tl");
    let sooi = sooi_pick(&config);
    let handle = continuous("si", 1, &config);
    let older = handle.engine_at(1).expect("generation 1");
    let (_, listing) = requests::query_listing(&Fetch::default().intent(), &older, &config);
    let listing = listing.expect("composing `si`");
    // A new context composes the same buffer again (the drop resets).
    send(
        &handle,
        2,
        Method::Start(Start { text: "si".into() }),
        &config,
    );
    handle.remember_listing(1, Some(listing), &config);
    let applied = send(&handle, 2, sooi, &config);
    assert_eq!(applied.learning.usage.map(|u| u.abbreviation), Some(false));
}

#[test]
fn hyphenated_abbreviations_disambiguate_syllable_boundaries() {
    let _lock = engine_install_lock();
    install_fixture();

    // Unhyphenated `kip` collides with single-syllable readings (級/急 lead
    // 教育部); `k-i-p` isolates 3-syllable 教育部, and `k-i` does not reach it.
    let plain_kip = hanji("kip", "tl");
    assert_eq!(plain_kip[0], "級", "{plain_kip:?}");
    assert!(plain_kip.contains(&"教育部".to_string()));
    assert_eq!(hanji("k-i-p", "tl"), vec!["教育部"]);
    assert!(!hanji("k-i", "tl").contains(&"教育部".to_string()));

    // `ts-h` vs `t-s-h` vs unhyphenated `tsh`.
    assert_eq!(hanji("ts-h", "tl"), vec!["做伙", "政府"]);
    assert_eq!(hanji("t-s-h", "tl"), vec!["董事會"]);
    let plain_tsh = hanji("tsh", "tl");
    assert!(plain_tsh.contains(&"做伙".to_string()));
    assert!(plain_tsh.contains(&"董事會".to_string()));

    // `p-h`, `k-h`, `n-g` avoid single-syllable initials `ph`, `kh`, `ng`.
    assert_eq!(hanji("p-h", "tl"), vec!["保護"]);
    assert_eq!(hanji("k-h", "tl"), vec!["教會"]);
    assert_eq!(hanji("n-g", "tl"), vec!["年月"]);
}

#[test]
fn standalone_syllable_segments_still_fire_abbreviations() {
    let _lock = engine_install_lock();
    install_fixture();

    assert_eq!(hanji("a-e-a", "tl"), vec!["紅嬰仔"]);
    assert_eq!(hanji("i-i-i", "tl"), vec!["育幼院"]);

    // `a-i`: 阿姨 is a reading pick (`FULL`), while 尪姨/愛用 come from `ABBREV`.
    let cfg = config("tl");
    let (mut engine, cands) = listed("a-i", &cfg, Fetch::default());
    let words: Vec<&str> = cands.iter().filter_map(|c| c.hanji.as_deref()).collect();
    assert_eq!(words, vec!["阿姨", "尪姨", "愛用"]);
    assert_eq!(
        abbreviation(
            &mut engine.clone(),
            pick_of(row_of(&cands, "阿姨", 3), CommitScript::Lead),
            &cfg
        ),
        Some(false)
    );
    assert_eq!(
        abbreviation(
            &mut engine,
            pick_of(row_of(&cands, "尪姨", 3), CommitScript::Lead),
            &cfg
        ),
        Some(true)
    );

    // `m-k` reaches 物件 ahead of front-segment 毋; `m-s` reaches 馬上 and 毋是.
    let mk = hanji("m-k", "tl");
    assert_eq!(mk.first().map(String::as_str), Some("物件"), "{mk:?}");
    assert!(mk.contains(&"毋".to_string()), "{mk:?}");
    let ms = hanji("m-s", "tl");
    assert!(ms.contains(&"馬上".to_string()), "{ms:?}");
    assert!(ms.contains(&"毋是".to_string()), "{ms:?}");
}

#[test]
fn interior_single_hyphen_matches_any_boundary_and_double_hyphen_filters_khinsiann() {
    let _lock = engine_install_lock();
    install_fixture();

    // `k-kh-l` matches both plain `-` and khinsiann `--`, keeping `--` intact.
    let k_kh_l = fetch("k-kh-l", "tl");
    let k_kh_l_words: Vec<(&str, &str)> = k_kh_l
        .iter()
        .filter_map(|c| c.hanji.as_deref().map(|h| (h, c.roman.as_str())))
        .collect();
    assert_eq!(
        k_kh_l_words,
        vec![("光起來", "kng-khí-lâi"), ("記起來", "kì--khí-lâi")]
    );

    // `k--kh-l` and `k---kh-l` filter to khinsiann `--` at boundary 1.
    assert_eq!(hanji("k--kh-l", "tl"), vec!["記起來"]);
    assert_eq!(hanji("k---kh-l", "tl"), vec!["記起來"]);

    // `h-g` matches both `予我` and `戶外`; `h--g` filters to `予我`.
    assert_eq!(hanji("h-g", "tl"), vec!["戶外", "予我"]);
    assert_eq!(hanji("h--g", "tl"), vec!["予我"]);

    // §55 `render_typed_separators` skips `COVERAGE_KIND_ABBREV`: `m-ts` keeps
    // `m̄--tsai` intact even though leading `m` aligns phonetically. Injected as
    // a learned phrase so it enters strictly via Step 4c rather than Step 4b.
    let (_, m_ts) = listed(
        "m-ts",
        &config("tl"),
        Fetch {
            abbreviated_learned: vec![LearnedEntry {
                hanji: "毋知".into(),
                canonical_tl: "m̄--tsai".into(),
            }],
            ..Fetch::default()
        },
    );
    let row = row_of(&m_ts, "毋知", 4);
    assert_eq!(row.roman, "m̄--tsai");
}

#[test]
fn trailing_hyphen_and_mixed_syllables_suppress_abbreviations() {
    let _lock = engine_install_lock();
    install_fixture();

    for raw in [
        "k-i-", "k-i-p-", "s-s-", "ss-", "kau-i-p", "k-iok-p", "k-i-poo", "ka-i-p", "k-i-p2",
        "k i p",
    ] {
        let words = hanji(raw, "tl");
        assert!(
            !words.contains(&"教育部".to_string()) && !words.contains(&"鎖匙".to_string()),
            "{raw:?} must suppress abbreviations; got {words:?}"
        );
    }
}

#[test]
fn leading_hyphens_apply_boundary_zero_rule_and_leading_run_rendering() {
    let _lock = engine_install_lock();
    install_fixture();

    // Buffer-start leading `-` rejects `--`-opening rows; `--` admits both.
    let single_khl: Vec<String> = fetch("-kh-l", "tl")
        .into_iter()
        .filter(|c| c.hanji.is_some())
        .map(|c| c.roman)
        .collect();
    assert_eq!(single_khl, vec!["-khí-lâi"]);

    let double_khl: Vec<String> = fetch("--kh-l", "tl")
        .into_iter()
        .filter(|c| c.hanji.is_some())
        .map(|c| c.roman)
        .collect();
    assert_eq!(double_khl, vec!["--khí-lâi"]);

    let pairs = |raw: &str| -> Vec<(String, String)> {
        fetch(raw, "tl")
            .into_iter()
            .filter_map(|c| c.hanji.map(|h| (h, c.canonical_tl)))
            .collect()
    };
    assert_eq!(
        pairs("-t-kh"),
        vec![("-返去".to_string(), "tńg-khì".to_string())]
    );
    assert_eq!(
        pairs("--t-kh"),
        vec![
            ("--返去".to_string(), "tńg-khì".to_string()),
            ("--tńg-去".to_string(), "--tńg-khì".to_string()),
        ]
    );
    assert_eq!(
        pairs("-tkh"),
        vec![("-返去".to_string(), "tńg-khì".to_string())]
    );
    assert_eq!(
        pairs("--tkh"),
        vec![
            ("--返去".to_string(), "tńg-khì".to_string()),
            ("--tńg-去".to_string(), "--tńg-khì".to_string()),
        ]
    );

    // Buffer-start leading run renders on Hanji too (`-k-i-p`).
    let single_kip = fetch("-k-i-p", "tl");
    let kip_row = row_of(&single_kip, "-教育部", 6);
    assert_eq!(kip_row.roman, "-kàu-io̍k-pōo");
    assert_eq!(kip_row.display_text, "教育部");

    // Mid-sentence: nail `記`, then type `--kh-l`, pick `起來`, and verify
    // `記--起來` / `記--起-來` + abbreviation attribution.
    let mut cfg = config("tl");
    cfg.is_hanji_first = true;
    cfg.khinsiann_in_hanji = true;
    let handle = continuous("ki--kh-l", 1, &cfg);
    let initial = send(&handle, 1, Method::FetchAtPos(FetchAtPos::default()), &cfg)
        .response
        .continuous
        .expect("initial list");
    let ki_row = row_of(&initial.candidates, "記", 2);
    send(
        &handle,
        1,
        Method::CommitContinuous(CommitContinuous {
            canonical_text: ki_row.display_text.clone(),
            association_tl: ki_row.canonical_tl.clone(),
            hanji: ki_row.hanji.clone(),
            consumed_bytes: ki_row.consumed_span_end,
            syllable_count: ki_row.syllable_count,
            script: protos::engine::CommitScript::Lead as i32,
            roman: ki_row.roman.clone(),
            listing_token: None,
        }),
        &cfg,
    );
    let tail_list = send(&handle, 1, Method::FetchAtPos(FetchAtPos::default()), &cfg)
        .response
        .continuous
        .expect("tail list");
    let khl_row = tail_list
        .candidates
        .iter()
        .find(|c| c.display_text == "起來" && c.canonical_tl == "khí-lâi")
        .unwrap_or_else(|| panic!("expected 起來 on `--kh-l`: {:?}", tail_list.candidates));
    assert_eq!(khl_row.hanji.as_deref(), Some("--起-來"));
    assert_eq!(khl_row.roman, "--khí-lâi");
    let committed = send(
        &handle,
        1,
        Method::CommitContinuous(CommitContinuous {
            canonical_text: khl_row.display_text.clone(),
            association_tl: khl_row.canonical_tl.clone(),
            hanji: khl_row.hanji.clone(),
            consumed_bytes: khl_row.consumed_span_end,
            syllable_count: khl_row.syllable_count,
            script: protos::engine::CommitScript::Lead as i32,
            roman: khl_row.roman.clone(),
            listing_token: None,
        }),
        &cfg,
    );
    assert_eq!(
        committed.response.commit.as_ref().map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert_eq!(
        commit_text(&committed.response).as_deref(),
        Some("記--起-來")
    );
    assert_eq!(committed.learning.usage.map(|u| u.abbreviation), Some(true));
    assert_eq!(
        committed
            .learning
            .composition
            .as_ref()
            .map(|c| c.entry.canonical_tl.as_str()),
        Some("kì--khí-lâi")
    );
}

#[test]
fn hyphenated_abbreviations_preserve_presentation_features() {
    let _lock = engine_install_lock();
    install_fixture();

    // Recasing (`K-I-P`, `K-i-p`, `--KH-L`).
    assert_eq!(
        row_of(&fetch("K-I-P", "tl"), "教育部", 5).roman,
        "KÀU-IO̍K-PŌO"
    );
    assert_eq!(
        row_of(&fetch("K-i-p", "tl"), "教育部", 5).roman,
        "Kàu-io̍k-pōo"
    );
    assert_eq!(
        row_of(&fetch("--KH-L", "tl"), "--起來", 6).roman,
        "--KHÍ-LÂI"
    );

    // POJ mode (`ch-p`, `ch-h`, `t-s-h`, `t-o`).
    let ch_p = fetch("ch-p", "poj");
    let tsiahpng = row_of(&ch_p, "食飯", 4);
    assert_eq!(tsiahpng.roman, "chia̍h-pn̄g");
    assert_eq!(tsiahpng.canonical_tl, "tsia̍h-pn̄g");
    assert_eq!(row_of(&fetch("ch-h", "poj"), "政府", 4).roman, "chèng-hú");
    assert_eq!(
        row_of(&fetch("t-s-h", "poj"), "董事會", 5).roman,
        "táng-sū-hōe"
    );
    assert_eq!(row_of(&fetch("t-o", "poj"), "台灣", 3).roman, "tâi-oân");

    // Syllable Separator (§49): Space & None.
    let space_cfg = AppConfig {
        syllable_separator: SyllableSeparator::Space as i32,
        ..config("tl")
    };
    let (_, space_rows) = listed("k-i-p", &space_cfg, Fetch::default());
    assert_eq!(row_of(&space_rows, "教育部", 5).roman, "kàu io̍k pōo");
    let none_cfg = AppConfig {
        syllable_separator: SyllableSeparator::None as i32,
        ..config("tl")
    };
    let (_, none_rows) = listed("k-i-p", &none_cfg, Fetch::default());
    assert_eq!(row_of(&none_rows, "教育部", 5).roman, "kàuio̍kpōo");

    // Hàn-Lô lām (§42): roman twin offered alongside Hanji.
    let hanlo_cfg = AppConfig {
        han_lo_mixed: true,
        is_hanji_first: true,
        ..config("tl")
    };
    let (_, hanlo_rows) = listed("k-i-p", &hanlo_cfg, Fetch::default());
    assert!(
        hanlo_rows
            .iter()
            .any(|c| c.hanji.is_none() && c.roman == "kàu-io̍k-pōo"),
        "{hanlo_rows:?}"
    );

    // `f` → `-` (§62).
    let f_hyphen_cfg = AppConfig {
        f_types_hyphen: true,
        ..config("tl")
    };
    let mut engine = Engine::new();
    for key in ["k", "f", "i", "f", "p"] {
        engine.apply(Intent::Append { ch: key.into() }, &f_hyphen_cfg);
    }
    let resp = requests::apply(Fetch::default().intent(), &mut engine, &f_hyphen_cfg);
    let f_hyphen_cands = resp.continuous.expect("list").candidates;
    assert_eq!(row_of(&f_hyphen_cands, "教育部", 5).roman, "kàu-io̍k-pōo");
}

#[test]
fn hyphenated_and_unhyphenated_abbreviations_share_abbrev_learning_bucket() {
    let _lock = engine_install_lock();
    install_fixture();

    let cfg = config("tl");
    let (mut engine, cands) = listed("k-i-p", &cfg, Fetch::default());
    let kau_row = row_of(&cands, "教育部", 5);
    assert_eq!(
        abbreviation(&mut engine, pick_of(kau_row, CommitScript::Lead), &cfg),
        Some(true)
    );

    // Selecting 教育部 once through `k-i-p` records an abbreviation pick;
    // when that `abbrev_count` is present, plain `kip` promotes 教育部 ahead
    // of never-picked single-syllable `kip` readings (級 / 急).
    let mut freq = ranking::FrequencyMap::new();
    freq.insert(
        "教育部".to_string(),
        "kàu-io̍k-pōo".to_string(),
        ranking::FrequencyData {
            abbrev_count: 1,
            abbrev_last_used_ms: crate::common::NOW_MS,
            ..Default::default()
        },
    );
    let mut plain_engine = crate::common::continuous_engine(&cfg, "kip");
    let resp = requests::apply(
        Intent::FetchAtPos {
            now_ms: crate::common::NOW_MS,
            literal_roman_candidate_disabled: false,
            user_rows: composing::UserRows {
                frequency: freq,
                ..Default::default()
            },
            context: ranking::ContextRanks::empty().clone(),
        },
        &mut plain_engine,
        &cfg,
    );
    let plain_list = resp.continuous.expect("list");
    let plain_hanji: Vec<&str> = plain_list
        .candidates
        .iter()
        .filter_map(|c| c.hanji.as_deref())
        .collect();
    assert_eq!(plain_hanji[0], "教育部", "{plain_hanji:?}");
    assert!(plain_hanji.contains(&"級"));
}

#[test]
fn hyphenated_abbreviations_cover_custom_and_learned_entries() {
    let _lock = engine_install_lock();
    install_fixture();

    let custom = vec![
        CustomEntry {
            roman: "Tân Kiàn-tiong".into(),
            hanji: Some("陳建中".into()),
        },
        CustomEntry {
            roman: "chia̍h-pn̄g".into(),
            hanji: Some("食飯".into()),
        },
        CustomEntry {
            roman: "--kài-hó".into(),
            hanji: Some("蓋好".into()),
        },
    ];

    assert_eq!(
        fetch_hanji_with_custom("t-k-t", "tl", custom.clone()),
        vec!["陳建中"]
    );
    assert!(fetch_hanji_with_custom("ts-p", "tl", custom.clone()).contains(&"食飯".to_string()));
    assert!(fetch_hanji_with_custom("ch-p", "poj", custom.clone()).contains(&"食飯".to_string()));

    // Leading `-` rejects custom `--kài-hó` (`-蓋好`); `--` admits it.
    let single_kh = fetch_hanji_with_custom("-k-h", "tl", custom.clone());
    assert!(
        !single_kh.iter().any(|h| h.contains("蓋好")),
        "leading `-` must reject `--`-opening custom entry: {single_kh:?}"
    );
    let double_kh = fetch_at_pos_response(
        &config("tl"),
        "--k-h",
        Fetch {
            custom,
            ..Default::default()
        },
    )
    .continuous
    .expect("list")
    .candidates;
    assert!(double_kh
        .iter()
        .any(|c| c.hanji.as_deref() == Some("--蓋好") && c.roman == "--kài-hó"));

    // Learned phrases: `我欲食飯` via `g-b-ts-p`, `記起來` via `k-kh-l` and `k--kh-l`.
    let gbtsp = LearnedEntry {
        hanji: "我欲食飯".into(),
        canonical_tl: "guá beh tsia̍h-pn̄g".into(),
    };
    let (_, gbtsp_rows) = listed(
        "g-b-ts-p",
        &config("tl"),
        Fetch {
            abbreviated_learned: vec![gbtsp],
            ..Fetch::default()
        },
    );
    assert_eq!(
        row_of(&gbtsp_rows, "我欲食飯", 8).canonical_tl,
        "guá beh tsia̍h-pn̄g"
    );

    let kkhl = LearnedEntry {
        hanji: "記起來".into(),
        canonical_tl: "kì--khí-lâi".into(),
    };
    let kkhl_plain = LearnedEntry {
        hanji: "記起來".into(),
        canonical_tl: "kì-khí-lâi".into(),
    };
    let (_, k_dd_rows) = listed(
        "k--kh-l",
        &config("tl"),
        Fetch {
            abbreviated_learned: vec![kkhl, kkhl_plain],
            ..Fetch::default()
        },
    );
    let hit = row_of(&k_dd_rows, "記起來", 7);
    assert_eq!(hit.canonical_tl, "kì--khí-lâi");
}

#[test]
fn mixed_style_partial_hyphenation_works_without_hijacking_phonetic_syllables() {
    let _lock = engine_install_lock();
    install_fixture();

    // `nghk` hits both 五福宮 (`ngóo-hok-kiong`) and 藍牙耳機 (`nâ-gê hī-ki`) ahead
    // of front-segment `ng` (黃); `ng-hk` and `ng-h-k` keep 五福宮 and drop 藍牙耳機.
    assert_eq!(hanji("nghk", "tl"), vec!["五福宮", "藍牙耳機", "黃"]);
    assert_eq!(hanji("ng-hk", "tl"), vec!["五福宮", "黃"]);
    assert_eq!(hanji("ng-h-k", "tl"), vec!["五福宮", "黃"]);

    // `t-sh` isolates 3-syllable 董事會 (`ts` not split across boundary).
    assert_eq!(hanji("t-sh", "tl"), vec!["董事會"]);

    // `k-khl` keeps both 光起來 and 記起來 (`kì--khí-lâi` intact); `k--khl` keeps 記起來.
    let k_khl = fetch("k-khl", "tl");
    assert_eq!(
        k_khl
            .iter()
            .filter_map(|c| c.hanji.as_deref().map(|h| (h, c.roman.as_str())))
            .collect::<Vec<_>>(),
        vec![("光起來", "kng-khí-lâi"), ("記起來", "kì--khí-lâi")]
    );
    assert_eq!(hanji("k--khl", "tl"), vec!["記起來"]);

    // Learned phrases: `g-btsp`, `gb-tsp`, and `g-b-k--khl` match; `gbt-sp`
    // rejects splitting `ts` across a chunk boundary.
    let learned_fetch = || Fetch {
        abbreviated_learned: vec![
            LearnedEntry {
                hanji: "我欲食飯".into(),
                canonical_tl: "guá beh tsia̍h-pn̄g".into(),
            },
            LearnedEntry {
                hanji: "我欲記起來".into(),
                canonical_tl: "guá beh kì--khí-lâi".into(),
            },
            LearnedEntry {
                hanji: "我欲光起來".into(),
                canonical_tl: "guá beh kng-khí-lâi".into(),
            },
        ],
        ..Fetch::default()
    };
    let (_, g_btsp) = listed("g-btsp", &config("tl"), learned_fetch());
    assert_eq!(
        row_of(&g_btsp, "我欲食飯", 6).canonical_tl,
        "guá beh tsia̍h-pn̄g"
    );
    let (_, gb_tsp) = listed("gb-tsp", &config("tl"), learned_fetch());
    assert_eq!(
        row_of(&gb_tsp, "我欲食飯", 6).canonical_tl,
        "guá beh tsia̍h-pn̄g"
    );
    let (_, g_b_k_dd_khl) = listed("g-b-k--khl", &config("tl"), learned_fetch());
    assert_eq!(
        row_of(&g_b_k_dd_khl, "我欲記起來", 10).canonical_tl,
        "guá beh kì--khí-lâi"
    );
    assert!(g_b_k_dd_khl
        .iter()
        .all(|c| c.hanji.as_deref() != Some("我欲光起來")));
    let (_, gbt_sp) = listed("gbt-sp", &config("tl"), learned_fetch());
    assert!(gbt_sp
        .iter()
        .all(|c| c.hanji.as_deref() != Some("我欲食飯")));

    // Valid-syllable multi-letter chunks (`k-ip`, `ki-p`) do not fire abbreviations.
    assert!(!hanji("k-ip", "tl").contains(&"教育部".to_string()));
    assert!(!hanji("ki-p", "tl").contains(&"教育部".to_string()));

    // Picking 五福宮 via `ng-hk` counts as an abbreviation pick.
    let cfg = config("tl");
    let (mut engine, rows) = listed("ng-hk", &cfg, Fetch::default());
    let ng_row = row_of(&rows, "五福宮", 5);
    assert_eq!(
        abbreviation(&mut engine, pick_of(ng_row, CommitScript::Lead), &cfg),
        Some(true)
    );
}

#[test]
fn uncapped_abbrev_preserves_minority_syllables_and_dedupes_visible_hanji() {
    let _lock = engine_install_lock();
    // Build a crowded `phs` abbreviation pool with:
    // - 70 high-freq 2-syllable `ph…-s…` rows whose Hanji has duplicate
    //   readings (each Hanji repeated twice with distinct readings),
    //   totaling 70 duplicate-bearing rows / 35 distinct Hanji, PLUS 40 more
    //   unique 2-syllable rows = 110 rows / 75 distinct 2-syllable Hanji.
    // - 3 low-freq 3-syllable `p…-h…-s…` rows (`放風聲` etc.) ranked well
    //   behind all 2-syllable rows.
    let mut rows = Vec::new();
    for i in 0..35 {
        let hanji: &'static str = Box::leak(format!("二字重{i}").into_boxed_str());
        rows.push(Row {
            toneless_key: "phoksu",
            hanji,
            tl: "phok-sū",
            syll: 2,
            freq: 1000 - i as u32,
        });
        rows.push(Row {
            toneless_key: "phoksu",
            hanji,
            tl: "phók-sū",
            syll: 2,
            freq: 999 - i as u32,
        });
    }
    for i in 0..40 {
        let hanji: &'static str = Box::leak(format!("二字獨{i}").into_boxed_str());
        rows.push(Row {
            toneless_key: "phoksu",
            hanji,
            tl: "phòk-sū",
            syll: 2,
            freq: 500 - i as u32,
        });
    }
    for (i, (hanji, tl, key)) in [
        ("放風聲", "pàng-hong-siann", "panghongsiann"),
        ("辯護士", "piān-hōo-sū", "pianhoosu"),
        ("保險箱", "pó-hiám-siunn", "pohiamsiunn"),
    ]
    .into_iter()
    .enumerate()
    {
        rows.push(Row {
            toneless_key: key,
            hanji,
            tl,
            syll: 3,
            freq: 10 - i as u32,
        });
    }
    let dict_path = write_temp("dictionary.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst(&["phok", "su7"]);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);

    // 1. Fresh-install config (Hanji-first Side-by-Side, no brackets):
    //    `dedupe_same_commit_hanji` collapses the 35 duplicate-Hanji pairs, leaving
    //    all 78 unique Hanji cells (`75` 2-syllable + `3` 3-syllable) uncapped.
    let hanji_first_cfg = AppConfig {
        is_hanji_first: true,
        candidate_display_mode: CandidateDisplayMode::SideBySide as i32,
        ..config("tl")
    };
    let no_literal = || Fetch {
        literal_roman_candidate_disabled: true,
        ..Fetch::default()
    };
    let (_, cands) = listed("phs", &hanji_first_cfg, no_literal());
    let unique_hanji: std::collections::HashSet<&str> =
        cands.iter().filter_map(|c| c.hanji.as_deref()).collect();
    assert_eq!(cands.len(), 78);
    assert_eq!(unique_hanji.len(), 78);
    assert!(unique_hanji.contains("放風聲"), "{unique_hanji:?}");
    assert!(unique_hanji.contains("辯護士"), "{unique_hanji:?}");
    assert!(unique_hanji.contains("保險箱"), "{unique_hanji:?}");
    // Global `CandidateSortKey` order stays intact: highest-freq 2-syllable
    // leads slot 0 ahead of the 3-syllable words.
    assert_eq!(cands[0].hanji.as_deref(), Some("二字重0"));

    // 2. Roman-first Side-by-Side keeps all distinct readings separately (uncapped).
    let roman_first_cfg = config("tl");
    let (_, roman_cands) = listed("phs", &roman_first_cfg, no_literal());
    assert_eq!(roman_cands.len(), 113);
    assert!(
        roman_cands
            .iter()
            .any(|c| c.hanji.as_deref() == Some("放風聲")),
        "{roman_cands:?}"
    );
    // Notice the duplicate readings of 二字重0 stay separate when Roman-first.
    assert_eq!(
        roman_cands
            .iter()
            .filter(|c| c.hanji.as_deref() == Some("二字重0"))
            .count(),
        2
    );
}

#[test]
fn pre_cap_hanji_dedupe_preserves_prefix_overlap_exclusions_in_step4b_and_step2a() {
    let _lock = engine_install_lock();

    let mut rows = vec![
        // Retained prefix group ("阿嬤", key `ama`, abbrev `am`) with 3 readings:
        // winner (`a-má`), absorbed before cap (`a-mà`), and absorbed past cap (`a-mā`).
        Row {
            toneless_key: "ama",
            hanji: "阿嬤",
            tl: "a-má",
            syll: 2,
            freq: 1000,
        },
        Row {
            toneless_key: "ama",
            hanji: "阿嬤",
            tl: "a-mà",
            syll: 2,
            freq: 950,
        },
        Row {
            toneless_key: "ama",
            hanji: "阿嬤",
            tl: "a-mā",
            syll: 2,
            freq: 10,
        },
        // Pure-abbreviation anchor under `am` (`angmi` does not start with `am`).
        Row {
            toneless_key: "angmi",
            hanji: "紅麵",
            tl: "âng-mī",
            syll: 2,
            freq: 500,
        },
        // Truncated-group negative control (ranked outside PARTIAL_PREFIX_OUTPUT_CAP = 30):
        // Step 4c must still surface `阿某` via its `am` abbreviation reading `a-móo`.
        Row {
            toneless_key: "amia",
            hanji: "阿某",
            tl: "a-mî-á",
            syll: 3,
            freq: 50,
        },
        Row {
            toneless_key: "amoo",
            hanji: "阿某",
            tl: "a-móo",
            syll: 2,
            freq: 40,
        },
    ];
    // 29 filler prefix rows (`PARTIAL_PREFIX_OUTPUT_CAP - 1`) fill slots 1..30.
    for i in 0..29 {
        let hanji: &'static str = Box::leak(format!("阿名{i}").into_boxed_str());
        rows.push(Row {
            toneless_key: "ama",
            hanji,
            tl: "a-má",
            syll: 2,
            freq: 900 - i as u32,
        });
    }

    let dict_path = write_temp("dictionary.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association.bin", &empty_association_bin());

    let hanji_first_cfg = AppConfig {
        is_hanji_first: true,
        candidate_display_mode: CandidateDisplayMode::SideBySide as i32,
        ..config("tl")
    };
    let no_literal = || Fetch {
        literal_roman_candidate_disabled: true,
        ..Fetch::default()
    };

    // Case 1: `"a1"` in syllables -> `"am"` takes Step 4b (span-local branch).
    // Case 2: `"ka1"` in syllables -> `"am"` has empty keys and takes Step 2a.
    for (label, syllables) in [("step4b", ["a1"]), ("step2a", ["ka1"])] {
        let syllables_path = build_syllables_fst(&syllables);
        install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);

        let (mut engine, cands) = listed("am", &hanji_first_cfg, no_literal());
        let ama_rows: Vec<&CandidateMessage> = cands
            .iter()
            .filter(|c| c.hanji.as_deref() == Some("阿嬤"))
            .collect();
        assert_eq!(
            ama_rows.len(),
            1,
            "{label}: 阿嬤 must appear once without absorbed twin leaking: {cands:?}"
        );
        assert_eq!(
            ama_rows[0].canonical_tl, "a-má",
            "{label}: absorbed `a-mà`/`a-mā` must not displace `a-má`: {cands:?}"
        );

        let angmi_pos = cands
            .iter()
            .position(|c| c.hanji.as_deref() == Some("紅麵"))
            .unwrap_or_else(|| panic!("{label}: missing pure-abbrev 紅麵: {cands:?}"));
        let ama_pos = cands
            .iter()
            .position(|c| c.hanji.as_deref() == Some("阿嬤"))
            .unwrap();
        assert!(
            angmi_pos < ama_pos,
            "{label}: pure Step 4c abbrev 紅麵 ({angmi_pos}) should rank ahead of Step 4b/2a prefix 阿嬤 ({ama_pos})"
        );

        assert_eq!(
            abbreviation(
                &mut engine,
                pick_of(ama_rows[0], CommitScript::Lead),
                &hanji_first_cfg
            ),
            Some(false),
            "{label}: picking 阿嬤 must count as a reading pick, not an abbreviation pick"
        );

        // Truncated group ("阿某") was outside `PARTIAL_PREFIX_OUTPUT_CAP` so Step 4c keeps it.
        let (mut engine_amoo, cands_amoo) = listed("am", &hanji_first_cfg, no_literal());
        let amoo_rows: Vec<&CandidateMessage> = cands_amoo
            .iter()
            .filter(|c| c.hanji.as_deref() == Some("阿某"))
            .collect();
        assert_eq!(amoo_rows.len(), 1, "{label}: {cands_amoo:?}");
        assert_eq!(amoo_rows[0].canonical_tl, "a-móo", "{label}: {amoo_rows:?}");
        assert_eq!(
            abbreviation(
                &mut engine_amoo,
                pick_of(amoo_rows[0], CommitScript::Lead),
                &hanji_first_cfg
            ),
            Some(true),
            "{label}: truncated-group 阿某 must arrive via Step 4c and count as an abbreviation pick"
        );
    }
}

fn tps_boundary_rows() -> Vec<Row> {
    vec![
        Row {
            toneless_key: "",
            hanji: "教育部",
            tl: "kàu-io̍k-pōo",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "",
            hanji: "級",
            tl: "kip",
            syll: 1,
            freq: 1304,
        },
        Row {
            toneless_key: "",
            hanji: "急",
            tl: "kip",
            syll: 1,
            freq: 650,
        },
        Row {
            toneless_key: "",
            hanji: "舉辦",
            tl: "kí-pān",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "基本",
            tl: "ki-pún",
            syll: 2,
            freq: 10,
        },
        Row {
            toneless_key: "",
            hanji: "所以",
            tl: "sóo-í",
            syll: 2,
            freq: 669,
        },
        Row {
            toneless_key: "",
            hanji: "知影",
            tl: "tsai-iánn",
            syll: 2,
            freq: 789,
        },
        Row {
            toneless_key: "",
            hanji: "電腦",
            tl: "tiān-náu",
            syll: 2,
            freq: 10,
        },
        Row {
            toneless_key: "",
            hanji: "育幼院",
            tl: "io̍k-iù-īnn",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "",
            hanji: "紅嬰仔",
            tl: "âng-enn-á",
            syll: 3,
            freq: 11,
        },
        Row {
            toneless_key: "",
            hanji: "紅嬰仔",
            tl: "âng-inn-á",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "",
            hanji: "阿姨",
            tl: "a-î",
            syll: 2,
            freq: 10,
        },
        Row {
            toneless_key: "",
            hanji: "壓抑",
            tl: "a̍h-ik",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "毋是",
            tl: "m̄ sī",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "名聲",
            tl: "miâ-siann",
            syll: 2,
            freq: 138,
        },
        Row {
            toneless_key: "",
            hanji: "物件",
            tl: "mi̍h-kiānn",
            syll: 2,
            freq: 244,
        },
        Row {
            toneless_key: "",
            hanji: "毋",
            tl: "m̄",
            syll: 1,
            freq: 39_475,
        },
        Row {
            toneless_key: "",
            hanji: "黃酸",
            tl: "n̂g-sng",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "五福宮",
            tl: "ngóo-hok-kiong",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "",
            hanji: "記起來",
            tl: "kì--khí-lâi",
            syll: 3,
            freq: 16,
        },
        Row {
            toneless_key: "",
            hanji: "光起來",
            tl: "kng-khí-lâi",
            syll: 3,
            freq: 32,
        },
        Row {
            toneless_key: "",
            hanji: "予我",
            tl: "hōo--guá",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "好額",
            tl: "hó-gia̍h",
            syll: 2,
            freq: 100,
        },
        Row {
            toneless_key: "",
            hanji: "起來",
            tl: "khí-lâi",
            syll: 2,
            freq: 506,
        },
        Row {
            toneless_key: "",
            hanji: "起來",
            tl: "--khí-lâi",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "返去",
            tl: "tńg-khì",
            syll: 2,
            freq: 257,
        },
        Row {
            toneless_key: "",
            hanji: "--tńg-去",
            tl: "--tńg-khì",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "會用得",
            tl: "erē-īng-tit",
            syll: 3,
            freq: 110,
        },
        Row {
            toneless_key: "",
            hanji: "入學er",
            tl: "li̍p-o̍rh",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "入學o",
            tl: "li̍p-o̍h",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "病院",
            tl: "pēnn-īnn",
            syll: 2,
            freq: 100,
        },
        Row {
            toneless_key: "",
            hanji: "詩",
            tl: "si",
            syll: 1,
            freq: 50,
        },
        Row {
            toneless_key: "",
            hanji: "是",
            tl: "sī",
            syll: 1,
            freq: 1000,
        },
        Row {
            toneless_key: "",
            hanji: "死",
            tl: "sí",
            syll: 1,
            freq: 900,
        },
        Row {
            toneless_key: "",
            hanji: "小姨",
            tl: "sió-î",
            syll: 2,
            freq: 25,
        },
        Row {
            toneless_key: "",
            hanji: "記",
            tl: "kì",
            syll: 1,
            freq: 200,
        },
    ]
}

fn install_tps_boundary_fixture() {
    let rows = tps_boundary_rows();
    let dict_path = write_temp("tps-boundary-dict.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst_tps_with_abbrev(&rows);
    let association_path = write_temp("tps-boundary-assoc.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst_tps(&rows);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

fn fetch_tps_keys(keys: &str, cfg: &AppConfig) -> Vec<CandidateMessage> {
    let mut engine = Engine::new();
    for ch in keys.chars() {
        engine.apply(Intent::TpsKey { key: ch.into() }, cfg);
    }
    requests::apply(Fetch::default().intent(), &mut engine, cfg)
        .continuous
        .map(|c| c.candidates)
        .unwrap_or_default()
}

#[test]
fn tps_boundary_abbreviations_disambiguate_space_hyphen_and_keystroke_flows() {
    let _lock = engine_install_lock();
    install_tps_boundary_fixture();
    let tps_cfg = config("tps");

    // `ㄍ ㄧ ㄅ` and `ㄍ-ㄧ-ㄅ` isolate 教育部 without leaking 級 / 急 / 舉辦 / 基本.
    for raw in ["ㄍ ㄧ ㄅ", "ㄍ-ㄧ-ㄅ"] {
        assert_eq!(hanji(raw, "tps"), vec!["教育部"], "{raw:?}");
    }
    for raw in ["ㄍ ㄧ", "ㄍ-ㄧ"] {
        assert!(
            !hanji(raw, "tps").contains(&"教育部".to_string()),
            "{raw:?}"
        );
    }
    // `ㄍㄧ ㄅ` / `ㄍㄧ-ㄅ` stay phonetic (valid TPS syllable chunk `ㄍㄧ`):
    // space pins `ㄍㄧ` to tone 1 (基本 only, dropping tone-2 舉辦), while
    // hyphen-only `-` keeps both tones.
    let gi_space_p = hanji("ㄍㄧ ㄅ", "tps");
    assert!(
        !gi_space_p.contains(&"教育部".to_string()),
        "{gi_space_p:?}"
    );
    assert!(
        gi_space_p.contains(&"基本".to_string()) && !gi_space_p.contains(&"舉辦".to_string()),
        "{gi_space_p:?}"
    );
    assert!(
        !gi_space_p.contains(&"級".to_string()) && !gi_space_p.contains(&"急".to_string()),
        "{gi_space_p:?}"
    );
    let gi_hyphen_p = hanji("ㄍㄧ-ㄅ", "tps");
    assert!(
        !gi_hyphen_p.contains(&"教育部".to_string()),
        "{gi_hyphen_p:?}"
    );
    assert!(
        gi_hyphen_p.contains(&"舉辦".to_string()) && gi_hyphen_p.contains(&"基本".to_string()),
        "{gi_hyphen_p:?}"
    );
    assert!(
        !gi_hyphen_p.contains(&"級".to_string()) && !gi_hyphen_p.contains(&"急".to_string()),
        "{gi_hyphen_p:?}"
    );

    // Keystroke flows through `Intent::TpsKey`: bypasses coda folding and Rule 1 palatalization.
    for (typed, expected) in [
        ("ㄍ ㄧ ㄅ", "教育部"),
        ("ㄙ ㄧ", "所以"),
        ("ㄗ ㄧ", "知影"),
        ("ㄉ ㄋ", "電腦"),
    ] {
        let words: Vec<String> = fetch_tps_keys(typed, &tps_cfg)
            .into_iter()
            .filter_map(|c| c.hanji)
            .collect();
        assert!(
            words.iter().any(|h| h == expected),
            "{typed:?} must include {expected}: {words:?}"
        );
    }

    // Trailing Space / Hyphen suppress abbreviations and keep §41 intact.
    assert_eq!(hanji("ㄒㄧ ", "tps"), vec!["詩"]);
    let kip_space = hanji("ㄍㄧㆴ ", "tps");
    assert!(
        kip_space.contains(&"級".to_string()) && !kip_space.contains(&"教育部".to_string()),
        "{kip_space:?}"
    );
    for raw in ["ㄍ ㄧ ", "ㄍ ㄧ ㄅ ", "ㄍ-ㄧ-", "ㄍ-ㄧ-ㄅ-"] {
        assert!(
            !hanji(raw, "tps").contains(&"教育部".to_string()),
            "{raw:?}"
        );
    }
    assert!(!hanji("ㄚ ㄧ ", "tps").contains(&"壓抑".to_string()));
}

#[test]
fn tps_standalone_syllables_khinsiann_leading_boundary_and_aliases() {
    let _lock = engine_install_lock();
    install_tps_boundary_fixture();
    let tps_cfg = config("tps");

    // Standalone-syllable segments & `ㆳ` → `ㆪ` alias.
    for raw in ["ㄧ ㄧ ㆪ", "ㄧ-ㄧ-ㆪ", "ㄧ ㄧ ㆳ"] {
        assert_eq!(hanji(raw, "tps"), vec!["育幼院"], "{raw:?}");
    }
    for raw in ["ㄚ ㄧ", "ㄚ-ㄧ"] {
        let (mut engine, cands) = listed(raw, &tps_cfg, Fetch::default());
        let words: Vec<&str> = cands.iter().filter_map(|c| c.hanji.as_deref()).collect();
        assert!(
            words.contains(&"阿姨") && words.contains(&"壓抑"),
            "{raw:?}: {words:?}"
        );
        assert_eq!(
            abbreviation(
                &mut engine.clone(),
                pick_of(row_of(&cands, "阿姨", raw.len() as u32), CommitScript::Lead),
                &tps_cfg,
            ),
            Some(false)
        );
        assert_eq!(
            abbreviation(
                &mut engine,
                pick_of(row_of(&cands, "壓抑", raw.len() as u32), CommitScript::Lead),
                &tps_cfg,
            ),
            Some(true)
        );
    }
    for raw in ["ㄇ ㄒ", "ㄇ-ㄒ"] {
        let words = hanji(raw, "tps");
        assert!(
            words.contains(&"名聲".to_string()) && words.contains(&"毋是".to_string()),
            "{raw:?}: {words:?}"
        );
    }
    // Front-segment `m̄` (tone 7) is dropped by §41 `SpaceClosed` on `ㄇ `,
    // leaving the abbreviation hit 物件 alone; hyphen-only `ㄇ-` does not pin
    // tone so 物件 still leads alongside front-segment `毋`.
    assert_eq!(hanji("ㄇ ㄍ", "tps"), vec!["物件"]);
    let m_hyphen_k = hanji("ㄇ-ㄍ", "tps");
    assert_eq!(
        m_hyphen_k.first().map(String::as_str),
        Some("物件"),
        "{m_hyphen_k:?}"
    );
    assert_eq!(hanji("ㄫ ㄙ", "tps"), vec!["黃酸"]);

    // Khinsiann `--` filtering and mixed cluster segments.
    for raw in ["ㄍ ㄎ ㄌ", "ㄍ ㄎㄌ"] {
        let words = hanji(raw, "tps");
        assert!(
            words.contains(&"光起來".to_string()) && words.contains(&"記起來".to_string()),
            "{raw:?}: {words:?}"
        );
    }
    for raw in ["ㄍ--ㄎ-ㄌ", "ㄍ--ㄎ ㄌ", "ㄍ--ㄎㄌ"] {
        assert_eq!(hanji(raw, "tps"), vec!["記起來"], "{raw:?}");
    }
    let h_g = hanji("ㄏ ㆣ", "tps");
    assert!(
        h_g.contains(&"好額".to_string()) && h_g.contains(&"予我".to_string()),
        "{h_g:?}"
    );
    assert_eq!(hanji("ㄏ--ㆣ", "tps"), vec!["予我"]);

    // Leading boundary-0 polarity.
    let pairs = |raw: &str| -> Vec<(String, String)> {
        fetch(raw, "tps")
            .into_iter()
            .filter_map(|c| c.hanji.map(|h| (h, c.canonical_tl)))
            .collect()
    };
    for raw in ["-ㄉ ㄎ", "-ㄉ-ㄎ", "-ㄉㄎ"] {
        assert_eq!(
            pairs(raw),
            vec![("-返去".to_string(), "tńg-khì".to_string())],
            "{raw:?}"
        );
    }
    for raw in ["--ㄉ ㄎ", "--ㄉ-ㄎ", "--ㄉㄎ"] {
        assert_eq!(
            pairs(raw),
            vec![
                ("--返去".to_string(), "tńg-khì".to_string()),
                ("--tńg-去".to_string(), "--tńg-khì".to_string()),
            ],
            "{raw:?}"
        );
    }

    // Mid-sentence `記` + `--ㄎ ㄌ` with `khinsiann_in_hanji = true`.
    let cfg_khin = AppConfig {
        is_hanji_first: true,
        khinsiann_in_hanji: true,
        ..config("tps")
    };
    let handle = continuous("ㄍㄧ˪--ㄎ ㄌ", 1, &cfg_khin);
    let initial = send(
        &handle,
        1,
        Method::FetchAtPos(FetchAtPos::default()),
        &cfg_khin,
    )
    .response
    .continuous
    .expect("initial list");
    let ki_row = row_of(&initial.candidates, "記", 8);
    send(
        &handle,
        1,
        Method::CommitContinuous(CommitContinuous {
            canonical_text: ki_row.display_text.clone(),
            association_tl: ki_row.canonical_tl.clone(),
            hanji: ki_row.hanji.clone(),
            consumed_bytes: ki_row.consumed_span_end,
            syllable_count: ki_row.syllable_count,
            script: protos::engine::CommitScript::Lead as i32,
            roman: ki_row.roman.clone(),
            listing_token: None,
        }),
        &cfg_khin,
    );
    let tail_list = send(
        &handle,
        1,
        Method::FetchAtPos(FetchAtPos::default()),
        &cfg_khin,
    )
    .response
    .continuous
    .expect("tail list");
    let khl_row = tail_list
        .candidates
        .iter()
        .find(|c| c.display_text == "起來" && c.canonical_tl == "khí-lâi")
        .unwrap_or_else(|| panic!("expected 起來 on `--ㄎ ㄌ`: {:?}", tail_list.candidates));
    assert_eq!(khl_row.hanji.as_deref(), Some("--起-來"));
    let committed = send(
        &handle,
        1,
        Method::CommitContinuous(CommitContinuous {
            canonical_text: khl_row.display_text.clone(),
            association_tl: khl_row.canonical_tl.clone(),
            hanji: khl_row.hanji.clone(),
            consumed_bytes: khl_row.consumed_span_end,
            syllable_count: khl_row.syllable_count,
            script: protos::engine::CommitScript::Lead as i32,
            roman: khl_row.roman.clone(),
            listing_token: None,
        }),
        &cfg_khin,
    );
    assert_eq!(
        commit_text(&committed.response).as_deref(),
        Some("記--起-來")
    );
    assert_eq!(committed.learning.usage.map(|u| u.abbreviation), Some(true));

    // Dialect `ㄜ` ↔ `ㄛ` and glyph alias `ㆳ` → `ㆪ`.
    assert_eq!(hanji("ㄜ ㄧ ㄉ", "tps"), vec!["會用得"]);
    assert_eq!(hanji("ㄛ ㄧ ㄉ", "tps"), vec!["會用得"]);
    assert_eq!(hanji("ㄌ ㄜ", "tps"), vec!["入學er"]);
    assert_eq!(hanji("ㄌ ㄛ", "tps"), vec!["入學er", "入學o"]);
    assert_eq!(hanji("ㄅ ㆳ", "tps"), vec!["病院"]);
    assert_eq!(hanji("ㄅ-ㆳ", "tps"), vec!["病院"]);
}

#[test]
fn tps_boundary_and_unseparated_abbreviations_share_bucket_and_user_rows() {
    let _lock = engine_install_lock();
    install_tps_boundary_fixture();
    let cfg = config("tps");

    let (mut engine, cands) = listed("ㄍ ㄧ ㄅ", &cfg, Fetch::default());
    let kau_row = row_of(&cands, "教育部", "ㄍ ㄧ ㄅ".len() as u32);
    assert_eq!(
        abbreviation(&mut engine, pick_of(kau_row, CommitScript::Lead), &cfg),
        Some(true)
    );

    let mut freq = ranking::FrequencyMap::new();
    freq.insert(
        "教育部".to_string(),
        "kàu-io̍k-pōo".to_string(),
        ranking::FrequencyData {
            abbrev_count: 1,
            abbrev_last_used_ms: crate::common::NOW_MS,
            ..Default::default()
        },
    );
    for plain_raw in ["ㄍㄧㄅ", "ㄍㄧㆴ"] {
        let mut plain_engine = crate::common::continuous_engine(&cfg, plain_raw);
        let resp = requests::apply(
            Intent::FetchAtPos {
                now_ms: crate::common::NOW_MS,
                literal_roman_candidate_disabled: false,
                user_rows: composing::UserRows {
                    frequency: freq.clone(),
                    ..Default::default()
                },
                context: ranking::ContextRanks::empty().clone(),
            },
            &mut plain_engine,
            &cfg,
        );
        let plain_hanji: Vec<String> = resp
            .continuous
            .expect("list")
            .candidates
            .into_iter()
            .filter_map(|c| c.hanji)
            .collect();
        assert_eq!(
            plain_hanji.first().map(String::as_str),
            Some("教育部"),
            "{plain_raw:?}: {plain_hanji:?}"
        );
    }

    // Custom entries & learned phrases.
    let custom = vec![
        CustomEntry {
            roman: "Tân Kiàn-tiong".into(),
            hanji: Some("陳建中".into()),
        },
        CustomEntry {
            roman: "Tâi-gí 2".into(),
            hanji: Some("台語2".into()),
        },
        CustomEntry {
            roman: "--kài-hó".into(),
            hanji: Some("蓋好".into()),
        },
        CustomEntry {
            roman: "éng-hó".into(),
            hanji: Some("永好".into()),
        },
    ];
    assert_eq!(
        fetch_hanji_with_custom("ㄉ ㄍ ㄉ", "tps", custom.clone()),
        vec!["陳建中"]
    );
    assert_eq!(
        fetch_hanji_with_custom("ㄉ ㆣ", "tps", custom.clone()),
        vec!["台語2"]
    );
    assert!(fetch_hanji_with_custom("-ㄍ ㄏ", "tps", custom.clone()).is_empty());
    assert_eq!(
        fetch_hanji_with_custom("--ㄍ ㄏ", "tps", custom.clone()),
        vec!["--蓋好"]
    );
    assert_eq!(
        fetch_hanji_with_custom("ㄝ ㄏ", "tps", custom.clone()),
        vec!["永好"]
    );
    assert_eq!(
        fetch_hanji_with_custom("ㄧ ㄏ", "tps", custom),
        vec!["永好"]
    );

    let gbtsp = LearnedEntry {
        hanji: "我欲食飯".into(),
        canonical_tl: "guá beh tsia̍h-pn̄g".into(),
    };
    let (_, gbtsp_rows) = listed(
        "ㆣ ㆠ ㄐ ㄅ",
        &cfg,
        Fetch {
            abbreviated_learned: vec![gbtsp],
            ..Fetch::default()
        },
    );
    assert_eq!(
        row_of(&gbtsp_rows, "我欲食飯", "ㆣ ㆠ ㄐ ㄅ".len() as u32).canonical_tl,
        "guá beh tsia̍h-pn̄g"
    );

    let kkhl = LearnedEntry {
        hanji: "記起來".into(),
        canonical_tl: "kì--khí-lâi".into(),
    };
    let kkhl_plain = LearnedEntry {
        hanji: "記起來".into(),
        canonical_tl: "kì-khí-lâi".into(),
    };
    let (_, k_dd_rows) = listed(
        "ㄍ--ㄎ-ㄌ",
        &cfg,
        Fetch {
            abbreviated_learned: vec![kkhl, kkhl_plain],
            ..Fetch::default()
        },
    );
    assert_eq!(
        row_of(&k_dd_rows, "記起來", "ㄍ--ㄎ-ㄌ".len() as u32).canonical_tl,
        "kì--khí-lâi"
    );
}
