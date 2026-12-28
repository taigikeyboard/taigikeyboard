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
    build_dictionary_fst_tps, build_syllables_fst_tps, build_tkdb_v4, empty_association_bin,
    fetch_hanji_with_custom, install_lexicon, Row,
};
use crate::tps_hanji_conversion::row;
use lexicon::CustomEntry;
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
