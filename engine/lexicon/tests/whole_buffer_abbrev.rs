//! `fetch_abbrev_candidates` — the whole-buffer abbreviation lookup
//! (`behavioral-invariants.md` §46; USER 2026-09-18 `ss` → 鎖匙 `só-sî`).
//!
//! The one continuous fetch that reads the `*-abbrev:` FST family — the
//! family tag is the authority, so every rowid under the key is a hit that
//! passes the source filter. Hermetic wire-format fixtures; the
//! production-artifact run is `composing/tests/candidate_dump.rs`.

use lexicon::dictionary_reader::{DictionaryReader, KAUTIAN_BIT};
use lexicon::search::{self, SearchParams};
use lexicon::{
    fetch_abbrev_candidates, AbbrevLeadingBoundary, AbbrevQuery, AbbrevSegment, AbbrevSegments,
    CustomEntry, LearnedEntry, TonePin, TypedBoundary, COVERAGE_KIND_ABBREV,
};
use phonetics::{InputMode, KeyFamily};
use ranking::{FrequencyData, FrequencyMap};

use crate::common::{build_tkdb_v4, build_wire_index, hanji_of, neutral_ctx};
use test_support::write_temp;

const DEFAULT_SOURCE: u16 = 1 << 11;

type DictRow = (u16, u32, u8, &'static str, &'static str);

/// Rows shared by every test; rowid = 1-based position.
///
/// trace: 鎖匙 só-sî → tl_abbrev "ss", poj_abbrev "ss", tps_abbrev ㄙㄒ;
/// 先生 sian-senn → "ss" (higher freq); 總鎖匙 tsóng-só-sî → "tss";
/// 食飯 tsia̍h-pn̄g → tl "tp", poj (chia̍h-pn̄g) "cp", tps ㄗㄅ;
/// 毋是 m̄-sī → tps_abbrev ㆬㄒ (syllabic nasal ㆬ, not the initial ㄇ);
/// 燒 sio (single syllable, no abbreviation).
fn rows() -> Vec<DictRow> {
    vec![
        (DEFAULT_SOURCE, 100, 2, "鎖匙", "só-sî"),
        (DEFAULT_SOURCE, 400, 2, "先生", "sian-senn"),
        (DEFAULT_SOURCE, 16, 3, "總鎖匙", "tsóng-só-sî"),
        (KAUTIAN_BIT, 144, 2, "食飯", "tsia̍h-pn̄g"),
        (DEFAULT_SOURCE, 27, 2, "毋是", "m̄-sī"),
        (DEFAULT_SOURCE, 9000, 1, "燒", "sio"),
    ]
}

fn open_dict(name: &str, rows: &[DictRow]) -> DictionaryReader {
    let path = write_temp(name, &build_tkdb_v4(b"TKDB", rows));
    DictionaryReader::open(&path).expect("dict.bin opens")
}

#[test]
fn tl_abbreviation_family_hits_ranked_by_frequency_with_record_metadata() {
    let idx = build_wire_index(
        "abbrev-tl.fst",
        &[
            ("tl-abbrev:ss", 1),
            ("tl-abbrev:ss", 2),
            ("tl-abbrev:tss", 3),
            ("tl:sosi", 1),
            ("tl:ss", 6), // a phonetic-family key never reaches the abbrev fetch
        ],
    );
    let dict = open_dict("abbrev-tl.dict.bin", &rows());
    let freq = FrequencyMap::new();
    let ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);
    let out = fetch_abbrev_candidates(&AbbrevQuery::unhyphenated("tl-abbrev:ss"), 2, &ctx);
    assert_eq!(hanji_of(&out), vec!["先生", "鎖匙"], "{out:?}");
    let sosi = &out[1];
    assert_eq!(sosi.roman, "só-sî");
    assert_eq!(sosi.canonical_tl, "só-sî");
    assert_eq!(sosi.consumed_span, (0, 2));
    assert_eq!(sosi.syllable_count, 2, "record's own syllable count");
    assert_eq!(sosi.coverage_kind, COVERAGE_KIND_ABBREV);
    assert!(!sosi.is_custom);
}

#[test]
fn source_filter_applies() {
    let idx = build_wire_index("abbrev-filter.fst", &[("tl-abbrev:tp", 4)]);
    let dict = open_dict("abbrev-filter.dict.bin", &rows());
    let freq = FrequencyMap::new();
    // Kautian on → 食飯 surfaces; only the default source on → dropped.
    let all = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(
            &AbbrevQuery::unhyphenated("tl-abbrev:tp"),
            2,
            &all
        )),
        vec!["食飯"]
    );
    let mut default_only = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);
    default_only.enabled_sources_bitmask = u32::from(DEFAULT_SOURCE);
    assert!(
        fetch_abbrev_candidates(&AbbrevQuery::unhyphenated("tl-abbrev:tp"), 2, &default_only)
            .is_empty()
    );
}

/// 鎖匙 picked through `ss` before: its abbreviation picks lift it over
/// the dictionary-frequent 先生.
#[test]
fn abbreviation_selection_outranks_dictionary_frequency() {
    let idx = build_wire_index(
        "abbrev-freq.fst",
        &[("tl-abbrev:ss", 1), ("tl-abbrev:ss", 2)],
    );
    let dict = open_dict("abbrev-freq.dict.bin", &rows());
    let mut freq = FrequencyMap::new();
    freq.insert(
        "鎖匙".to_string(),
        "só-sî".to_string(),
        FrequencyData {
            abbrev_count: 3,
            abbrev_last_used_ms: 1_000,
            ..FrequencyData::default()
        },
    );
    let mut ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);
    ctx.now_ms = 2_000;
    let out = fetch_abbrev_candidates(&AbbrevQuery::unhyphenated("tl-abbrev:ss"), 2, &ctx);
    assert_eq!(hanji_of(&out), vec!["鎖匙", "先生"], "{out:?}");
}

/// 鎖匙 typed in full (`soo-si`) many times: those reading picks do not
/// lift it under the abbreviation `ss`, so 先生 keeps its dictionary lead
/// and 鎖匙 carries no user weight there.
#[test]
fn reading_selection_does_not_lift_an_abbreviation_hit() {
    let idx = build_wire_index(
        "abbrev-read.fst",
        &[("tl-abbrev:ss", 1), ("tl-abbrev:ss", 2)],
    );
    let dict = open_dict("abbrev-read.dict.bin", &rows());
    let mut freq = FrequencyMap::new();
    freq.insert(
        "鎖匙".to_string(),
        "só-sî".to_string(),
        FrequencyData {
            count: 200,
            last_used_ms: 1_000,
            ..FrequencyData::default()
        },
    );
    let mut ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);
    ctx.now_ms = 2_000;
    let out = fetch_abbrev_candidates(&AbbrevQuery::unhyphenated("tl-abbrev:ss"), 2, &ctx);
    assert_eq!(hanji_of(&out), vec!["先生", "鎖匙"], "{out:?}");
    assert!(out.iter().all(|c| c.user_weight == 0.0), "{out:?}");
}

#[test]
fn poj_family_is_read_independently_of_tl() {
    // 食飯: POJ display `chia̍h-pn̄g` abbreviates to `cp`; the TL acronym
    // `tp` lives under `tl-abbrev:` and is not a POJ key.
    let idx = build_wire_index(
        "abbrev-poj.fst",
        &[
            ("poj-abbrev:cp", 4),
            ("tl-abbrev:tp", 4),
            ("poj-abbrev:ss", 1),
        ],
    );
    let dict = open_dict("abbrev-poj.dict.bin", &rows());
    let freq = FrequencyMap::new();
    let ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Poj);
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(
            &AbbrevQuery::unhyphenated("poj-abbrev:cp"),
            2,
            &ctx
        )),
        vec!["食飯"]
    );
    assert!(
        fetch_abbrev_candidates(&AbbrevQuery::unhyphenated("poj-abbrev:tp"), 2, &ctx).is_empty()
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(
            &AbbrevQuery::unhyphenated("poj-abbrev:ss"),
            2,
            &ctx
        )),
        vec!["鎖匙"]
    );
}

#[test]
fn a_tps_abbreviation_answers_every_reading_of_its_keys() {
    // 毋是's abbreviation face is ㆬㄒ (syllabic nasal). ㄇ and ㆬ are one key
    // (§35), so a typed `ㄇㄒ` finds it too; ㄋ is another key and does not.
    let idx = build_wire_index(
        "abbrev-tps.fst",
        &[("tps-abbrev:ㄙㄒ", 1), ("tps-abbrev:ㆬㄒ", 5)],
    );
    let dict = open_dict("abbrev-tps.dict.bin", &rows());
    let freq = FrequencyMap::new();
    let ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tps);
    let sosi = fetch_abbrev_candidates(&AbbrevQuery::unhyphenated("tps-abbrev:ㄙㄒ"), 6, &ctx);
    assert_eq!(hanji_of(&sosi), vec!["鎖匙"]);
    assert_eq!(sosi[0].consumed_span, (0, 6));
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(
            &AbbrevQuery::unhyphenated("tps-abbrev:ㆬㄒ"),
            6,
            &ctx
        )),
        vec!["毋是"]
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(
            &AbbrevQuery::unhyphenated("tps-abbrev:ㄇㄒ"),
            6,
            &ctx
        )),
        vec!["毋是"]
    );
    assert!(
        fetch_abbrev_candidates(&AbbrevQuery::unhyphenated("tps-abbrev:ㄋㄒ"), 6, &ctx).is_empty()
    );
}

#[test]
fn pool_is_sorted_and_not_truncated() {
    // 40 rows all abbreviating to `kk`, ascending frequency → the whole pool
    // comes back most-frequent first; the caller truncates AFTER its
    // cross-batch exclude (Step 4c), so nothing may be cut here.
    let rows: Vec<DictRow> = (0..40u32)
        .map(|i| {
            let hanji: &'static str = Box::leak(format!("詞{i}").into_boxed_str());
            (DEFAULT_SOURCE, 100 + i, 2, hanji, "ka-ki")
        })
        .collect();
    let dict = open_dict("abbrev-pool.dict.bin", &rows);
    let entries: Vec<(&str, u32)> = (1..=40).map(|rowid| ("tl-abbrev:kk", rowid)).collect();
    let idx = build_wire_index("abbrev-pool.fst", &entries);
    let freq = FrequencyMap::new();
    let ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);
    let out = fetch_abbrev_candidates(&AbbrevQuery::unhyphenated("tl-abbrev:kk"), 2, &ctx);
    assert_eq!(out.len(), 40, "un-truncated pool");
    assert_eq!(out[0].hanji.as_deref(), Some("詞39"), "most frequent first");
    assert_eq!(out[39].hanji.as_deref(), Some("詞0"));
}

#[test]
fn tab3_search_unions_the_phonetic_and_abbreviation_families() {
    // The dictionary browser keeps acronym matching (typing `ss` lists 鎖匙
    // and 先生) although the acronym keys moved out of the `tl:` range:
    // `search` reads both families — main exact, abbrev exact, main
    // prefix, abbrev prefix.
    let idx = build_wire_index(
        "abbrev-tab3.fst",
        &[
            ("tl:sosi", 1),
            ("tl-abbrev:ss", 1),
            ("tl-abbrev:ss", 2),
            ("tl:siansenn", 2),
            ("tl-abbrev:sst", 3), // prefix hit through the abbrev family (synthetic)
            ("tl:sio", 6),
        ],
    );
    let dict = open_dict("abbrev-tab3.dict.bin", &rows());
    let params = SearchParams {
        input: "ss".to_string(),
        family: KeyFamily::Tl,
        limit: 10,
        enabled_sources_bitmask: u32::MAX,
    };
    let rows = search::search(&params, &idx, &dict).expect("search succeeds");
    let hanji: Vec<&str> = rows.iter().filter_map(|r| r.hanji.as_deref()).collect();
    assert_eq!(hanji, vec!["先生", "鎖匙", "總鎖匙"], "{rows:?}");
}

fn segmented_query(
    fst_key: &str,
    leading: AbbrevLeadingBoundary,
    units: &[&str],
    khinsiann_after: &[bool],
) -> AbbrevQuery {
    AbbrevQuery {
        fst_key: fst_key.to_owned(),
        leading,
        segments: Some(AbbrevSegments {
            parts: units
                .iter()
                .map(|s| AbbrevSegment::Unit((*s).to_owned()))
                .collect(),
            khinsiann_after: khinsiann_after.to_vec(),
        }),
    }
}

fn mixed_query(
    fst_key: &str,
    leading: AbbrevLeadingBoundary,
    parts: Vec<AbbrevSegment>,
    khinsiann_after: &[bool],
) -> AbbrevQuery {
    AbbrevQuery {
        fst_key: fst_key.to_owned(),
        leading,
        segments: Some(AbbrevSegments {
            parts,
            khinsiann_after: khinsiann_after.to_vec(),
        }),
    }
}

fn hyphenated_rows() -> Vec<DictRow> {
    vec![
        (DEFAULT_SOURCE, 16, 3, "教育部", "kàu-io̍k-pōo"), // 1: k-i-p
        (DEFAULT_SOURCE, 100, 2, "政府", "tsìng-hú"),     // 2: ts-h (POJ ch-h)
        (DEFAULT_SOURCE, 231, 2, "做伙", "tsò-hué"),      // 3: ts-h (POJ ch-h)
        (DEFAULT_SOURCE, 16, 3, "董事會", "táng-sū-huē"), // 4: t-s-h (POJ t-s-h)
        (DEFAULT_SOURCE, 100, 2, "保護", "pó-hōo"),       // 5: p-h
        (DEFAULT_SOURCE, 300, 2, "ph-word", "phóo-hōo"),  // 6: ph (not p-h)
        (DEFAULT_SOURCE, 25, 2, "年月", "nî-ge̍h"),        // 7: n-g
        (DEFAULT_SOURCE, 200, 2, "黃酸", "n̂g-sng"),       // 8: ng-s
        (DEFAULT_SOURCE, 16, 3, "記起來", "kì--khí-lâi"), // 9: k--kh-l
        (DEFAULT_SOURCE, 32, 3, "光起來", "kng-khí-lâi"), // 10: k-kh-l
        (DEFAULT_SOURCE, 25, 2, "予我", "hōo--guá"),      // 11: h--g
        (DEFAULT_SOURCE, 100, 2, "戶外", "hōo-guā"),      // 12: h-g
        (DEFAULT_SOURCE, 50, 2, "毋是", "m̄ sī"),          // 13: m-s (space)
        (DEFAULT_SOURCE, 506, 2, "起來", "khí-lâi"),      // 14: kh-l (plain opening)
        (DEFAULT_SOURCE, 25, 2, "起來", "--khí-lâi"),     // 15: kh-l (-- opening)
        (DEFAULT_SOURCE, 257, 2, "返去", "tńg-khì"),      // 16: t-kh (plain opening)
        (DEFAULT_SOURCE, 25, 2, "--tńg-去", "--tńg-khì"), // 17: t-kh (-- opening)
        (DEFAULT_SOURCE, 500, 2, "台灣", "tâi-uân"),      // 18: t-u in TL, t-o in POJ
        (DEFAULT_SOURCE, 16, 3, "五福宮", "ngóo-hok-kiong"), // 19: ng-hk / ng-h-k
        (DEFAULT_SOURCE, 12, 4, "藍牙耳機", "nâ-gê hī-ki"), // 20: n-g-h-k
    ]
}

#[test]
fn segmented_query_matches_exact_leading_units_and_syllable_count() {
    let idx = build_wire_index(
        "abbrev-segmented.fst",
        &[
            ("tl-abbrev:kip", 1),
            ("tl-abbrev:tsh", 2),
            ("tl-abbrev:tsh", 3),
            ("tl-abbrev:tsh", 4),
            ("tl-abbrev:ph", 5),
            ("tl-abbrev:ng", 7),
            ("tl-abbrev:tu", 18),
            ("poj-abbrev:chh", 2),
            ("poj-abbrev:chh", 3),
            ("poj-abbrev:tsh", 4),
            ("poj-abbrev:to", 18),
        ],
    );
    let dict = open_dict("abbrev-segmented.dict.bin", &hyphenated_rows());
    let freq = FrequencyMap::new();
    let tl = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);

    // k-i-p matches 教育部 (3 syllables); k-i rejects 3-syllable k-i-p.
    let kip = segmented_query(
        "tl-abbrev:kip",
        AbbrevLeadingBoundary::Absent,
        &["k", "i", "p"],
        &[false, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&kip, 5, &tl)),
        vec!["教育部"]
    );
    let ki = segmented_query(
        "tl-abbrev:ki",
        AbbrevLeadingBoundary::Absent,
        &["k", "i"],
        &[false],
    );
    assert!(fetch_abbrev_candidates(&ki, 3, &tl).is_empty());

    // ts-h vs t-s-h under shared tl-abbrev:tsh key.
    let ts_h = segmented_query(
        "tl-abbrev:tsh",
        AbbrevLeadingBoundary::Absent,
        &["ts", "h"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ts_h, 4, &tl)),
        vec!["做伙", "政府"]
    );
    let t_s_h = segmented_query(
        "tl-abbrev:tsh",
        AbbrevLeadingBoundary::Absent,
        &["t", "s", "h"],
        &[false, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&t_s_h, 5, &tl)),
        vec!["董事會"]
    );

    // p-h rejects phóo-hōo; n-g keeps nî-ge̍h and rejects ng-…
    let ph = segmented_query(
        "tl-abbrev:ph",
        AbbrevLeadingBoundary::Absent,
        &["p", "h"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ph, 3, &tl)),
        vec!["保護"]
    );
    assert!(!ph.admits_tl_reading("phóo-hōo", InputMode::Tl));

    let ng = segmented_query(
        "tl-abbrev:ng",
        AbbrevLeadingBoundary::Absent,
        &["n", "g"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ng, 3, &tl)),
        vec!["年月"]
    );
    assert!(!ng.admits_tl_reading("n̂g-sng", InputMode::Tl));

    // POJ mode evaluates against POJ display form (`ch-h`, `t-s-h`, `t-o`).
    let poj = neutral_ctx(&idx, &dict, &freq, InputMode::Poj);
    let ch_h = segmented_query(
        "poj-abbrev:chh",
        AbbrevLeadingBoundary::Absent,
        &["ch", "h"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ch_h, 4, &poj)),
        vec!["做伙", "政府"]
    );
    let poj_t_s_h = segmented_query(
        "poj-abbrev:tsh",
        AbbrevLeadingBoundary::Absent,
        &["t", "s", "h"],
        &[false, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&poj_t_s_h, 5, &poj)),
        vec!["董事會"]
    );
    let poj_ts_h = segmented_query(
        "poj-abbrev:tsh",
        AbbrevLeadingBoundary::Absent,
        &["ts", "h"],
        &[false],
    );
    assert!(fetch_abbrev_candidates(&poj_ts_h, 4, &poj).is_empty());
    let poj_t_o = segmented_query(
        "poj-abbrev:to",
        AbbrevLeadingBoundary::Absent,
        &["t", "o"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&poj_t_o, 3, &poj)),
        vec!["台灣"]
    );
}

#[test]
fn interior_single_hyphen_matches_any_boundary_and_double_hyphen_requires_khinsiann() {
    let idx = build_wire_index(
        "abbrev-khinsiann.fst",
        &[
            ("tl-abbrev:kkhl", 9),
            ("tl-abbrev:kkhl", 10),
            ("tl-abbrev:hg", 11),
            ("tl-abbrev:hg", 12),
            ("tl-abbrev:ms", 13),
        ],
    );
    let dict = open_dict("abbrev-khinsiann.dict.bin", &hyphenated_rows());
    let freq = FrequencyMap::new();
    let ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);

    // Single `-` matches `-`, space, and `--`.
    let k_kh_l = segmented_query(
        "tl-abbrev:kkhl",
        AbbrevLeadingBoundary::Absent,
        &["k", "kh", "l"],
        &[false, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&k_kh_l, 6, &ctx)),
        vec!["光起來", "記起來"]
    );
    let m_s = segmented_query(
        "tl-abbrev:ms",
        AbbrevLeadingBoundary::Absent,
        &["m", "s"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&m_s, 3, &ctx)),
        vec!["毋是"]
    );

    // Explicit `--` requires khinsiann `--` at that boundary.
    let k_dd_kh_l = segmented_query(
        "tl-abbrev:kkhl",
        AbbrevLeadingBoundary::Absent,
        &["k", "kh", "l"],
        &[true, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&k_dd_kh_l, 7, &ctx)),
        vec!["記起來"]
    );

    let h_g = segmented_query(
        "tl-abbrev:hg",
        AbbrevLeadingBoundary::Absent,
        &["h", "g"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&h_g, 3, &ctx)),
        vec!["戶外", "予我"]
    );
    let h_dd_g = segmented_query(
        "tl-abbrev:hg",
        AbbrevLeadingBoundary::Absent,
        &["h", "g"],
        &[true],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&h_dd_g, 4, &ctx)),
        vec!["予我"]
    );
}

#[test]
fn leading_boundary_zero_filters_khinsiann_opening_readings() {
    let idx = build_wire_index(
        "abbrev-leading.fst",
        &[
            ("tl-abbrev:khl", 14),
            ("tl-abbrev:khl", 15),
            ("tl-abbrev:tkh", 16),
            ("tl-abbrev:tkh", 17),
        ],
    );
    let dict = open_dict("abbrev-leading.dict.bin", &hyphenated_rows());
    let freq = FrequencyMap::new();
    let ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);

    // Unhyphenated `-khl` vs `--khl`.
    let plain_unhyph = AbbrevQuery {
        fst_key: "tl-abbrev:khl".into(),
        leading: AbbrevLeadingBoundary::Plain,
        segments: None,
    };
    let out = fetch_abbrev_candidates(&plain_unhyph, 4, &ctx);
    assert_eq!(
        out.iter().map(|c| c.roman.as_str()).collect::<Vec<_>>(),
        vec!["khí-lâi"]
    );
    let khinsiann_unhyph = AbbrevQuery {
        fst_key: "tl-abbrev:khl".into(),
        leading: AbbrevLeadingBoundary::Khinsiann,
        segments: None,
    };
    let out = fetch_abbrev_candidates(&khinsiann_unhyph, 5, &ctx);
    assert_eq!(
        out.iter().map(|c| c.roman.as_str()).collect::<Vec<_>>(),
        vec!["khí-lâi", "--khí-lâi"]
    );

    // Hyphenated `-t-kh` vs `--t-kh`.
    let plain_hyph = segmented_query(
        "tl-abbrev:tkh",
        AbbrevLeadingBoundary::Plain,
        &["t", "kh"],
        &[false],
    );
    let out = fetch_abbrev_candidates(&plain_hyph, 5, &ctx);
    assert_eq!(
        out.iter().map(|c| c.roman.as_str()).collect::<Vec<_>>(),
        vec!["tńg-khì"]
    );
    let khinsiann_hyph = segmented_query(
        "tl-abbrev:tkh",
        AbbrevLeadingBoundary::Khinsiann,
        &["t", "kh"],
        &[false],
    );
    let out = fetch_abbrev_candidates(&khinsiann_hyph, 6, &ctx);
    assert_eq!(
        out.iter().map(|c| c.roman.as_str()).collect::<Vec<_>>(),
        vec!["tńg-khì", "--tńg-khì"]
    );
}

#[test]
fn user_rows_bypass_phonetic_tone_pin_and_follow_abbrev_query_rules() {
    let idx = build_wire_index("abbrev-user-rows.fst", &[]);
    let dict = open_dict("abbrev-user-rows.dict.bin", &hyphenated_rows());
    let freq = FrequencyMap::new();

    // Simulate a live phonetic TonePin::TypedTones from `t-k-t` (which rejects
    // abbreviated readings on the phonetic path).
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
            roman: "--tńg-khì".into(),
            hanji: Some("返去".into()),
        },
    ];
    let learned = vec![LearnedEntry {
        hanji: "阿姨".into(),
        canonical_tl: "a--î".into(),
    }];
    let abbreviated_learned = vec![
        LearnedEntry {
            hanji: "記起來".into(),
            canonical_tl: "kì--khí-lâi".into(),
        },
        LearnedEntry {
            hanji: "光起來".into(),
            canonical_tl: "kng-khí-lâi".into(),
        },
    ];

    let mut ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);
    ctx.custom = &custom;
    ctx.learned = &learned;
    ctx.abbreviated_learned = &abbreviated_learned;
    ctx.tone_pin = TonePin::TypedTones {
        mode: InputMode::Tl,
        typed: "tkt".into(),
        boundaries: vec![
            TypedBoundary {
                at: 1,
                khinsiann: false,
            },
            TypedBoundary {
                at: 2,
                khinsiann: false,
            },
        ],
        one_syllable_stretches: vec![],
    };

    // Custom 陳建中 succeeds despite live TonePin::TypedTones.
    let t_k_t = segmented_query(
        "tl-abbrev:tkt",
        AbbrevLeadingBoundary::Absent,
        &["t", "k", "t"],
        &[false, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&t_k_t, 5, &ctx)),
        vec!["陳建中"]
    );

    // POJ-stored custom `chia̍h-pn̄g` answers TL `ts-p` (never `t-s-p`) and POJ `ch-p`.
    let ts_p = segmented_query(
        "tl-abbrev:tsp",
        AbbrevLeadingBoundary::Absent,
        &["ts", "p"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ts_p, 4, &ctx)),
        vec!["食飯"]
    );
    let t_s_p = segmented_query(
        "tl-abbrev:tsp",
        AbbrevLeadingBoundary::Absent,
        &["t", "s", "p"],
        &[false, false],
    );
    assert!(fetch_abbrev_candidates(&t_s_p, 5, &ctx).is_empty());
    ctx.mode = InputMode::Poj;
    let ch_p = segmented_query(
        "poj-abbrev:chp",
        AbbrevLeadingBoundary::Absent,
        &["ch", "p"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ch_p, 4, &ctx)),
        vec!["食飯"]
    );
    ctx.mode = InputMode::Tl;

    // Leading `-` rejects custom `--tńg-khì`; `--` admits it.
    let plain_tkh = segmented_query(
        "tl-abbrev:tkh",
        AbbrevLeadingBoundary::Plain,
        &["t", "kh"],
        &[false],
    );
    assert!(fetch_abbrev_candidates(&plain_tkh, 5, &ctx).is_empty());
    let khinsiann_tkh = segmented_query(
        "tl-abbrev:tkh",
        AbbrevLeadingBoundary::Khinsiann,
        &["t", "kh"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&khinsiann_tkh, 6, &ctx)),
        vec!["返去"]
    );

    // Learned phrases: `k--kh-l` keeps `記起來` and drops `光起來`.
    let k_dd_kh_l = segmented_query(
        "tl-abbrev:kkhl",
        AbbrevLeadingBoundary::Absent,
        &["k", "kh", "l"],
        &[true, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&k_dd_kh_l, 7, &ctx)),
        vec!["記起來"]
    );

    // Learned phrase with `notone == abbrev` (`a--î`, `ai`) handed over in `ctx.learned`.
    let a_i = segmented_query(
        "tl-abbrev:ai",
        AbbrevLeadingBoundary::Absent,
        &["a", "i"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&a_i, 3, &ctx)),
        vec!["阿姨"]
    );
}

#[test]
fn mixed_unit_and_cluster_segments_match_boundaries_and_khinsiann() {
    let idx = build_wire_index(
        "abbrev-mixed.fst",
        &[
            ("tl-abbrev:nghk", 19),
            ("tl-abbrev:nghk", 20),
            ("tl-abbrev:tsh", 2),
            ("tl-abbrev:tsh", 3),
            ("tl-abbrev:tsh", 4),
            ("tl-abbrev:kkhl", 9),
            ("tl-abbrev:kkhl", 10),
            ("poj-abbrev:chh", 2),
            ("poj-abbrev:chh", 3),
            ("poj-abbrev:tsh", 4),
        ],
    );
    let dict = open_dict("abbrev-mixed.dict.bin", &hyphenated_rows());
    let freq = FrequencyMap::new();
    let tl = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);

    // `ng-hk` pins `ng` to 1 syllable (`五福宮`) and excludes 4-syllable `藍牙耳機`.
    let ng_hk = mixed_query(
        "tl-abbrev:nghk",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Unit("ng".into()),
            AbbrevSegment::Cluster("hk".into()),
        ],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ng_hk, 5, &tl)),
        vec!["五福宮"]
    );

    // `t-sh` pins `t` to 1 syllable (`董事會`) and excludes 2-syllable `ts` (`政府` / `做伙`).
    let t_sh = mixed_query(
        "tl-abbrev:tsh",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Unit("t".into()),
            AbbrevSegment::Cluster("sh".into()),
        ],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&t_sh, 4, &tl)),
        vec!["董事會"]
    );

    // `k--khl` matches `記起來` (`kì--khí-lâi`) and excludes `光起來` (`kng-khí-lâi`).
    let k_dd_khl = mixed_query(
        "tl-abbrev:kkhl",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Unit("k".into()),
            AbbrevSegment::Cluster("khl".into()),
        ],
        &[true],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&k_dd_khl, 6, &tl)),
        vec!["記起來"]
    );

    // Learned phrases: `gb-k--khl` checks boundary index after `gb` (`next_syll = 3`)
    // and keeps `我欲記起來`, rejecting `我欲光起來`. `gbt-sp` cannot split `ts`.
    let learned = vec![
        LearnedEntry {
            hanji: "我欲記起來".into(),
            canonical_tl: "guá beh kì--khí-lâi".into(),
        },
        LearnedEntry {
            hanji: "我欲光起來".into(),
            canonical_tl: "guá beh kng-khí-lâi".into(),
        },
        LearnedEntry {
            hanji: "我欲食飯".into(),
            canonical_tl: "guá beh tsia̍h-pn̄g".into(),
        },
    ];
    let mut learned_ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Tl);
    learned_ctx.abbreviated_learned = &learned;

    let gb_k_dd_khl = mixed_query(
        "tl-abbrev:gbkkhl",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Cluster("gb".into()),
            AbbrevSegment::Unit("k".into()),
            AbbrevSegment::Cluster("khl".into()),
        ],
        &[false, true],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&gb_k_dd_khl, 10, &learned_ctx)),
        vec!["我欲記起來"]
    );

    let gbt_sp = mixed_query(
        "tl-abbrev:gbtsp",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Cluster("gbt".into()),
            AbbrevSegment::Cluster("sp".into()),
        ],
        &[false],
    );
    assert!(fetch_abbrev_candidates(&gbt_sp, 6, &learned_ctx).is_empty());

    // POJ mode: `t-sh` matches `董事會` (`táng-sū-hōe`), and `g-bchp` matches learned `我欲食飯` (`góa beh chia̍h-pn̄g`).
    let mut poj_learned_ctx = neutral_ctx(&idx, &dict, &freq, InputMode::Poj);
    poj_learned_ctx.abbreviated_learned = &learned;
    let poj_t_sh = mixed_query(
        "poj-abbrev:tsh",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Unit("t".into()),
            AbbrevSegment::Cluster("sh".into()),
        ],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&poj_t_sh, 4, &poj_learned_ctx)),
        vec!["董事會"]
    );
    let g_bchp = mixed_query(
        "poj-abbrev:gbchp",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Unit("g".into()),
            AbbrevSegment::Cluster("bchp".into()),
        ],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&g_bchp, 6, &poj_learned_ctx)),
        vec!["我欲食飯"]
    );
}

#[test]
fn segmented_tps_queries_match_boundaries_ambiguity_dialects_and_user_rows() {
    let tps_rows: Vec<DictRow> = vec![
        (DEFAULT_SOURCE, 16, 3, "教育部", "kàu-io̍k-pōo"), // 1: ㄍㄧㄅ
        (DEFAULT_SOURCE, 25, 2, "毋是", "m̄-sī"),          // 2: ㆬㄒ
        (DEFAULT_SOURCE, 138, 2, "名聲", "miâ-siann"),    // 3: ㄇㄒ
        (DEFAULT_SOURCE, 200, 2, "黃酸", "n̂g-sng"),       // 4: ㆭㄙ
        (DEFAULT_SOURCE, 50, 2, "電腦", "tiān-náu"),      // 5: ㄉㄋ
        (DEFAULT_SOURCE, 16, 3, "記起來", "kì--khí-lâi"), // 6: ㄍㄎㄌ (khinsiann)
        (DEFAULT_SOURCE, 32, 3, "光起來", "kng-khí-lâi"), // 7: ㄍㄎㄌ (plain)
        (DEFAULT_SOURCE, 257, 2, "返去", "tńg-khì"),      // 8: ㄉㄎ (plain)
        (DEFAULT_SOURCE, 25, 2, "--tńg-去", "--tńg-khì"), // 9: ㄉㄎ (-- opening)
        (DEFAULT_SOURCE, 110, 3, "會用得", "erē-īng-tit"), // 10: ㄜㄧㄉ / ㄛㄧㄉ
        (DEFAULT_SOURCE, 25, 2, "入學er", "li̍p-o̍rh"),     // 11: ㄌㄜ / ㄌㄛ
        (DEFAULT_SOURCE, 25, 2, "入學o", "li̍p-o̍h"),       // 12: ㄌㄛ
        (DEFAULT_SOURCE, 100, 2, "病院", "pēnn-īnn"),     // 13: ㄅㆪ
        (DEFAULT_SOURCE, 16, 3, "育幼院", "io̍k-iù-īnn"),  // 14: ㄧㄧㆪ
        (DEFAULT_SOURCE, 30, 2, "ê-ngóo", "ê-ngóo"),      // 15: ㆤㄫ
        (DEFAULT_SOURCE, 30, 2, "ee-ngóo", "ee-ngóo"),    // 16: ㄝㄫ
        (DEFAULT_SOURCE, 30, 2, "ee-ing", "ee-ing"),      // 17: ㄝㄥ (eng false positive)
    ];
    let idx = build_wire_index(
        "abbrev-tps-seg.fst",
        &[
            ("tps-abbrev:ㄍㄧㄅ", 1),
            ("tps-abbrev:ㆬㄒ", 2),
            ("tps-abbrev:ㄇㄒ", 3),
            ("tps-abbrev:ㆭㄙ", 4),
            ("tps-abbrev:ㄉㄋ", 5),
            ("tps-abbrev:ㄍㄎㄌ", 6),
            ("tps-abbrev:ㄍㄎㄌ", 7),
            ("tps-abbrev:ㄉㄎ", 8),
            ("tps-abbrev:ㄉㄎ", 9),
            ("tps-abbrev:ㄜㄧㄉ", 10),
            ("tps-abbrev:ㄛㄧㄉ", 10),
            ("tps-abbrev:ㄌㄜ", 11),
            ("tps-abbrev:ㄌㄛ", 11),
            ("tps-abbrev:ㄌㄛ", 12),
            ("tps-abbrev:ㄅㆪ", 13),
            ("tps-abbrev:ㄧㄧㆪ", 14),
            ("tps-abbrev:ㆤㄫ", 15),
            ("tps-abbrev:ㄝㄫ", 16),
            ("tps-abbrev:ㄝㄥ", 17),
        ],
    );
    let dict = open_dict("abbrev-tps-seg.dict.bin", &tps_rows);
    let freq = FrequencyMap::new();
    let tps = neutral_ctx(&idx, &dict, &freq, InputMode::Tps);

    // `ㄍ ㄧ ㄅ` matches 教育部; `ㄍ ㄧ` rejects 3-syllable 教育部.
    let g_i_p = segmented_query(
        "tps-abbrev:ㄍㄧㄅ",
        AbbrevLeadingBoundary::Absent,
        &["ㄍ", "ㄧ", "ㄅ"],
        &[false, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&g_i_p, 11, &tps)),
        vec!["教育部"]
    );
    let g_i = segmented_query(
        "tps-abbrev:ㄍㄧ",
        AbbrevLeadingBoundary::Absent,
        &["ㄍ", "ㄧ"],
        &[false],
    );
    assert!(fetch_abbrev_candidates(&g_i, 7, &tps).is_empty());

    // §35 dual-form ambiguity: `ㄇ ㄒ` → 名聲 + 毋是; `ㄫ ㄙ` → 黃酸; `ㄉ ㄣ` → 電腦.
    let m_s = segmented_query(
        "tps-abbrev:ㄇㄒ",
        AbbrevLeadingBoundary::Absent,
        &["ㄇ", "ㄒ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&m_s, 7, &tps)),
        vec!["名聲", "毋是"]
    );
    let ng_s = segmented_query(
        "tps-abbrev:ㄫㄙ",
        AbbrevLeadingBoundary::Absent,
        &["ㄫ", "ㄙ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ng_s, 7, &tps)),
        vec!["黃酸"]
    );
    let t_en = segmented_query(
        "tps-abbrev:ㄉㄣ",
        AbbrevLeadingBoundary::Absent,
        &["ㄉ", "ㄣ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&t_en, 7, &tps)),
        vec!["電腦"]
    );

    // Mixed cluster + khinsiann `--`.
    let g_khl = mixed_query(
        "tps-abbrev:ㄍㄎㄌ",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Unit("ㄍ".into()),
            AbbrevSegment::Cluster("ㄎㄌ".into()),
        ],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&g_khl, 10, &tps)),
        vec!["光起來", "記起來"]
    );
    let g_dd_khl = mixed_query(
        "tps-abbrev:ㄍㄎㄌ",
        AbbrevLeadingBoundary::Absent,
        vec![
            AbbrevSegment::Unit("ㄍ".into()),
            AbbrevSegment::Cluster("ㄎㄌ".into()),
        ],
        &[true],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&g_dd_khl, 11, &tps)),
        vec!["記起來"]
    );

    // Leading boundary-0: `-ㄉ ㄎ` rejects `--tńg-khì`; `--ㄉ ㄎ` admits both.
    let single_tk = segmented_query(
        "tps-abbrev:ㄉㄎ",
        AbbrevLeadingBoundary::Plain,
        &["ㄉ", "ㄎ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&single_tk, 8, &tps)),
        vec!["返去"]
    );
    let double_tk = segmented_query(
        "tps-abbrev:ㄉㄎ",
        AbbrevLeadingBoundary::Khinsiann,
        &["ㄉ", "ㄎ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&double_tk, 9, &tps)),
        vec!["返去", "--tńg-去"]
    );

    // Dialect `ㄜ` ↔ `ㄛ` and glyph alias `ㆳ` → `ㆪ`.
    for (fst, first) in [("tps-abbrev:ㄜㄧㄉ", "ㄜ"), ("tps-abbrev:ㄛㄧㄉ", "ㄛ")] {
        let q = segmented_query(
            fst,
            AbbrevLeadingBoundary::Absent,
            &[first, "ㄧ", "ㄉ"],
            &[false, false],
        );
        assert_eq!(
            hanji_of(&fetch_abbrev_candidates(&q, 11, &tps)),
            vec!["會用得"],
            "{fst}"
        );
    }
    let l_er = segmented_query(
        "tps-abbrev:ㄌㄜ",
        AbbrevLeadingBoundary::Absent,
        &["ㄌ", "ㄜ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&l_er, 7, &tps)),
        vec!["入學er"]
    );
    let l_or = segmented_query(
        "tps-abbrev:ㄌㄛ",
        AbbrevLeadingBoundary::Absent,
        &["ㄌ", "ㄛ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&l_or, 7, &tps)),
        vec!["入學er", "入學o"]
    );
    let p_inn = segmented_query(
        "tps-abbrev:ㄅㆪ",
        AbbrevLeadingBoundary::Absent,
        &["ㄅ", "ㆳ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&p_inn, 7, &tps)),
        vec!["病院"]
    );
    let i_i_inn = segmented_query(
        "tps-abbrev:ㄧㄧㆪ",
        AbbrevLeadingBoundary::Absent,
        &["ㄧ", "ㄧ", "ㆳ"],
        &[false, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&i_i_inn, 11, &tps)),
        vec!["育幼院"]
    );

    // `ㆤ ㄫ` must reject both `ee-ngóo` and `reads_as_tps_eng` FST hit `ee-ing` (`ㄝㄥ`).
    let e_ng = segmented_query(
        "tps-abbrev:ㆤㄫ",
        AbbrevLeadingBoundary::Absent,
        &["ㆤ", "ㄫ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&e_ng, 7, &tps)),
        vec!["ê-ngóo"]
    );

    // Custom entries & learned phrases under TPS.
    let custom = vec![
        CustomEntry {
            roman: "Tâi-gí 2".into(),
            hanji: Some("台語2".into()),
        },
        CustomEntry {
            roman: "éng-hó".into(),
            hanji: Some("永好".into()),
        },
        CustomEntry {
            roman: "chia̍h-pn̄g".into(),
            hanji: Some("食飯".into()),
        },
        CustomEntry {
            roman: "--kài-hó".into(),
            hanji: Some("蓋好".into()),
        },
        CustomEntry {
            roman: "kì--khí-lâi 2".into(),
            hanji: Some("記起來2".into()),
        },
        CustomEntry {
            roman: "--kài-hó 2".into(),
            hanji: Some("蓋好2".into()),
        },
    ];
    let learned = vec![
        LearnedEntry {
            hanji: "記起來".into(),
            canonical_tl: "kì--khí-lâi".into(),
        },
        LearnedEntry {
            hanji: "光起來".into(),
            canonical_tl: "kng-khí-lâi".into(),
        },
        LearnedEntry {
            hanji: "台北101".into(),
            canonical_tl: "tâi-pak 101".into(),
        },
        LearnedEntry {
            hanji: "台北中101".into(),
            canonical_tl: "tâi 101 pak".into(),
        },
        LearnedEntry {
            hanji: "學記起來2".into(),
            canonical_tl: "kì--khí-lâi 2".into(),
        },
        LearnedEntry {
            hanji: "學蓋好2".into(),
            canonical_tl: "--kài-hó 2".into(),
        },
    ];
    let empty_idx = build_wire_index("abbrev-tps-user.fst", &[]);
    let mut user_ctx = neutral_ctx(&empty_idx, &dict, &freq, InputMode::Tps);
    user_ctx.custom = &custom;
    user_ctx.abbreviated_learned = &learned;

    let t_g = segmented_query(
        "tps-abbrev:ㄉㆣ",
        AbbrevLeadingBoundary::Absent,
        &["ㄉ", "ㆣ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&t_g, 7, &user_ctx)),
        vec!["台語2"]
    );
    for (fst, first) in [("tps-abbrev:ㄝㄏ", "ㄝ"), ("tps-abbrev:ㄧㄏ", "ㄧ")] {
        let q = segmented_query(fst, AbbrevLeadingBoundary::Absent, &[first, "ㄏ"], &[false]);
        assert_eq!(
            hanji_of(&fetch_abbrev_candidates(&q, 7, &user_ctx)),
            vec!["永好"],
            "{fst}"
        );
    }
    let ts_p = segmented_query(
        "tps-abbrev:ㄐㄅ",
        AbbrevLeadingBoundary::Absent,
        &["ㄐ", "ㄅ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&ts_p, 7, &user_ctx)),
        vec!["食飯"]
    );
    let plain_kh = segmented_query(
        "tps-abbrev:ㄍㄏ",
        AbbrevLeadingBoundary::Plain,
        &["ㄍ", "ㄏ"],
        &[false],
    );
    assert!(fetch_abbrev_candidates(&plain_kh, 8, &user_ctx).is_empty());
    let dd_kh = segmented_query(
        "tps-abbrev:ㄍㄏ",
        AbbrevLeadingBoundary::Khinsiann,
        &["ㄍ", "ㄏ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&dd_kh, 9, &user_ctx)),
        vec!["蓋好", "蓋好2", "學蓋好2"]
    );
    let g_dd_k_l = segmented_query(
        "tps-abbrev:ㄍㄎㄌ",
        AbbrevLeadingBoundary::Absent,
        &["ㄍ", "ㄎ", "ㄌ"],
        &[true, false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&g_dd_k_l, 12, &user_ctx)),
        vec!["記起來2", "記起來", "學記起來2"]
    );
    let t_p = segmented_query(
        "tps-abbrev:ㄉㄅ",
        AbbrevLeadingBoundary::Absent,
        &["ㄉ", "ㄅ"],
        &[false],
    );
    assert_eq!(
        hanji_of(&fetch_abbrev_candidates(&t_p, 7, &user_ctx)),
        vec!["台北101", "台北中101"]
    );
}
