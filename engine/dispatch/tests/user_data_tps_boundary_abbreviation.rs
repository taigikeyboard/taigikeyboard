//! TPS manual syllable-boundary abbreviations through `dispatch` with real
//! SQLite user data stores and the production lexicon (§46, issue #1353):
//! - custom dictionary entries obey TPS boundary / khinsiann / boundary-0 /
//!   `er`↔`or` / `ㆳ`→`ㆪ` / number-token rules;
//! - learned phrases follow the same rules and touch their phrase on pick;
//! - picking an entry via a spaced abbreviation (`ㄍ ㄧ ㄅ`) shares the
//!   `abbrev_count` bucket with the unseparated form (`ㄍㄧㆴ` from `TpsKey` `ㄍㄧㄅ`).
//!
//! Own process: the user-data handle is process-wide.
#![cfg(feature = "user-data")]

mod common;

use common::{open_user_data, production_lexicon_ready};
use protos::engine::{
    composing_request, AppConfig, CandidateMessage, CommitContinuous, CommitOutcome, CommitScript,
    ComposingResponse, FetchAtPos, Start, TpsKey,
};
use userdata::UserDataStores;

fn tps_config() -> AppConfig {
    AppConfig {
        input_mode: "tps".to_owned(),
        ..AppConfig::default()
    }
}

fn composing(method: composing_request::Method) -> ComposingResponse {
    common::composing(tps_config(), 7, method, None)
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

fn listed_typed(keys: &str) -> Vec<CandidateMessage> {
    composing(composing_request::Method::Start(Start {
        text: String::new(),
    }));
    for ch in keys.chars() {
        composing(composing_request::Method::TpsKey(TpsKey {
            key: ch.to_string(),
        }));
    }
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
fn custom_learned_and_shared_abbrev_bucket_work_across_tps_boundary_queries() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    open_user_data(directory.path());
    let stores = common::user_data_stores();

    // 1. Custom dictionary entries under TPS boundary queries.
    for (roman, hanji) in [
        ("Tân Kiàn-tiong", "陳建中"),
        ("Tâi-gí 2", "台語2"),
        ("--kài-hó", "蓋好"),
        ("kì--khí-lâi 2", "自訂記起來2"),
        ("--kài-hó 2", "自訂蓋好2"),
        ("tán--1-ē", "等1下"),
        ("--2-khí-lâi", "2起來"),
        ("erē-īng-tit", "自訂會用得"),
        ("pēnn-īnn", "自訂病院"),
    ] {
        assert!(stores
            .custom_dictionary
            .upsert(&userdata::CustomDictionaryRow::new(roman, hanji))
            .is_ok());
    }
    stores.custom_dictionary.all_rows().unwrap();

    let tk = listed("ㄉ ㄍ");
    assert!(
        tk.iter().all(|r| r.hanji.as_deref() != Some("陳建中")),
        "`ㄉ ㄍ` must not list 3-syllable 陳建中: {tk:?}"
    );
    let tkt = listed("ㄉ ㄍ ㄉ");
    let custom_row = tkt
        .iter()
        .find(|r| {
            r.hanji.as_deref() == Some("陳建中") && r.consumed_span_end == "ㄉ ㄍ ㄉ".len() as u32
        })
        .unwrap_or_else(|| panic!("`ㄉ ㄍ ㄉ` must list custom 陳建中: {tkt:?}"));
    pick_whole_buffer(custom_row);
    assert_eq!(counts(stores, "陳建中", "tân kiàn-tiong"), Some((1, 1)));

    assert!(
        listed("ㄉ ㆣ")
            .iter()
            .any(|r| r.hanji.as_deref() == Some("台語2")),
        "`ㄉ ㆣ` must list custom 台語2"
    );
    assert!(
        listed("-ㄍ ㄏ")
            .iter()
            .all(|r| r.canonical_tl != "--kài-hó"),
        "`-ㄍ ㄏ` must reject `--`-opening custom entry"
    );
    assert!(
        listed("--ㄍ ㄏ")
            .iter()
            .any(|r| r.hanji.as_deref() == Some("--蓋好") && r.canonical_tl == "--kài-hó"),
        "`--ㄍ ㄏ` must admit `--`-opening custom entry"
    );
    assert!(
        listed("-ㄍ ㄏ")
            .iter()
            .all(|r| r.hanji.as_deref() != Some("-自訂蓋好2")),
        "`-ㄍ ㄏ` must reject `--`-opening number-token custom entry"
    );
    assert!(
        listed("--ㄍ ㄏ")
            .iter()
            .any(|r| r.hanji.as_deref() == Some("--自訂蓋好2") && r.canonical_tl == "--kài-hó 2"),
        "`--ㄍ ㄏ` must admit `--`-opening number-token custom entry"
    );
    for raw in ["ㄍ ㄎ ㄌ", "ㄍ--ㄎ ㄌ"] {
        assert!(
            listed(raw)
                .iter()
                .any(|r| r.hanji.as_deref() == Some("自訂記起來2")
                    && r.canonical_tl == "kì--khí-lâi 2"),
            "{raw:?} must list number-token custom entry preserving `--`"
        );
    }
    for raw in ["ㄉ ㆤ", "ㄉ--ㆤ"] {
        assert!(
            listed(raw)
                .iter()
                .any(|r| r.hanji.as_deref() == Some("等1下") && r.canonical_tl == "tán--1-ē"),
            "{raw:?} must list custom entry keeping `--` before dropped number token"
        );
    }
    assert!(
        listed("-ㄎ ㄌ")
            .iter()
            .all(|r| r.canonical_tl != "--2-khí-lâi"),
        "`-ㄎ ㄌ` must reject `--2-khí-lâi` (leading `--` before dropped number token)"
    );
    assert!(
        listed("--ㄎ ㄌ")
            .iter()
            .any(|r| r.hanji.as_deref() == Some("--2起來") && r.canonical_tl == "--2-khí-lâi"),
        "`--ㄎ ㄌ` must admit `--2-khí-lâi`"
    );
    for raw in ["ㄛ ㄧ ㄉ", "ㄜ ㄧ ㄉ"] {
        assert!(
            listed(raw)
                .iter()
                .any(|r| r.hanji.as_deref() == Some("自訂會用得")),
            "{raw:?} must list custom erē-īng-tit"
        );
    }
    assert!(
        listed("ㄅ ㆳ")
            .iter()
            .any(|r| r.hanji.as_deref() == Some("自訂病院")),
        "`ㄅ ㆳ` must list custom pēnn-īnn"
    );

    // 2. Learned phrases under TPS boundary queries.
    stores
        .learned_phrases
        .learn_phrase("我欲食飯", "guá beh tsia̍h-pn̄g");
    stores
        .learned_phrases
        .learn_phrase("我欲記起來", "guá beh kì--khí-lâi");
    stores
        .learned_phrases
        .learn_phrase("我欲光起來", "guá beh kng-khí-lâi");
    stores.learned_phrases.learn_phrase("毋是測試", "m̄-sī");
    stores
        .learned_phrases
        .learn_phrase("台北101", "tâi-pak 101");
    stores
        .learned_phrases
        .learn_phrase("台101北", "tâi 101 pak");
    stores
        .learned_phrases
        .learn_phrase("學記起來2", "kì--khí-lâi 2");
    stores.learned_phrases.all_rows();

    let g_b_j_p = listed("ㆣ ㆠ ㄐ ㄅ");
    let learned_row = g_b_j_p
        .iter()
        .find(|r| {
            r.hanji.as_deref() == Some("我欲食飯")
                && r.consumed_span_end == "ㆣ ㆠ ㄐ ㄅ".len() as u32
        })
        .unwrap_or_else(|| panic!("`ㆣ ㆠ ㄐ ㄅ` must list 我欲食飯: {g_b_j_p:?}"));
    pick_whole_buffer(learned_row);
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

    assert!(
        listed("ㆣ ㆠㄐㄅ")
            .iter()
            .any(|r| r.hanji.as_deref() == Some("我欲食飯")),
        "`ㆣ ㆠㄐㄅ` must list learned 我欲食飯"
    );
    let g_b_g_k_l = listed("ㆣ ㆠ ㄍ ㄎ ㄌ");
    assert!(
        g_b_g_k_l
            .iter()
            .any(|r| r.hanji.as_deref() == Some("我欲記起來"))
            && g_b_g_k_l
                .iter()
                .any(|r| r.hanji.as_deref() == Some("我欲光起來")),
        "{g_b_g_k_l:?}"
    );
    for raw in ["ㆣ ㆠ ㄍ--ㄎ-ㄌ", "ㆣ ㆠ ㄍ--ㄎㄌ"] {
        let rows = listed(raw);
        assert!(
            rows.iter().any(|r| r.hanji.as_deref() == Some("我欲記起來")
                && r.canonical_tl == "guá beh kì--khí-lâi"),
            "{raw:?} must keep 我欲記起來: {rows:?}"
        );
        assert!(
            rows.iter()
                .all(|r| r.hanji.as_deref() != Some("我欲光起來")),
            "{raw:?} must reject 我欲光起來: {rows:?}"
        );
    }
    assert!(
        listed("ㄇ ㄒ")
            .iter()
            .any(|r| r.hanji.as_deref() == Some("毋是測試")),
        "`ㄇ ㄒ` must list §35 learned phrase m̄-sī"
    );
    for raw in ["ㄉㄅ", "ㄉ ㄅ", "ㄉ-ㄅ"] {
        let rows = listed(raw);
        for target in ["台北101", "台101北"] {
            assert!(
                rows.iter().any(|r| r.hanji.as_deref() == Some(target)),
                "{raw:?} must list number-token learned phrase {target}: {rows:?}"
            );
        }
    }
    for raw in ["ㄍ ㄎ ㄌ", "ㄍ--ㄎ ㄌ"] {
        assert!(
            listed(raw)
                .iter()
                .any(|r| r.hanji.as_deref() == Some("學記起來2")
                    && r.canonical_tl == "kì--khí-lâi 2"),
            "{raw:?} must list number-token learned phrase preserving `--`"
        );
    }

    // 3. Shared learning bucket `ㄍ ㄧ ㄅ` ↔ `ㄍㄧㆴ` (typed `ㄍㄧㄅ`).
    let kip_before = listed_typed("ㄍㄧㄅ");
    let before_hanji: Vec<&str> = kip_before
        .iter()
        .filter_map(|r| r.hanji.as_deref())
        .collect();
    let kau_before = before_hanji
        .iter()
        .position(|&h| h == "教育部")
        .expect("教育部 in unseparated `ㄍㄧㄅ`");
    assert!(
        kau_before > 0,
        "before pick, 教育部 sits behind readings: {before_hanji:?}"
    );

    let g_i_p = listed("ㄍ ㄧ ㄅ");
    let kau_row = g_i_p
        .iter()
        .find(|r| r.hanji.as_deref() == Some("教育部") && r.canonical_tl == "kàu-io̍k-pōo")
        .unwrap_or_else(|| panic!("教育部 in `ㄍ ㄧ ㄅ`: {g_i_p:?}"));
    pick_whole_buffer(kau_row);
    assert_eq!(counts(stores, "教育部", "kàu-io̍k-pōo"), Some((1, 1)));

    let kip_after = listed_typed("ㄍㄧㄅ");
    let after_hanji: Vec<&str> = kip_after
        .iter()
        .filter_map(|r| r.hanji.as_deref())
        .collect();
    assert_eq!(
        after_hanji.first().copied(),
        Some("教育部"),
        "pick via `ㄍ ㄧ ㄅ` must lift 教育部 on unseparated `ㄍㄧㄅ`: {after_hanji:?}"
    );
}
