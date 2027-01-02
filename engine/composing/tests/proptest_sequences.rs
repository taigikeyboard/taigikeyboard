//! Property tests for append/delete/replace sequences. Per plan §7.3.
//!
//! Random Intent sequences must preserve:
//! - `Idle ⟹ raw_input == ""`
//! - `is_composing` matches phase on every response
//! - the caret is a char boundary of the pending tail and its display
//!   projection never exceeds the display
//!
//! Coverage target: 256 sequences × len 1-12.

use composing::api::{CaretDirection, Phase};
use composing::{Engine, Intent};
use proptest::prelude::*;
use protos::engine::effect::Kind;
use protos::engine::AppConfig;

use crate::common::{config, config_tl};

/// TL, or POJ with both double-tap folds on — the display then drops and
/// folds characters, which is what the caret projection has to survive.
fn arb_config() -> impl Strategy<Value = AppConfig> {
    prop_oneof![
        Just(config_tl()),
        Just(AppConfig {
            oo_doubletap_enabled: true,
            nn_doubletap_enabled: true,
            ..config("poj")
        }),
    ]
}

/// Letters, tone digits, a multi-byte glyph and the POJ dot — so the caret
/// crosses folds, marks and char boundaries wider than one byte.
fn arb_char() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<u8>().prop_map(|b| ((b % 26 + b'a') as char).to_string()),
        (1u8..=9).prop_map(|d| d.to_string()),
        Just("\u{3109}".to_string()),
        Just("\u{358}".to_string()),
    ]
}

/// [`arb_char`] or the empty string — the edge a composition must never
/// rest on (a Continuous phase is non-empty in `raw` or `nailed`).
fn arb_text() -> impl Strategy<Value = String> {
    prop_oneof![4 => arb_char(), 1 => Just(String::new())]
}

fn arb_intent() -> impl Strategy<Value = Intent> {
    prop_oneof![
        arb_text().prop_map(|ch| Intent::Append { ch }),
        arb_text().prop_map(|text| Intent::Start { text }),
        Just(Intent::AppendHyphen),
        Just(Intent::DeleteBackward),
        Just(Intent::MoveCaret {
            direction: Some(CaretDirection::Left)
        }),
        Just(Intent::MoveCaret {
            direction: Some(CaretDirection::Right)
        }),
        Just(Intent::MoveCaret {
            direction: Some(CaretDirection::Start)
        }),
        Just(Intent::MoveCaret {
            direction: Some(CaretDirection::End)
        }),
        any::<u8>().prop_map(|b| Intent::TelexKey {
            key: ["v", "y", "d", "z", "q", "x", "w"][usize::from(b % 7)].to_string(),
        }),
        any::<u8>().prop_map(|b| Intent::TpsKey {
            key: ["ㄍ", "ㄚ", "ㄉ", "ㄧ", "ㄗ", "ˋ", " "][usize::from(b % 7)].to_string(),
        }),
        any::<u8>().prop_map(|b| Intent::TpsCycle {
            rings: [
                vec![vec!["ㄉ", "ㆵ", "ˋ"], vec!["ㄧ", "ㆪ"]],
                vec![vec!["ˋ", "ˊ", "", " "]],
                vec![vec![""], vec![" ", "-"]],
                vec![],
            ][usize::from(b % 4)]
            .iter()
            .map(|ring| ring.iter().map(|m| m.to_string()).collect())
            .collect(),
        }),
        any::<bool>().prop_map(|include_inn_variant| Intent::TpsManualConvert {
            include_inn_variant,
        }),
        (arb_text(), any::<bool>())
            .prop_map(|(suffix, remove)| Intent::EditBoundaryBeforeSuffix { suffix, remove }),
        Just(Intent::CommitRaw),
        Just(Intent::Reset),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 256,
        ..ProptestConfig::default()
    })]

    #[test]
    fn random_sequences_preserve_phase_invariants(
        intents in proptest::collection::vec(arb_intent(), 1..=12),
        cfg in arb_config(),
    ) {
        let mut engine = Engine::new();
        for intent in intents {
            let resp = engine.apply(intent, &cfg);
            // Idle ⟹ empty raw
            if !resp.is_composing {
                let raw = resp.preedit.as_ref().map(|p| p.raw_input.as_str()).unwrap_or("");
                prop_assert_eq!(raw, "");
            }
            let preedit = resp.preedit.clone().unwrap_or_default();
            let display_utf16 = preedit.display_text.encode_utf16().count();
            prop_assert!(preedit.caret_utf16 as usize <= display_utf16);
            // Every UpdatePreedit in the response shows the same caret the
            // preedit reports.
            for effect in &resp.effect {
                if let Some(Kind::UpdatePreedit(update)) = &effect.kind {
                    prop_assert_eq!(update.caret_utf16, preedit.caret_utf16);
                    prop_assert_eq!(&update.display, &preedit.display_text);
                }
            }
            match engine.snapshot_state().phase {
                Phase::Idle => {
                    prop_assert_eq!(preedit.caret_utf16, 0);
                    prop_assert_eq!(preedit.raw_caret, 0);
                }
                Phase::Continuous {
                    raw, caret, nailed, ..
                } => {
                    prop_assert!(!raw.is_empty() || !nailed.is_empty());
                    prop_assert!(resp.is_composing);
                    prop_assert!(caret <= raw.len());
                    prop_assert!(raw.is_char_boundary(caret));
                    prop_assert_eq!(preedit.raw_input, raw);
                    prop_assert_eq!(preedit.raw_caret, caret as u32);
                }
            }
        }
    }

    #[test]
    fn snapshot_idempotent(
        intents in proptest::collection::vec(arb_intent(), 1..=10)
    ) {
        let cfg = config_tl();
        let mut engine = Engine::new();
        for intent in intents {
            let _ = engine.apply(intent, &cfg);
        }
        let snap_a = engine.snapshot(&cfg);
        let snap_b = engine.snapshot(&cfg);
        prop_assert_eq!(snap_a.is_composing, snap_b.is_composing);
        prop_assert_eq!(
            snap_a.preedit.unwrap().raw_input,
            snap_b.preedit.unwrap().raw_input
        );
    }
}
