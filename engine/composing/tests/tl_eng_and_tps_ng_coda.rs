//! Production-lexicon integration tests for:
//! 1. TL `eng` [ɛŋ] validity in TL mode (without folding to `ing` or affecting POJ).
//! 2. TPS oral-vowel + legacy `ㆭ` matching `ㄥ` during typing/lookup (even with
//!    `tps_auto_correct_disabled = true`).
//! 3. `ㆤ` before the `ㄫ` key also reading as `eng` (§35, maintainer 2026-12-23).

use composing::syllabifier::tl::valid_span_endings;
use composing::{Engine, Intent};
use lexicon::SyllableInventory;
use phonetics::InputMode;
use protos::engine::CandidateMessage;
use test_support::production_artifact;

use crate::common::{
    config, config_converting, converted_words, fetch_at_pos_response, production_lexicon_ready,
    Fetch,
};

fn fetched_hanji(mode: &str, raw: &str) -> Vec<String> {
    let cfg = config(mode);
    fetch_at_pos_response(&cfg, raw, Fetch::default())
        .continuous
        .map(|c| {
            c.candidates
                .into_iter()
                .filter_map(|cand| cand.hanji)
                .collect()
        })
        .unwrap_or_default()
}

fn tps_candidates(raw: &str, auto_correct_disabled: bool) -> Vec<CandidateMessage> {
    let mut cfg = config("tps");
    cfg.tps_auto_correct_disabled = auto_correct_disabled;
    fetch_at_pos_response(&cfg, raw, Fetch::default())
        .continuous
        .map(|continuous| continuous.candidates)
        .unwrap_or_default()
}

#[test]
fn tl_mode_accepts_eng_as_valid_syllable_and_fetches_tl_eng_words() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    let inv = SyllableInventory::open(&production_artifact("syllables.fst"))
        .expect("open production syllables.fst");
    assert!(inv.contains_in(InputMode::Tl, "eng"));
    assert!(inv.contains_in(InputMode::Tl, "eng2"));
    assert!(inv.contains_in(InputMode::Tl, "teng"));
    assert!(inv.contains_in(InputMode::Tl, "teng2"));
    assert!(
        valid_span_endings("eng2tseng7", 0, &inv, InputMode::Tl, 8).contains(&10),
        "expected full-span ending 10 for TL eng2tseng7"
    );
    assert!(
        valid_span_endings("teng2", 0, &inv, InputMode::Tl, 8).contains(&5),
        "expected full-span ending 5 for TL teng2"
    );

    // TL `eng2tseng7` resolves to 永靖 (`éng-tsēng`).
    let hanji = fetched_hanji("tl", "eng2tseng7");
    assert!(
        hanji.iter().any(|h| h == "永靖"),
        "expected 永靖 in TL eng2tseng7 candidates, got: {hanji:?}"
    );

    // TL `teng2` must stay TL `téng`, not fold to POJ `téng` (`tíng`, 頂).
    let teng2_hanji = fetched_hanji("tl", "teng2");
    assert!(
        !teng2_hanji.iter().any(|h| h == "頂"),
        "TL `teng2` must not fold to `ting2` (頂); got: {teng2_hanji:?}"
    );
}

#[test]
fn poj_mode_eng_is_unaffected_and_maps_to_tl_ing() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    let teng2 = fetched_hanji("poj", "teng2");
    assert!(
        teng2.iter().any(|h| h == "頂"),
        "POJ `teng2` must still surface 頂 (`tíng` / `téng`); got: {teng2:?}"
    );

    let cheng5 = fetched_hanji("poj", "cheng5");
    assert!(
        cheng5.iter().any(|h| h == "情"),
        "POJ `cheng5` must still surface 情 (`tsîng` / `chêng`); got: {cheng5:?}"
    );
}

#[test]
fn tps_oral_vowel_legacy_ng_fetches_and_converts_like_eng_coda() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    for (legacy, canonical, expected_hanji) in [
        ("ㄒㄧㆭ", "ㄒㄧㄥ", "生"),
        ("ㄉㄧㆭˋ", "ㄉㄧㄥˋ", "頂"),
        ("ㄝㆭˋㄗㄝㆭ˫", "ㄝㄥˋㄗㄝㄥ˫", "永靖"),
    ] {
        let got = tps_candidates(legacy, true);
        let want = tps_candidates(canonical, true);
        assert_eq!(got, want, "{legacy:?} vs {canonical:?}");
        assert!(
            got.iter()
                .filter_map(|c| c.hanji.as_deref())
                .any(|h| h == expected_hanji),
            "expected {expected_hanji:?} in {legacy:?}"
        );
    }

    let mut cfg = config_converting("tps");
    cfg.tps_auto_correct_disabled = true;
    let convert = |raw: &str| {
        let mut engine = Engine::new();
        engine.apply(Intent::Start { text: raw.into() }, &cfg);
        converted_words(&engine)
    };
    assert_eq!(convert("ㄝㆭˋㄗㄝㆭ˫"), vec![((0, 19), "永靖".to_string())]);
    assert_eq!(convert("ㄝㆭˋㄗㄝㆭ˫"), convert("ㄝㄥˋㄗㄝㄥ˫"));
}

#[test]
fn e_before_the_ng_key_finds_eng_words_and_keeps_the_two_syllable_reading() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let lists = |raw: &str, hanji: &str| {
        tps_candidates(raw, true)
            .iter()
            .any(|c| c.hanji.as_deref() == Some(hanji))
    };

    // trace: 永靖 `éng-tsēng` is filed as ㄝㄥˋㄗㄝㄥ˫.
    for raw in [
        "ㆤㄥˋㄗㆤㄥ˫",
        "ㆤㆭˋㄗㆤㆭ˫",
        "ㄝㄥˋㄗㄝㄥ˫",
        "ㆤㄥㄗㆤㄥ",
        "ㆤㆭㄗㆤㆭ",
    ] {
        assert!(lists(raw, "永靖"), "{raw}");
    }
    // The other tone is another word, and a closed `ㆤ` is its own syllable.
    assert!(!lists("ㆤㄥˊㄗㆤㄥ˫", "永靖"));
    assert!(!lists("ㆤ ㆭㄗㆤㆭ", "永靖"));

    // No one-syllable `eng` word exists, so the pair read as `eng` must not
    // hide the syllable typed first: 的 `ê`, 火 `hé`, and 第五 `tē-gōo` whose
    // second syllable opens with ㄫ (`ngóo`) while it is being typed.
    assert!(lists("ㆤˊㆭˊ", "的"));
    assert!(lists("ㆤㆭˊ", "的"));
    assert!(lists("ㄏㆤㄥ", "火"));
    assert!(lists("ㄏㆤㆭ", "火"));
    // Nor may it bring back a prefix the longest syllable hides (§18): kue 過
    // hides ku 久, which `ku|eng` would otherwise straddle.
    assert!(lists("ㄍㄨㆤㄥ", "過"));
    assert!(!lists("ㄍㄨㆤㄥ", "久"));
}
