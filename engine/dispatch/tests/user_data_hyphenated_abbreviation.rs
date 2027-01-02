//! Hyphenated TL/POJ abbreviations through `dispatch` with real SQLite user
//! data stores and the production lexicon (§46, issue #1352):
//! - custom dictionary entries bypass phonetic `TonePin` and obey the
//!   abbreviation query's leading-unit / khinsiann / boundary-0 rules;
//! - learned phrases follow the same rules and touch their phrase on pick;
//! - picking an entry via a hyphenated abbreviation (`k-i-p`) shares the
//!   `abbrev_count` bucket with the unhyphenated form (`kip`).
//!
//! Own process: the user-data handle is process-wide.
#![cfg(feature = "user-data")]

mod common;

use common::{open_user_data, production_lexicon_ready, tl_config};
use protos::engine::{
    composing_request, CandidateMessage, CommitContinuous, CommitOutcome, CommitScript,
    ComposingResponse, FetchAtPos, Start,
};
use userdata::UserDataStores;

fn composing(method: composing_request::Method) -> ComposingResponse {
    common::composing(tl_config(false), 7, method, None)
}

fn listed(raw: &str) -> Vec<CandidateMessage> {
    composing(composing_request::Method::Start(Start {
        text: raw.to_owned(),
    }));
    composing(composing_request::Method::FetchAtPos(FetchAtPos {
        now_ms: userdata::unix_millis_now() + 1_000,
        ..FetchAtPos::default()
    }))
    .continuous
    .expect("a list")
    .candidates
}

fn pick_whole_buffer(row: &CandidateMessage) {
    let committed = composing(composing_request::Method::CommitContinuous(
        CommitContinuous {
            canonical_text: row.display_text.clone(),
            association_tl: row.canonical_tl.clone(),
            hanji: row.hanji.clone(),
            consumed_bytes: row.consumed_span_end,
            syllable_count: row.syllable_count,
            script: CommitScript::Lead as i32,
            roman: row.roman.clone(),
            listing_token: None,
        },
    ));
    assert_eq!(
        committed.commit.map(|commit| commit.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
}

fn counts(stores: &UserDataStores, word: &str, tl: &str) -> Option<(i64, i64)> {
    stores
        .frequency
        .all_rows()?
        .into_iter()
        .find(|row| row.word == word && row.tl == tl)
        .map(|row| (row.count, row.abbrev_count))
}

#[test]
fn custom_learned_and_shared_abbrev_bucket_work_across_hyphenated_queries() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    open_user_data(directory.path());
    let stores = common::user_data_stores();

    // 1. Custom dictionary entry: 陳建中 / Tân Kiàn-tiong via `t-k-t` (not `t-k`),
    //    plus `--`-opening `--kài-hó` / 蓋好 via `--k-h` (rejected by `-k-h`).
    assert!(stores
        .custom_dictionary
        .upsert(&userdata::CustomDictionaryRow::new(
            "Tân Kiàn-tiong",
            "陳建中",
        ))
        .is_ok());
    assert!(stores
        .custom_dictionary
        .upsert(&userdata::CustomDictionaryRow::new("--kài-hó", "蓋好"))
        .is_ok());
    stores.custom_dictionary.all_rows().unwrap();

    let tk = listed("t-k");
    assert!(
        tk.iter().all(|r| r.hanji.as_deref() != Some("陳建中")),
        "`t-k` must not list 3-syllable 陳建中: {tk:?}"
    );
    let tkt = listed("t-k-t");
    let custom_row = tkt
        .iter()
        .find(|r| r.hanji.as_deref() == Some("陳建中") && r.consumed_span_end == 5)
        .unwrap_or_else(|| panic!("`t-k-t` must list custom 陳建中: {tkt:?}"));
    pick_whole_buffer(custom_row);
    assert_eq!(counts(stores, "陳建中", "tân kiàn-tiong"), Some((1, 1)));

    let single_kh = listed("-k-h");
    assert!(
        single_kh.iter().all(|r| r.canonical_tl != "--kài-hó"),
        "`-k-h` must reject `--`-opening custom entry: {single_kh:?}"
    );
    let double_kh = listed("--k-h");
    assert!(
        double_kh
            .iter()
            .any(|r| r.hanji.as_deref() == Some("--蓋好") && r.canonical_tl == "--kài-hó"),
        "`--k-h` must admit `--`-opening custom entry: {double_kh:?}"
    );

    // 2. Learned phrases: 我欲食飯 (`g-b-ts-p`), 我欲記起來 (`g-b-k-kh-l` / `g-b-k--kh-l`).
    stores
        .learned_phrases
        .learn_phrase("我欲食飯", "guá beh tsia̍h-pn̄g");
    stores
        .learned_phrases
        .learn_phrase("我欲記起來", "guá beh kì--khí-lâi");
    stores
        .learned_phrases
        .learn_phrase("我欲光起來", "guá beh kng-khí-lâi");
    stores.learned_phrases.all_rows();

    let gbtsp = listed("g-b-ts-p");
    let learned_gbtsp = gbtsp
        .iter()
        .find(|r| r.hanji.as_deref() == Some("我欲食飯") && r.consumed_span_end == 8)
        .unwrap_or_else(|| panic!("`g-b-ts-p` must list 我欲食飯: {gbtsp:?}"));
    pick_whole_buffer(learned_gbtsp);
    assert_eq!(
        counts(stores, "我欲食飯", "guá beh tsia̍h-pn̄g"),
        Some((1, 1))
    );
    let learn_count = stores
        .learned_phrases
        .all_rows()
        .unwrap()
        .into_iter()
        .find(|r| r.hanji == "我欲食飯" && r.canonical_tl == "guá beh tsia̍h-pn̄g")
        .map(|r| r.learn_count);
    assert_eq!(learn_count, Some(2));

    let g_b_k_kh_l = listed("g-b-k-kh-l");
    assert!(
        g_b_k_kh_l
            .iter()
            .any(|r| r.hanji.as_deref() == Some("我欲記起來"))
            && g_b_k_kh_l
                .iter()
                .any(|r| r.hanji.as_deref() == Some("我欲光起來")),
        "`g-b-k-kh-l` must match both plain and khinsiann learned phrases: {g_b_k_kh_l:?}"
    );

    let g_b_k_dd_kh_l = listed("g-b-k--kh-l");
    assert!(
        g_b_k_dd_kh_l
            .iter()
            .any(|r| r.hanji.as_deref() == Some("我欲記起來")
                && r.canonical_tl == "guá beh kì--khí-lâi"),
        "`g-b-k--kh-l` must keep learned 我欲記起來: {g_b_k_dd_kh_l:?}"
    );
    assert!(
        g_b_k_dd_kh_l
            .iter()
            .all(|r| r.hanji.as_deref() != Some("我欲光起來")),
        "`g-b-k--kh-l` must reject plain learned 我欲光起來: {g_b_k_dd_kh_l:?}"
    );

    // 3. Shared learning bucket `k-i-p` ↔ `kip`:
    // Before pick, plain `kip` ranks a single-syllable `kip` reading ahead of 教育部.
    let kip_before = listed("kip");
    let before_hanji: Vec<&str> = kip_before
        .iter()
        .filter_map(|r| r.hanji.as_deref())
        .collect();
    let kau_before = before_hanji
        .iter()
        .position(|&h| h == "教育部")
        .expect("教育部 in plain `kip`");
    assert!(
        kau_before > 0,
        "before pick, 教育部 sits behind readings: {before_hanji:?}"
    );

    // Pick 教育部 through `k-i-p`.
    let k_i_p = listed("k-i-p");
    let kau_row = k_i_p
        .iter()
        .find(|r| r.hanji.as_deref() == Some("教育部") && r.canonical_tl == "kàu-io̍k-pōo")
        .unwrap_or_else(|| panic!("教育部 in `k-i-p`: {k_i_p:?}"));
    pick_whole_buffer(kau_row);
    assert_eq!(counts(stores, "教育部", "kàu-io̍k-pōo"), Some((1, 1)));

    // Afterward, plain `kip` promotes 教育部 ahead of never-picked `kip` readings.
    let kip_after = listed("kip");
    let after_hanji: Vec<&str> = kip_after
        .iter()
        .filter_map(|r| r.hanji.as_deref())
        .collect();
    assert_eq!(
        after_hanji.first().copied(),
        Some("教育部"),
        "pick via `k-i-p` must lift 教育部 on plain `kip`: {after_hanji:?}"
    );

    // 4. Mixed-style partial hyphenation through dispatch:
    //    `g-btsp` lists 我欲食飯, `g-b-k--khl` lists 我欲記起來 (excluding 我欲光起來),
    //    and `ng-hk` lists 五福宮 (excluding 藍牙耳機).
    let g_btsp = listed("g-btsp");
    assert!(
        g_btsp.iter().any(
            |r| r.hanji.as_deref() == Some("我欲食飯") && r.canonical_tl == "guá beh tsia̍h-pn̄g"
        ),
        "`g-btsp` must list 我欲食飯: {g_btsp:?}"
    );
    let g_b_k_dd_khl = listed("g-b-k--khl");
    assert!(
        g_b_k_dd_khl
            .iter()
            .any(|r| r.hanji.as_deref() == Some("我欲記起來")
                && r.canonical_tl == "guá beh kì--khí-lâi"),
        "`g-b-k--khl` must list 我欲記起來: {g_b_k_dd_khl:?}"
    );
    assert!(
        g_b_k_dd_khl
            .iter()
            .all(|r| r.hanji.as_deref() != Some("我欲光起來")),
        "`g-b-k--khl` must exclude 我欲光起來: {g_b_k_dd_khl:?}"
    );
    let ng_hk = listed("ng-hk");
    assert!(
        ng_hk.iter().any(|r| r.hanji.as_deref() == Some("五福宮")),
        "`ng-hk` must list 五福宮: {ng_hk:?}"
    );
    assert!(
        ng_hk.iter().all(|r| r.hanji.as_deref() != Some("藍牙耳機")),
        "`ng-hk` must exclude 藍牙耳機: {ng_hk:?}"
    );
}
