//! The mobile ↻ key (`TpsCycle`): the glyph before the caret turns into the
//! next member of its ring, as typed, so an auto-corrected glyph can come back.

use composing::{requests, Engine, Intent};
use protos::engine::composing_request::Method;
use protos::engine::{ComposingResponse, TpsCycle, TpsCycleRing};

use crate::common::{config, effect_kinds, req};

fn rings(rings: &[&[&str]]) -> Vec<Vec<String>> {
    rings
        .iter()
        .map(|ring| ring.iter().map(|member| member.to_string()).collect())
        .collect()
}

fn type_keys(keys: &[&str]) -> Engine {
    let mut engine = Engine::new();
    for key in keys {
        engine.apply(
            Intent::TpsKey {
                key: key.to_string(),
            },
            &config("tps"),
        );
    }
    engine
}

fn cycle(engine: &mut Engine, ring_list: &[&[&str]]) -> ComposingResponse {
    engine.apply(
        Intent::TpsCycle {
            rings: rings(ring_list),
        },
        &config("tps"),
    )
}

fn raw(resp: &ComposingResponse) -> &str {
    &resp.preedit.as_ref().expect("preedit").raw_input
}

#[test]
fn cycle_turns_an_auto_corrected_coda_back() {
    // trace: ㄅ after the vowel ㄚ folds to the coda ㆴ (tps_input_adjust rule 2).
    // ↻ with ㄅ's ring [ㄅ, ㆴ]: no ring is led by ㆴ, the first holding it is
    // ㄅ's, ㆴ is its last member → wraps to ㄅ, written as typed.
    let mut engine = type_keys(&["ㄚ", "ㄅ"]);
    let resp = cycle(&mut engine, &[&["ㄅ", "ㆴ"]]);
    assert_eq!(raw(&resp), "ㄚㄅ");
    assert_eq!(
        effect_kinds(&resp.effect),
        vec!["UpdatePreedit", "RefreshCandidates"]
    );
}

#[test]
fn cycle_walks_the_ring_and_wraps() {
    // trace: ring [ㄅ, ㆠ, ㆴ] led by ㄅ: ㄅ → ㆠ → ㆴ → (last wraps) ㄅ.
    let mut engine = type_keys(&["ㄅ"]);
    let ring: &[&[&str]] = &[&["ㄅ", "ㆠ", "ㆴ"]];
    assert_eq!(raw(&cycle(&mut engine, ring)), "ㆠ");
    assert_eq!(raw(&cycle(&mut engine, ring)), "ㆴ");
    assert_eq!(raw(&cycle(&mut engine, ring)), "ㄅ");
}

#[test]
fn cycle_prefers_the_ring_led_by_the_glyph() {
    // trace: [ㆠ, 1] keeps only ㆠ (digit dropped) → one member, dropped. ㄆ
    // leads its own ring → ㆠ. ㆠ leads no kept ring; the first ring holding it
    // is ㄅ's → ㆴ (overlapping lists need not lead back to ㄆ).
    let ring_list: &[&[&str]] = &[&["ㆠ", "1"], &["ㄅ", "ㆠ", "ㆴ"], &["ㄆ", "ㆠ"]];
    let mut engine = type_keys(&["ㄆ"]);
    assert_eq!(raw(&cycle(&mut engine, ring_list)), "ㆠ");
    assert_eq!(raw(&cycle(&mut engine, ring_list)), "ㆴ");
}

#[test]
fn cycle_keeps_tone_marks_but_never_tone_eight() {
    // trace: [˪, ˇ] → ˪ becomes ˇ. [ˊ, ˙] keeps only ˊ (tone 8 never cycles)
    // → one member, dropped, so ˊ stays.
    let mut engine = type_keys(&["ㄚ", "˪"]);
    assert_eq!(raw(&cycle(&mut engine, &[&["˪", "ˇ"]])), "ㄚˇ");

    let mut engine = type_keys(&["ㄚ", "ˊ"]);
    let resp = cycle(&mut engine, &[&["ˊ", "˙"]]);
    assert!(resp.effect.is_empty(), "no ring holds ˊ");
    assert_eq!(raw(&resp), "ㄚˊ");
}

#[test]
fn cycle_matches_the_duplicate_inn_glyph_and_writes_the_ring_member() {
    // trace: ㆳ and ㆪ count as one: [ㆪ, ㆳ, 9] → [ㆪ], dropped. [ㄧ, ㆳ] keeps
    // both; the typed ㆪ matches ㆳ, its last member → ㄧ; ↻ again writes ㆳ as
    // the ring holds it.
    let mut engine = type_keys(&["ㆪ"]);
    assert!(cycle(&mut engine, &[&["ㆪ", "ㆳ", "9"]]).effect.is_empty());
    let ring: &[&[&str]] = &[&["ㄧ", "ㆳ"]];
    assert_eq!(raw(&cycle(&mut engine, ring)), "ㄧ");
    assert_eq!(raw(&cycle(&mut engine, ring)), "ㆳ");
}

#[test]
fn cycle_ignores_a_ring_whose_label_drops_out_as_leader() {
    // trace: the `，` key's list [ㄅ, ㆠ] keeps [ㄅ, ㆠ] but `，` (its label)
    // drops out, so it leads nothing; ㄅ's own ring [ㄅ, ㆴ] wins → ㆴ.
    let mut engine = type_keys(&["ㄅ"]);
    let ring_list: &[&[&str]] = &[&["，", "ㄅ", "ㆠ"], &["ㄅ", "ㆴ"]];
    assert_eq!(raw(&cycle(&mut engine, ring_list)), "ㆴ");
}

#[test]
fn cycle_replaces_across_byte_lengths() {
    // trace: ㄉ (3 bytes) → ˋ (2 bytes) → ㄉ; the raw stays well formed.
    let mut engine = type_keys(&["ㄉ"]);
    let ring: &[&[&str]] = &[&["ㄉ", "ˋ"]];
    assert_eq!(raw(&cycle(&mut engine, ring)), "ˋ");
    assert_eq!(raw(&cycle(&mut engine, ring)), "ㄉ");
}

#[test]
fn cycle_leaves_a_tone_eight_dot_after_a_stop_coda() {
    // trace: ㄚ ㄅ → ㄚㆴ (rule 2); ˙ after the coda is stored as U+0307
    // (rule 4), which no ring holds → no-op.
    let mut engine = type_keys(&["ㄚ", "ㄅ", "˙"]);
    let resp = cycle(&mut engine, &[&["ㄅ", "ㆴ"], &["˙", "ˊ"]]);
    assert!(resp.effect.is_empty());
    assert_eq!(raw(&resp), "ㄚㆴ\u{0307}");
}

#[test]
fn cycle_skips_multi_scalar_entries_and_symbols() {
    // trace: [ㄅ, ㄅㆴ, ，, ㆴ] keeps [ㄅ, ㆴ].
    let mut engine = type_keys(&["ㄅ"]);
    assert_eq!(
        raw(&cycle(&mut engine, &[&["ㄅ", "ㄅㆴ", "，", "ㆴ"]])),
        "ㆴ"
    );
}

#[test]
fn cycle_without_a_match_or_while_idle_changes_nothing() {
    let mut idle = Engine::new();
    let resp = cycle(&mut idle, &[&["ㄅ", "ㆴ"]]);
    assert!(resp.effect.is_empty());
    assert!(!resp.is_composing);

    let mut engine = type_keys(&["ㄉ"]);
    let resp = cycle(&mut engine, &[&["ㄅ", "ㆴ"]]);
    assert!(resp.effect.is_empty());
    assert_eq!(raw(&resp), "ㄉ");
}

#[test]
fn tps_cycle_decodes_from_the_wire() {
    let mut engine = type_keys(&["ㄅ"]);
    let method = Method::TpsCycle(TpsCycle {
        rings: vec![TpsCycleRing {
            members: vec!["ㄅ".into(), "ㆴ".into()],
        }],
    });
    let resp = requests::handle(&req(method), &mut engine, &config("tps")).unwrap();
    assert_eq!(raw(&resp), "ㆴ");
}
