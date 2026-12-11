//! Same-commit-Hanji dedupe integration test — covers the bug where TPS input
//! `ㄨㄢ` returned two `灣` candidates because two `dict.bin` rows
//! (`灣/uan` and `灣/uân`) share the toneless TPS key `tps:ㄨㄢ` and the
//! pre-sort `(roman, hanji, consumed_span)` dedupe legitimately keeps
//! both. When every cell shows and commits plain Hanji — the TPS layout, or
//! Hanji-first TL / POJ with Annotate in Brackets off —
//! `composing::continuous::dedupe_same_commit_hanji` collapses the visible
//! duplicate. Any display that shows the romanization keeps both rows.
//!
//! Hermetic install of `LexiconHandle` comes from `tests/common/mod.rs`
//! (the `it` binary is one process whose singleton every module shares; the
//! lock guards in-binary `#[test]` parallelism). Fixture builders come from
//! `tests/common/mod.rs` — composing tests cannot import
//! `lexicon/tests/common/mod.rs` (test-private).

use crate::common::Fetch;
use crate::common::{
    build_dictionary_fst, build_syllables_fst, build_tkdb_v4, config, empty_association_bin,
    fetch_at_pos_response, install_lexicon, Row,
};
use test_support::{engine_install_lock, write_temp};

fn fixture_rows() -> Vec<Row> {
    // The reported bug: two 灣 rows differ only on tone (and hence
    // romanization), share toneless TPS key `tps:ㄨㄢ`. Mirrors production
    // `dictionary.csv:lines 灣,uan` + `灣,uân`.
    vec![
        Row {
            toneless_key: "uan",
            hanji: "灣",
            tl: "uan",
            syll: 1,
            freq: 9981,
        },
        Row {
            toneless_key: "uan",
            hanji: "灣",
            tl: "uân",
            syll: 1,
            freq: 7984,
        },
        // Sanity row to prove the dedupe is hanji-keyed and not roman-keyed:
        // distinct hanji on the same toneless key — must always survive.
        Row {
            toneless_key: "uan",
            hanji: "彎",
            tl: "uan",
            syll: 1,
            freq: 100,
        },
    ]
}

fn install_fixture() {
    let rows = fixture_rows();
    let dict_path = write_temp("dictionary.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst(&["uan1", "uan5"]);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

fn fetch(raw: &str, input_mode: &str) -> Vec<(Option<String>, String)> {
    let cfg = config(input_mode);
    let resp = fetch_at_pos_response(&cfg, raw, Fetch::default());
    resp.continuous
        .map(|c| {
            c.candidates
                .into_iter()
                .map(|cand| (cand.hanji, cand.roman))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn tps_input_collapses_duplicate_hanji() {
    let _lock = engine_install_lock();
    install_fixture();
    // Raw `ㄨㄢ` (3+3=6 bytes UTF-8). `requests::handle` upgrades mode to
    // InputMode::Tps via `contains_tps`, so the `input_mode` string only
    // pins the non-Bopomofo path — we still pass "tl" to exercise the
    // production auto-detect.
    let candidates = fetch("\u{3128}\u{3122}", "tl");
    let wan_count = candidates
        .iter()
        .filter(|(h, _)| h.as_deref() == Some("灣"))
        .count();
    let wan2_count = candidates
        .iter()
        .filter(|(h, _)| h.as_deref() == Some("彎"))
        .count();
    assert_eq!(
        wan_count, 1,
        "TPS mode must collapse the two 灣 rows (uan + uân) to one visible \
         candidate; got {candidates:?}"
    );
    assert_eq!(
        wan2_count, 1,
        "distinct hanji 彎 must always survive the TPS dedupe; got {candidates:?}"
    );
}

#[test]
fn tl_input_keeps_both_uan_and_uan_diacritic_rows() {
    let _lock = engine_install_lock();
    install_fixture();
    // Same fixture, TL toneless input `uan` — both 灣 rows differ on the
    // displayed `roman` (`uan` vs `uân`) so the TL UI shows distinct rows
    // and must NOT collapse. Exact-count + roman-set pin guards against a
    // duplicate explosion or a roman-render regression sneaking past.
    let candidates = fetch("uan", "tl");
    let mut wan_romans: Vec<&str> = candidates
        .iter()
        .filter(|(h, _)| h.as_deref() == Some("灣"))
        .map(|(_, r)| r.as_str())
        .collect();
    wan_romans.sort();
    assert_eq!(
        wan_romans,
        vec!["uan", "uân"],
        "TL mode must keep exactly the two 灣 rows with romans {{uan, uân}}; \
         got {candidates:?}"
    );
}

#[test]
fn poj_input_keeps_both_oan_and_oan_diacritic_rows() {
    let _lock = engine_install_lock();
    install_fixture();
    // POJ input `oan` — same fixture, two 灣 rows derive POJ display
    // `oan` / `oân`. POJ UI shows romanization so both must survive.
    let candidates = fetch("oan", "poj");
    let mut wan_romans: Vec<&str> = candidates
        .iter()
        .filter(|(h, _)| h.as_deref() == Some("灣"))
        .map(|(_, r)| r.as_str())
        .collect();
    wan_romans.sort();
    assert_eq!(
        wan_romans,
        vec!["oan", "oân"],
        "POJ mode must keep exactly the two 灣 rows with romans {{oan, oân}}; \
         got {candidates:?}"
    );
}

#[test]
fn hanji_first_tl_collapses_same_commit_hanji_when_brackets_off() {
    use protos::engine::CandidateDisplayMode;

    let _lock = engine_install_lock();
    install_fixture();

    let run = |is_hanji_first: bool, brackets: bool, mode: CandidateDisplayMode| {
        let mut cfg = config("tl");
        cfg.is_hanji_first = is_hanji_first;
        cfg.output_both_scripts = brackets;
        cfg.candidate_display_mode = mode as i32;
        fetch_at_pos_response(
            &cfg,
            "uan",
            Fetch {
                literal_roman_candidate_disabled: true,
                ..Default::default()
            },
        )
        .continuous
        .map(|c| {
            c.candidates
                .into_iter()
                .map(|cand| (cand.hanji, cand.roman))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
    };

    // Output Script = Hanji, Annotate in Brackets = OFF -> 灣/uan and 灣/uân
    // commit the exact same plain Hanji, so only highest-ranked `uan` survives.
    let merged = run(true, false, CandidateDisplayMode::SideBySide);
    let wan_rows: Vec<&str> = merged
        .iter()
        .filter(|(h, _)| h.as_deref() == Some("灣"))
        .map(|(_, r)| r.as_str())
        .collect();
    assert_eq!(wan_rows, vec!["uan"], "merged: {merged:?}");

    // Brackets ON -> `灣 (uan)` vs `灣 (uân)` commit different text -> keep both.
    let bracketed = run(true, true, CandidateDisplayMode::SideBySide);
    assert_eq!(
        bracketed
            .iter()
            .filter(|(h, _)| h.as_deref() == Some("灣"))
            .count(),
        2,
        "bracketed: {bracketed:?}"
    );

    // Output Script = Romanization -> keep both.
    let roman_first = run(false, false, CandidateDisplayMode::SideBySide);
    assert_eq!(
        roman_first
            .iter()
            .filter(|(h, _)| h.as_deref() == Some("灣"))
            .count(),
        2,
        "roman_first: {roman_first:?}"
    );

    // Combined / RomanOnly -> do not collapse Hanji in engine. Combined lists the
    // §42 split: trace — 灣 Hanji cell, uan roman, uân roman (the second 灣
    // Hanji cell deduped), so both readings stay reachable: three 灣 rows.
    let combined = run(true, false, CandidateDisplayMode::Combined);
    assert_eq!(
        combined
            .iter()
            .filter(|(h, _)| h.as_deref() == Some("灣"))
            .count(),
        3,
        "combined: {combined:?}"
    );
    let roman_only = run(true, false, CandidateDisplayMode::RomanOnly);
    assert_eq!(
        roman_only
            .iter()
            .filter(|(h, _)| h.as_deref() == Some("灣"))
            .count(),
        2,
        "roman_only: {roman_only:?}"
    );
}

#[test]
fn pre_truncation_hanji_dedupe_fills_partial_prefix_cap_in_step2a_and_step4b() {
    use protos::engine::CandidateDisplayMode;
    use std::collections::HashSet;

    let _lock = engine_install_lock();
    let mut rows: Vec<Row> = Vec::new();

    // 1. Step 2a (`pha` — no exact syllable): 20 duplicate-Hanji pairs + 20 unique Hanji = 60 rows / 40 unique Hanji.
    for i in 0..20 {
        let hanji: &'static str = Box::leak(format!("步複{i}").into_boxed_str());
        rows.push(Row {
            toneless_key: "phang",
            hanji,
            tl: "phang",
            syll: 1,
            freq: 1000 - i as u32 * 2,
        });
        rows.push(Row {
            toneless_key: "phang",
            hanji,
            tl: "pháng",
            syll: 1,
            freq: 999 - i as u32 * 2,
        });
    }
    for i in 0..20 {
        let hanji: &'static str = Box::leak(format!("步獨{i}").into_boxed_str());
        rows.push(Row {
            toneless_key: "phang",
            hanji,
            tl: "phâng",
            syll: 1,
            freq: 500 - i as u32,
        });
    }

    // 2. Step 4b (`ka` exact + `kan` extensions): 1 exact `ka` row + 20 duplicate pairs + 20 unique Hanji = 60 extensions / 40 unique Hanji.
    rows.push(Row {
        toneless_key: "ka",
        hanji: "家",
        tl: "ka",
        syll: 1,
        freq: 2000,
    });
    for i in 0..20 {
        let hanji: &'static str = Box::leak(format!("延複{i}").into_boxed_str());
        rows.push(Row {
            toneless_key: "kan",
            hanji,
            tl: "kan",
            syll: 1,
            freq: 1000 - i as u32 * 2,
        });
        rows.push(Row {
            toneless_key: "kan",
            hanji,
            tl: "kán",
            syll: 1,
            freq: 999 - i as u32 * 2,
        });
    }
    for i in 0..20 {
        let hanji: &'static str = Box::leak(format!("延獨{i}").into_boxed_str());
        rows.push(Row {
            toneless_key: "kan",
            hanji,
            tl: "kàn",
            syll: 1,
            freq: 500 - i as u32,
        });
    }

    let dict_path = write_temp("dictionary.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst(&["ka1"]);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);

    let hanji_first_tl = protos::engine::AppConfig {
        is_hanji_first: true,
        candidate_display_mode: CandidateDisplayMode::SideBySide as i32,
        ..config("tl")
    };
    let no_literal = || Fetch {
        literal_roman_candidate_disabled: true,
        ..Default::default()
    };

    let step2a = fetch_at_pos_response(&hanji_first_tl, "pha", no_literal())
        .continuous
        .expect("step2a list")
        .candidates;
    let step2a_hanji: Vec<&str> = step2a.iter().filter_map(|c| c.hanji.as_deref()).collect();
    let step2a_unique: HashSet<&str> = step2a_hanji.iter().copied().collect();
    assert_eq!(step2a.len(), lexicon::PARTIAL_PREFIX_OUTPUT_CAP);
    assert_eq!(step2a_unique.len(), lexicon::PARTIAL_PREFIX_OUTPUT_CAP);
    assert!(step2a_unique.contains("步獨0"), "{step2a_hanji:?}");

    let step4b = fetch_at_pos_response(&hanji_first_tl, "ka", no_literal())
        .continuous
        .expect("step4b list")
        .candidates;
    let step4b_hanji: Vec<&str> = step4b.iter().filter_map(|c| c.hanji.as_deref()).collect();
    let step4b_unique: HashSet<&str> = step4b_hanji.iter().copied().collect();
    assert_eq!(step4b.len(), 1 + lexicon::PARTIAL_PREFIX_OUTPUT_CAP);
    assert_eq!(step4b_unique.len(), 1 + lexicon::PARTIAL_PREFIX_OUTPUT_CAP);
    assert_eq!(step4b_hanji.first().copied(), Some("家"));
    assert!(step4b_unique.contains("延獨0"), "{step4b_hanji:?}");
}
