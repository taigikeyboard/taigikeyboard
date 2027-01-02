//! §17 case 4 — TPS typed tone marks and spaces pin the candidate readings.
//!
//! Reported (2026-10-10 TPS real-text sim, Windows + Android): a span with
//! SOME syllables marked took the toneless key and nothing re-applied the
//! marks, so `ㄉㄞ˫ㄨㄢ` composed 台灣 `tâi-uân` (tone 5) over the typed
//! tone 7, and a mark or a space did not stop the §35 `ㄫ`→`ㄥ` reading from
//! pulling the next onset into the previous syllable — `ㄌㄧˋㄫㆤ˫` composed
//! 靈會 `lîng ē` instead of 你硬 `lí ngē`.
//!
//! After the fix every TPS candidate source checks the reading against the
//! typed closes: a mark's syllable must end there with that tone, an
//! interior space must be a syllable end of any tone, and the §41 trailing
//! space keeps tone 1/4.
//!
//! Fixture shape follows `tps_space_pinned_tone.rs` (hermetic
//! `LexiconHandle`, both `tps:` key families). Per the fixture-coverage rule
//! in `docs/contributing/known-pitfalls.md`, the strict-prefix production
//! syllables of the probed keys are present and asserted on: 有 `ū` (ㄨ)
//! under ㄨㄢ. The coda-steal shapes (`ㄌㄧˋㄫㆤ˫`, `ㄌㄧ`␣`ㄫㆤ`) need the
//! production syllable inventory to reproduce, so they live in
//! `walker_fixed_inputs_prod.rs`.

use crate::common::{
    build_dictionary_fst_tps, build_syllables_fst_tps, build_tkdb_v4, config,
    empty_association_bin, fetch_hanji_with_custom, install_lexicon, req, Row,
};
use crate::tps_hanji_conversion::row;
use composing::api::CaretDirection;
use composing::{requests, Engine, Intent};
use lexicon::CustomEntry;
use protos::engine::composing_request::Method;
use protos::engine::{ComposingResponse, TpsKey};
use test_support::{engine_install_lock, write_temp};

/// The wrong reading is always the more frequent one, so only the pin can
/// put the typed word first.
fn fixture_rows() -> Vec<Row> {
    vec![
        row("台灣", "tâi-uân", 2, 1000),
        row("大員", "tāi-uân", 2, 10),
        row("台", "tâi", 1, 500),
        row("大", "tāi", 1, 400),
        row("員", "uân", 1, 100),
        row("有", "ū", 1, 300),
        row("毋是", "m̄-sī", 2, 80),
        row("是", "sī", 1, 600),
    ]
}

fn install_fixture_tps() {
    let rows = fixture_rows();
    let dict_path = write_temp("dictionary-tps-typed.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst_tps(&rows);
    let association_path = write_temp("association-tps-typed.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst_tps(&rows);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

fn fetch_hanji(raw: &str) -> Vec<String> {
    fetch_hanji_with_custom(raw, "tps", Vec::new())
}

fn has(list: &[String], hanji: &str) -> bool {
    list.iter().any(|h| h == hanji)
}

// trace: `ㄉㄞ˫ㄨㄢ` → toneless key `tps:ㄉㄞㄨㄢ`, pin Marked(7) at 6.
// 台灣 tâi-uân: tai5 ✗; 大員 tāi-uân ✓; 台 tâi ✗ / 大 tāi ✓ on the
// one-syllable span; 有 ū is the ㄨ strict-prefix control (not a full span).
#[test]
fn partial_mark_keeps_the_typed_tone() {
    let _guard = engine_install_lock();
    install_fixture_tps();
    let list = fetch_hanji("ㄉㄞ˫ㄨㄢ");
    assert_eq!(list.first().map(String::as_str), Some("大員"), "{list:?}");
    assert!(!has(&list, "台灣"), "{list:?}");
    assert!(!has(&list, "台"), "{list:?}");
    assert!(has(&list, "大"), "{list:?}");
    assert!(!has(&list, "有"), "{list:?}");
}

// Control: the toneless buffer still surfaces every tone, frequency first.
#[test]
fn toneless_buffer_still_surfaces_every_tone() {
    let _guard = engine_install_lock();
    install_fixture_tps();
    let list = fetch_hanji("ㄉㄞㄨㄢ");
    assert_eq!(list.first().map(String::as_str), Some("台灣"), "{list:?}");
    assert!(has(&list, "大員"), "{list:?}");
}

// trace: whole-buffer custom merge aligns on the typed body: `ㄉㄞㄨㄢ`
// with Marked(7) at 6 keeps a custom 大員 tāi-uân, drops 台灣 tâi-uân.
#[test]
fn custom_entries_answer_to_the_typed_mark() {
    let _guard = engine_install_lock();
    install_fixture_tps();
    let custom = |roman: &str, hanji: &str| CustomEntry {
        roman: roman.to_owned(),
        hanji: Some(hanji.to_owned()),
    };
    let list = fetch_hanji_with_custom(
        "ㄉㄞ˫ㄨㄢ",
        "tps",
        vec![custom("tâi-uân", "臺灣"), custom("tāi-uân", "大灣")],
    );
    assert!(!has(&list, "臺灣"), "{list:?}");
    assert!(has(&list, "大灣"), "{list:?}");
}

// trace: partial-prefix extension of `ㄇ˫ㄒ` — §35 reaches `tps:ㆬㄒㄧ`
// 毋是 m̄-sī; the pin aligns on that MATCHED key (`ㆬ` ends at 3, tone 7),
// the typed body's literal `ㄇ` would reject it.
#[test]
fn partial_prefix_extension_aligns_on_the_substituted_key() {
    let _guard = engine_install_lock();
    install_fixture_tps();
    let list = fetch_hanji("ㄇ˫ㄒ");
    assert!(has(&list, "毋是"), "{list:?}");
}

/// Fixture for reverse partial-tone TPS phrases (leading syllable untoned,
/// final syllable marked). Includes wrong-tone finals and strict-prefix
/// single-syllable controls per `docs/contributing/known-pitfalls.md`:
/// - `之` (`tsi`) under `ㄐㄧㆵ` (`tsit`)
/// - `區` (`khu`) under `ㄎㄨㄧ` (`khui`)
fn install_leading_untoned_fixture() {
    let rows = vec![
        row("一下", "tsi̍t-ē", 2, 300),
        row("一", "tsi̍t", 1, 900),
        row("這", "tsit", 1, 200),
        row("之", "tsi", 1, 500),
        row("會", "ē", 1, 800),
        row("挨", "e", 1, 700),
        row("吐氣", "thóo-khuì", 2, 250),
        row("塗", "thôo", 1, 900),
        row("吐", "thóo", 1, 200),
        row("氣", "khuì", 1, 800),
        row("開", "khui", 1, 700),
        row("區", "khu", 1, 600),
        row("伊仔", "i-á", 2, 150),
        row("野", "iá", 1, 600),
        row("伊", "i", 1, 500),
        row("仔", "á", 1, 400),
    ];
    let dict_path = write_temp("dictionary-tps-leading-untoned.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst_tps(&rows);
    let association_path = write_temp(
        "association-tps-leading-untoned.bin",
        &empty_association_bin(),
    );
    let syllables_path = build_syllables_fst_tps(&rows);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

// trace: `ㄐㄧㆵㆤ˫` → fused group `ㄐㄧㆵㆤ` fails `is_valid_tps_syllable` →
// toneless key `tps:ㄐㄧㆵㆤ`, pin `Marked('7')` at 12. 一下 `tsi̍t-ē` wins
// slot 0; wrong-tone final 挨 `e` is dropped; strict-prefix 之 `tsi` is
// suppressed by §18 longest-match single `ㄐㄧㆵ`.
// `ㄊㆦㄎㄨㄧ˪` → toneless key `tps:ㄊㆦㄎㄨㄧ`, pin `Marked('3')` at 15.
// 吐氣 `thóo-khuì` wins slot 0; 開 `khui` and 區 `khu` are absent.
// `ㄐㄧㆵ ㆤ˫` → interior space is `Boundary` (any tone), so 一下 survives;
// `ㄐㄧㆵ ` alone is `SpaceClosed` (§41), keeping tone-4 這 and dropping tone-8 一.
#[test]
fn leading_untoned_syllable_with_marked_final_finds_phrase() {
    let _guard = engine_install_lock();
    install_leading_untoned_fixture();

    let tsit_e = fetch_hanji("ㄐㄧㆵㆤ˫");
    assert_eq!(
        tsit_e.first().map(String::as_str),
        Some("一下"),
        "{tsit_e:?}"
    );
    assert!(!has(&tsit_e, "挨"), "{tsit_e:?}");
    assert!(!has(&tsit_e, "之"), "{tsit_e:?}");

    let thoo_khui = fetch_hanji("ㄊㆦㄎㄨㄧ˪");
    assert_eq!(
        thoo_khui.first().map(String::as_str),
        Some("吐氣"),
        "{thoo_khui:?}"
    );
    assert!(!has(&thoo_khui, "開"), "{thoo_khui:?}");
    assert!(!has(&thoo_khui, "區"), "{thoo_khui:?}");

    // Hyphen-only `-` is a pure syllable boundary (any tone), so 一下 survives;
    // an interior space strictly pins tone 4, dropping 一下 (tone 8).
    let hyphen_phrase = fetch_hanji("ㄐㄧㆵ-ㆤ˫");
    assert_eq!(
        hyphen_phrase.first().map(String::as_str),
        Some("一下"),
        "{hyphen_phrase:?}"
    );

    let spaced_phrase = fetch_hanji("ㄐㄧㆵ ㆤ˫");
    assert!(
        !has(&spaced_phrase, "一下"),
        "interior space pins tone 4 and must drop 一下 (tone 8); got {spaced_phrase:?}"
    );

    let space_closed = fetch_hanji("ㄐㄧㆵ ");
    assert!(has(&space_closed, "這"), "{space_closed:?}");
    assert!(!has(&space_closed, "一"), "{space_closed:?}");
}

// trace: `ㄊㆦㄎㄨㄧ˪` keys toneless `tps:ㄊㆦㄎㄨㄧ` with `Marked('3')` at 15,
// so custom entry 吐氣詞 (`thóo-khuì`) matches while 吐開 (`thóo-khui`) is dropped.
#[test]
fn custom_entries_match_leading_untoned_with_marked_final() {
    let _guard = engine_install_lock();
    install_leading_untoned_fixture();
    let custom = |roman: &str, hanji: &str| CustomEntry {
        roman: roman.to_owned(),
        hanji: Some(hanji.to_owned()),
    };
    let list = fetch_hanji_with_custom(
        "ㄊㆦㄎㄨㄧ˪",
        "tps",
        vec![custom("thóo-khui", "吐開"), custom("thóo-khuì", "吐氣詞")],
    );
    assert!(has(&list, "吐氣詞"), "{list:?}");
    assert!(!has(&list, "吐開"), "{list:?}");
}

// trace: `ㄧㄚˋ` (no space) is one valid syllable `iá` → verbatim `tps:ㄧㄚˋ`
// keeps 野 (`iá`) at slot 0 (and also matches `i-á` because `i` tone 1 carries
// no mark in `tps_num`, so `tps_num("i-á") == "ㄧㄚˋ"`).
// `ㄧ ㄚˋ` (space barrier at byte 3) fails `span_is_fully_toned_tps` via
// `crosses_barrier` → toneless `tps:ㄧㄚ` with `[Boundary at 3, Marked('2') at 6]`
// → keeps 伊仔 (`i-á`) at slot 0 and rejects 1-syllable 野 (`iá`).
#[test]
fn interior_space_splits_vowel_cluster_from_single_syllable_reading() {
    let _guard = engine_install_lock();
    install_leading_untoned_fixture();

    let single = fetch_hanji("ㄧㄚˋ");
    assert_eq!(single.first().map(String::as_str), Some("野"), "{single:?}");

    let split = fetch_hanji("ㄧ ㄚˋ");
    assert_eq!(split.first().map(String::as_str), Some("伊仔"), "{split:?}");
    assert!(!has(&split, "野"), "{split:?}");
}

fn send_tps_key(engine: &mut Engine, key: &str) -> ComposingResponse {
    requests::handle(
        &req(Method::TpsKey(TpsKey { key: key.into() })),
        engine,
        &config("tps"),
    )
    .unwrap()
}

fn type_tps_keys(engine: &mut Engine, keys: &str) -> ComposingResponse {
    keys.chars()
        .map(|key| send_tps_key(engine, &key.to_string()))
        .last()
        .expect("at least one key")
}

fn raw_of(engine: &Engine) -> String {
    match engine.snapshot_state().phase {
        composing::Phase::Continuous { raw, .. } => raw,
        composing::Phase::Idle => String::new(),
    }
}

#[test]
fn consecutive_regular_tones_overwrite_and_same_tone_is_noop() {
    let _guard = engine_install_lock();
    install_fixture_tps();

    let mut engine = Engine::new();
    type_tps_keys(&mut engine, "ㄉㄞˊ");
    assert_eq!(raw_of(&engine), "ㄉㄞˊ");

    // Typing tone 7 right after tone 5 overwrites ˊ -> ˫.
    let resp = send_tps_key(&mut engine, "˫");
    assert!(!resp.effect.is_empty());
    assert_eq!(raw_of(&engine), "ㄉㄞ˫");

    // Repeating the same tone mark is a no-op (matching Telex).
    let repeat = send_tps_key(&mut engine, "˫");
    assert!(repeat.effect.is_empty());
    assert_eq!(raw_of(&engine), "ㄉㄞ˫");

    // Candidate lookup on the overwritten buffer filters to tone 7 (大), not tone 5 (台).
    let list = fetch_hanji(&raw_of(&engine));
    assert!(has(&list, "大"), "{list:?}");
    assert!(!has(&list, "台"), "{list:?}");

    // Tone 9 digit `9` overwrites a preceding tone mark or Space; repeating `9` is a no-op.
    let mut tone9 = Engine::new();
    type_tps_keys(&mut tone9, "ㄗㄤˋ9");
    assert_eq!(raw_of(&tone9), "ㄗㄤˆ");
    assert!(send_tps_key(&mut tone9, "9").effect.is_empty());

    let mut space_to_tone9 = Engine::new();
    type_tps_keys(&mut space_to_tone9, "ㄗㄤ 9");
    assert_eq!(raw_of(&space_to_tone9), "ㄗㄤˆ");
}

#[test]
fn consecutive_tone_1_4_8_and_regular_tones_overwrite_while_space_after_mark_stays_refused() {
    let _guard = engine_install_lock();
    install_leading_untoned_fixture();

    // Tone 1 (Space) -> tone 3 (˪) overwrites Space on open rime `ㄎㄨㄧ`.
    let mut open = Engine::new();
    type_tps_keys(&mut open, "ㄎㄨㄧ ");
    assert_eq!(raw_of(&open), "ㄎㄨㄧ ");
    assert!(send_tps_key(&mut open, " ").effect.is_empty());
    let tone1_list = fetch_hanji(&raw_of(&open));
    assert!(has(&tone1_list, "開"), "{tone1_list:?}");
    assert!(!has(&tone1_list, "氣"), "{tone1_list:?}");

    send_tps_key(&mut open, "˪");
    assert_eq!(raw_of(&open), "ㄎㄨㄧ˪");
    let tone3_list = fetch_hanji(&raw_of(&open));
    assert!(has(&tone3_list, "氣"), "{tone3_list:?}");
    assert!(!has(&tone3_list, "開"), "{tone3_list:?}");

    // Space after an already-marked syllable stays refused (opens candidate window / commits).
    assert!(send_tps_key(&mut open, " ").effect.is_empty());
    assert_eq!(raw_of(&open), "ㄎㄨㄧ˪");

    // Tone 4 (Space after stop coda) -> tone 8 (˙ -> U+0307) <-> tone 2 (ˋ) on `ㄐㄧㆵ`.
    let mut checked = Engine::new();
    type_tps_keys(&mut checked, "ㄐㄧㄉ ");
    assert_eq!(raw_of(&checked), "ㄐㄧㆵ ");
    let tone4_list = fetch_hanji(&raw_of(&checked));
    assert!(has(&tone4_list, "這"), "{tone4_list:?}");
    assert!(!has(&tone4_list, "一"), "{tone4_list:?}");

    // Tone 4 -> tone 8: Space removed and Rule 6 turns ˙ into combining U+0307.
    send_tps_key(&mut checked, "˙");
    assert_eq!(raw_of(&checked), "ㄐㄧㆵ\u{0307}");
    let tone8_list = fetch_hanji(&raw_of(&checked));
    assert!(has(&tone8_list, "一"), "{tone8_list:?}");
    assert!(!has(&tone8_list, "這"), "{tone8_list:?}");

    // Repeating tone 8 (`˙` after combining `\u{0307}`) is a no-op.
    assert!(send_tps_key(&mut checked, "˙").effect.is_empty());
    assert_eq!(raw_of(&checked), "ㄐㄧㆵ\u{0307}");

    // Space after tone 8 stays refused.
    assert!(send_tps_key(&mut checked, " ").effect.is_empty());
    assert_eq!(raw_of(&checked), "ㄐㄧㆵ\u{0307}");

    // Tone 8 -> regular tone 2 -> tone 8.
    send_tps_key(&mut checked, "ˋ");
    assert_eq!(raw_of(&checked), "ㄐㄧㆵˋ");
    send_tps_key(&mut checked, "˙");
    assert_eq!(raw_of(&checked), "ㄐㄧㆵ\u{0307}");

    // Syllabic nasal: Space overwritten by tone mark still triggers Rule 4-4 (ㄇ -> ㆬ).
    let mut nasal = Engine::new();
    type_tps_keys(&mut nasal, "ㄇ ˫");
    assert_eq!(raw_of(&nasal), "ㆬ˫");
}

#[test]
fn leading_tone_marks_at_buffer_start_do_not_overwrite() {
    // Prefix consisting solely of tone marks keeps appending without overwrite.
    let mut engine = Engine::new();
    type_tps_keys(&mut engine, "ˋˊ˫˙ˋ");
    assert_eq!(raw_of(&engine), "ˋˊ˫˙ˋ");

    // Space after leading-only tone marks stays refused (never becomes a leading space).
    assert!(send_tps_key(&mut engine, " ").effect.is_empty());
    assert_eq!(raw_of(&engine), "ˋˊ˫˙ˋ");

    // Once a syllable body follows, consecutive tones on that syllable DO overwrite.
    let mut mixed = Engine::new();
    type_tps_keys(&mut mixed, "ˋㄍㄚˋˊ");
    assert_eq!(raw_of(&mixed), "ˋㄍㄚˊ");
    assert!(send_tps_key(&mut mixed, " ").effect.is_empty());
    assert_eq!(raw_of(&mixed), "ˋㄍㄚˊ");

    // Mid-buffer caret: editing after a syllable's tone overwrites only before the caret.
    let mut mid = Engine::new();
    type_tps_keys(&mut mid, "ㄍㄚˋㄅㄚ");
    for _ in 0..2 {
        mid.apply(
            Intent::MoveCaret {
                direction: Some(CaretDirection::Left),
            },
            &config("tps"),
        );
    }
    send_tps_key(&mut mid, "ˊ");
    assert_eq!(raw_of(&mid), "ㄍㄚˊㄅㄚ");
    assert!(send_tps_key(&mut mid, " ").effect.is_empty());
    assert_eq!(raw_of(&mid), "ㄍㄚˊㄅㄚ");
}
