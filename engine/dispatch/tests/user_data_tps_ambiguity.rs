//! §35 for the user's own words: one TPS key is an initial and a final
//! (`ㄉ` / `ㆵ`), the keystroke auto-correct writes one of them, and a custom
//! word or a learned phrase is found under either — as a dictionary word is.
//! Typed through `TpsKey` and read back through the stores. Its own process:
//! the user-data handle is process-wide.
#![cfg(feature = "user-data")]

mod common;

use common::{composing, open_user_data, production_lexicon_ready};

use protos::engine::{
    composing_request::Method, AppConfig, CandidateMessage, FetchAtPos, HanjiConversion, Reset,
    Start, TpsKey,
};
use userdata::{CustomDictionaryRow, JournalMode, UserDataPaths, UserDataStores};

const GENERATION: u64 = 3;

/// The list fetched after typing `keys`, one `TpsKey` each.
fn listed(keys: &str) -> Vec<CandidateMessage> {
    let config = AppConfig {
        input_mode: "tps".to_owned(),
        is_hanji_first: true,
        ..AppConfig::default()
    };
    let send = |method| composing(config.clone(), GENERATION, method, None);
    send(Method::Reset(Reset {}));
    for key in keys.chars() {
        send(Method::TpsKey(TpsKey {
            key: key.to_string(),
        }));
    }
    send(Method::FetchAtPos(FetchAtPos {
        now_ms: 1_800_000_000_000,
        ..FetchAtPos::default()
    }))
    .continuous
    .expect("candidates")
    .candidates
}

fn lists(keys: &str, hanji: &str) -> bool {
    listed(keys)
        .iter()
        .any(|candidate| candidate.hanji.as_deref() == Some(hanji))
}

// One test: the user-data handle opens once per process.
#[test]
fn a_user_word_is_found_under_either_reading_of_a_tps_key() {
    if !production_lexicon_ready() {
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    let stores = UserDataStores::at(
        UserDataPaths::in_directory(directory.path()),
        JournalMode::Delete,
    );
    stores.open_blocking();
    let words = [
        ("kau-tài", "自訂交代", "學著交代", "ㄍㄠㄉㄞ"),
        ("ku-môo", "自訂龜毛", "學著龜毛", "ㄍㄨㄇㆦ"),
        ("huann-hí", "自訂歡喜", "學著歡喜", "ㄏㄨㆩㄏㄧ"),
        ("khó-kǹg", "自訂考卷", "學著考卷", "ㄎㄛㄍㄫ"),
        // trace: TL eng is ㄝㄥ; ㆤ + the ㄫ key also reads as it.
        ("éng-tsēng", "自訂永靖", "學著永靖", "ㆤㄫㄗㆤㄫ"),
    ];
    for (reading, custom, learned, _) in words {
        stores
            .custom_dictionary
            .upsert(&CustomDictionaryRow::new(reading, custom))
            .unwrap();
        stores.learned_phrases.learn_phrase(learned, reading);
    }
    stores
        .custom_dictionary
        .upsert(&CustomDictionaryRow::new("ka-tâi", "自訂家台"))
        .unwrap();
    stores
        .custom_dictionary
        .upsert(&CustomDictionaryRow::new("tiān-náu", "自訂電腦"))
        .unwrap();
    stores.learned_phrases.learn_phrase("學著電腦", "tiān-náu");
    stores
        .custom_dictionary
        .upsert(&CustomDictionaryRow::new("kor-tâi", "自訂戈台"))
        .unwrap();
    // Flush the queued learns before the engine opens the same files.
    assert_eq!(
        stores.learned_phrases.all_rows().unwrap().len(),
        words.len() + 1
    );
    drop(stores);
    open_user_data(directory.path());

    let mut missing = Vec::new();
    let mut expect = |keys: &str, hanji: &str, is_listed: bool| {
        if lists(keys, hanji) != is_listed {
            missing.push(format!("{keys:?} {hanji} expected listed={is_listed}"));
        }
    };
    for (_, custom, learned, keys) in words {
        expect(keys, custom, true);
        expect(keys, learned, true);
    }
    for word in ["自訂交代", "學著交代"] {
        // An explicit syllable boundary, and the word's own tone.
        expect("ㄍㄠ ㄉㄞ", word, true);
        expect("ㄍㄠㄉㄞ˪", word, true);
        // Another tone is another word.
        expect("ㄍㄠㄉㄞˋ", word, false);
    }
    for word in ["自訂永靖", "學著永靖"] {
        expect("ㄝㄫㄗㄝㄫ", word, true);
        expect("ㆤㄫˋㄗㆤㄫ˫", word, true);
        // The POJ reading of the same letters (`éng` = TL `íng`).
        expect("ㄧㄫㄗㄧㄫ", word, true);
        expect("ㆤㄫˊㄗㆤㄫ˫", word, false);
    }
    // A custom word still being typed into its last syllable.
    expect("ㄏㄨㆩㄏ", "自訂歡喜", true);
    // trace: `ㄍㄚㄉ` folds to `ㄍㄚㆵ`; unclosed, the key may still open tâi …
    expect("ㄍㄚㄉ", "自訂家台", true);
    // … but Space closes the syllable, so it is the coda of kat only.
    expect("ㄍㄚㄉ ", "自訂家台", false);

    // The sentence walk meets the word on an inner edge.
    for (keys, word) in [
        ("ㆣㄨㄚˋㄍㄠㄉㄞ", "交代"),
        ("ㆣㄨㄚˋㄎㄛㄍㄫ", "考卷"),
        ("ㆣㄨㄚˋㄝㄫㄗㄝㄫ", "永靖"),
        ("ㆣㄨㄚˋㆤㄫㄗㆤㄫ", "永靖"),
    ] {
        let rows = listed(keys);
        if !rows.iter().any(|candidate| {
            candidate.hanji.as_deref().is_some_and(|hanji| {
                hanji.ends_with(&format!("自訂{word}")) || hanji.ends_with(&format!("學著{word}"))
            })
        }) {
            missing.push(format!(
                "{keys:?} sentence {:?}",
                rows.first().map(|c| &c.hanji)
            ));
        }
    }

    // trace: kor is ㄍㄜ, also filed as ㄍㄛ; typed `ㄍㄛㄉㄞ` folds to `ㄍㄛㆵㄞ`.
    if !lists("ㄍㄛㄉㄞ", "自訂戈台") {
        missing.push("ㄍㄛㄉㄞ: the ㄛ spelling with a folded ㄉ".to_owned());
    }
    // The desktop Hanji conversion walks the same edges.
    let converting = AppConfig {
        input_mode: "tps".to_owned(),
        hanji_conversion: Some(HanjiConversion {}),
        ..AppConfig::default()
    };
    let send = |method| composing(converting.clone(), GENERATION + 1, method, None);
    send(Method::Reset(Reset {}));
    let shown = send(Method::Start(Start {
        text: "ㄎㄛㆻㆭ˪".to_owned(),
    }))
    .preedit
    .unwrap_or_default()
    .display_text;
    if !["自訂考卷", "學著考卷"].contains(&shown.as_str()) {
        missing.push(format!("conversion shows {shown:?}"));
    }

    // Abbreviations: the auto-correct writes the second initial as a final
    // (`ㄉㄋ` → `ㄉㄣ`), for a dictionary word and a user's own alike.
    for (keys, hanji) in [
        ("ㄉㄋ", "電腦"),
        ("ㄉㄋ", "自訂電腦"),
        ("ㄉㄋ", "學著電腦"),
        ("ㄍㄇ", "公媽"),
        ("ㄍㄇ", "自訂龜毛"),
        ("ㄍㄇ", "學著龜毛"),
        ("ㄙㄇ", "性命"),
    ] {
        if !lists(keys, hanji) {
            missing.push(format!("{keys:?} abbreviation {hanji}"));
        }
    }
    // `ㄍㄫ` is kng typed in full, and only then an abbreviation (`ka-nge`).
    let kng = listed("ㄍㄫ");
    if kng.first().and_then(|c| c.hanji.as_deref()) != Some("光") {
        missing.push(format!("ㄍㄫ leads with {:?}", kng.first()));
    }
    assert!(missing.is_empty(), "{missing:#?}");
}
