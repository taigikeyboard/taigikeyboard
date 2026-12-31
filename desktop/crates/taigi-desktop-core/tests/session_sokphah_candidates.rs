//! Real-lexicon Sok-phah candidate window interaction tests: secret `;` / `'` / `/`
//! quick-picks while focused (number mode), focus persistence across partial-syllable
//! nails, unfocus triggers, and OOV-tail focus reset.
//!
//! Kept in its own test binary because `session_sokphah.rs` runs without a lexicon.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use taigi_desktop_core::composing::{ContextToken, SystemClock};
use taigi_desktop_core::keys::{KeyEventSnapshot, KeyModifiers, NavigationKey};
use taigi_desktop_core::platform::DesktopPlatform;
use taigi_desktop_core::runtime::{DesktopRuntime, RuntimeParts};
use taigi_desktop_core::session::{
    end_session, is_composing, process_key, Emit, EngineState, KeyReply, LookupTableContent,
};
use taigi_desktop_core::settings::{keys, SettingsDocument, StaticSettingsProvider};

const TOKEN: ContextToken = ContextToken(1);
const PASSIVE_LABELS: [&str; 9] = ["", ";", "'", "/", "", "", "", "", ""];
const FOCUSED_LABELS: [&str; 9] = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];

static ENGINE: Mutex<()> = Mutex::new(());

struct Fixture {
    runtime: DesktopRuntime,
    state: EngineState,
    _turn: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        let turn = ENGINE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut settings = SettingsDocument::default();
        settings.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
        let runtime = DesktopRuntime::new(RuntimeParts {
            settings: Arc::new(StaticSettingsProvider::new(settings)),
            settings_store: None,
            data_directory: None,
            dictionaries: Box::new(|| {
                Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../assets/dictionaries"))
            }),
            dictionary_version: 1,
            system_locale: Box::new(|| "en-US".to_owned()),
            platform: DesktopPlatform::Linux,
            clock: Arc::new(SystemClock),
            sh_preedit_syllable_spaces: false,
        });
        Self {
            runtime,
            state: EngineState::default(),
            _turn: turn,
        }
    }

    fn key(&mut self, snapshot: &KeyEventSnapshot) -> KeyReply {
        process_key(&self.runtime, TOKEN, &mut self.state, snapshot)
    }

    fn type_text(&mut self, text: &str) -> KeyReply {
        let mut last = None;
        for ch in text.chars() {
            let s = ch.to_string();
            let reply = self.key(&KeyEventSnapshot::text(&s, KeyModifiers::NONE));
            assert!(reply.handled, "expected {s:?} to be handled");
            last = Some(reply);
        }
        last.expect("non-empty text")
    }

    fn focus_and_nail_tai(&mut self) -> KeyReply {
        let typed = self.type_text("tj5wzn5gi2");
        let passive = last_table(&typed).expect("lookup table for tj5wzn5gi2");
        assert_eq!(passive.labels, PASSIVE_LABELS);
        let tai_index = passive
            .cells
            .iter()
            .position(|cell| cell.text == "台")
            .expect("expected single-syllable 台 candidate for tj5wzn5gi2");

        let mut reply = self.key(&down_arrow());
        let mut table = last_table(&reply).expect("focused lookup table");
        assert!(self.state.is_candidate_list_focused);
        assert_eq!(table.labels, FOCUSED_LABELS);

        let cell_count = table.cells.len();
        for _ in 0..cell_count {
            let cursor = table.cursor as usize;
            if cursor == tai_index {
                break;
            }
            let step = if cursor < tai_index {
                tab()
            } else {
                shift_tab()
            };
            reply = self.key(&step);
            table = last_table(&reply).expect("lookup table after navigation");
        }
        assert_eq!(table.cursor as usize, tai_index);
        let nailed = self.key(&enter());
        assert!(is_composing(&self.runtime, TOKEN));
        let preedit = last_preedit(&nailed).expect("preedit after nail");
        assert_eq!(preedit, "台wzn5gi2");
        assert!(self.state.is_candidate_list_focused);
        let nailed_table = last_table(&nailed).expect("lookup table after nail");
        assert_eq!(nailed_table.labels, FOCUSED_LABELS);
        nailed
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        end_session(&self.runtime, TOKEN, &mut self.state);
    }
}

fn down_arrow() -> KeyEventSnapshot {
    KeyEventSnapshot {
        navigation_key: Some(NavigationKey::DownArrow),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    }
}

fn left_arrow_ctrl() -> KeyEventSnapshot {
    KeyEventSnapshot {
        navigation_key: Some(NavigationKey::LeftArrow),
        modifiers: KeyModifiers::CONTROL,
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    }
}

fn tab() -> KeyEventSnapshot {
    KeyEventSnapshot {
        characters: Some("\t".into()),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    }
}

fn shift_tab() -> KeyEventSnapshot {
    KeyEventSnapshot {
        characters: Some("\t".into()),
        modifiers: KeyModifiers::SHIFT,
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    }
}

fn enter() -> KeyEventSnapshot {
    KeyEventSnapshot {
        characters: Some("\r".into()),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    }
}

fn escape() -> KeyEventSnapshot {
    KeyEventSnapshot {
        characters: Some("\u{1B}".into()),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    }
}

fn backspace() -> KeyEventSnapshot {
    KeyEventSnapshot {
        characters: Some("\u{8}".into()),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    }
}

fn last_table(reply: &KeyReply) -> Option<&LookupTableContent> {
    reply.emits.iter().rev().find_map(|emit| match emit {
        Emit::LookupTable(table) => Some(table),
        _ => None,
    })
}

fn last_preedit(reply: &KeyReply) -> Option<&str> {
    reply.emits.iter().rev().find_map(|emit| match emit {
        Emit::Preedit { text, .. } => Some(text.as_str()),
        _ => None,
    })
}

fn last_commit(reply: &KeyReply) -> Option<&str> {
    reply.emits.iter().rev().find_map(|emit| match emit {
        Emit::Commit(text) => Some(text.as_str()),
        _ => None,
    })
}

#[test]
fn focused_mode_secretly_accepts_symbol_quick_picks_and_keeps_shifted_punctuation() {
    let mut fixture = Fixture::new();
    let typed = fixture.type_text("tj5");
    let table = last_table(&typed).expect("lookup table for tj5");
    assert!(table.cells.len() >= 4, "expected at least 4 candidates");
    let picks = [
        (";", table.cells[1].text.clone()),
        ("'", table.cells[2].text.clone()),
        ("/", table.cells[3].text.clone()),
    ];
    let second = picks[0].1.clone();
    end_session(&fixture.runtime, TOKEN, &mut fixture.state);

    for (key, expected) in picks {
        fixture.type_text("tj5");
        let focused = fixture.key(&down_arrow());
        assert!(fixture.state.is_candidate_list_focused);
        assert_eq!(
            last_table(&focused).expect("focused table").labels,
            FOCUSED_LABELS
        );
        let reply = fixture.key(&KeyEventSnapshot::text(key, KeyModifiers::NONE));
        assert!(reply.handled);
        assert_eq!(last_commit(&reply), Some(expected.as_str()));
        assert!(!is_composing(&fixture.runtime, TOKEN));
        assert!(!fixture.state.is_candidate_list_focused);
    }

    // Shift+; (`:`) in focused mode still commits the highlighted candidate (moved to
    // index 1 by DownArrow in vertical layout) + full-width colon.
    fixture.type_text("tj5");
    fixture.key(&down_arrow());
    let shift_semicolon =
        KeyEventSnapshot::chord(Some(":"), ";", KeyModifiers::SHIFT).with_key_code(0xBA);
    let reply = fixture.key(&shift_semicolon);
    assert!(reply.handled);
    let expected_colon = format!("{second}：");
    assert_eq!(last_commit(&reply), Some(expected_colon.as_str()));
    assert!(!is_composing(&fixture.runtime, TOKEN));
}

#[test]
fn partial_pick_keeps_number_mode_allows_secret_quick_pick_and_resets_when_idle() {
    let mut fixture = Fixture::new();
    let nailed = fixture.focus_and_nail_tai();
    let nailed_table = last_table(&nailed).expect("nailed lookup table");
    assert!(nailed_table.cells.len() >= 2);
    let second_tail = nailed_table.cells[1].text.clone();

    // Secret `;` works on the remaining focused list after nailing: it nails the
    // single-syllable candidate (`員`), keeps composing in number mode, and Enter
    // finishes the composition back to idle.
    let pick = fixture.key(&KeyEventSnapshot::text(";", KeyModifiers::NONE));
    assert!(pick.handled);
    assert!(is_composing(&fixture.runtime, TOKEN));
    let expected_prefix = format!("台{second_tail}");
    let preedit = last_preedit(&pick).expect("preedit after secret ; nail");
    assert!(
        preedit.starts_with(&expected_prefix),
        "expected preedit starting with {expected_prefix}, got {preedit}"
    );
    assert!(fixture.state.is_candidate_list_focused);
    assert_eq!(
        last_table(&pick).expect("table after secret ; nail").labels,
        FOCUSED_LABELS
    );
    let done = fixture.key(&enter());
    assert!(done.handled);
    assert!(!is_composing(&fixture.runtime, TOKEN));
    assert!(!fixture.state.is_candidate_list_focused);

    // Next idle composition starts fresh in passive mode.
    let fresh = fixture.type_text("tj5");
    assert!(!fixture.state.is_candidate_list_focused);
    assert_eq!(
        last_table(&fresh).expect("fresh table").labels,
        PASSIVE_LABELS
    );
}

#[test]
fn typing_escape_backspace_and_caret_move_unfocus_after_partial_pick() {
    let mut fixture = Fixture::new();
    let triggers = [
        ("input a", KeyEventSnapshot::text("a", KeyModifiers::NONE)),
        ("escape", escape()),
        ("backspace", backspace()),
        ("ctrl+left", left_arrow_ctrl()),
    ];
    for (name, trigger) in triggers {
        fixture.focus_and_nail_tai();
        let reply = fixture.key(&trigger);
        assert!(reply.handled, "{name} should be handled");
        assert!(
            !fixture.state.is_candidate_list_focused,
            "{name} should unfocus candidate list"
        );
        let table = last_table(&reply).expect("passive table after unfocus");
        assert_eq!(table.labels, PASSIVE_LABELS, "{name} labels");
        end_session(&fixture.runtime, TOKEN, &mut fixture.state);
    }
}

#[test]
fn nailing_onto_oov_tail_hides_list_and_clears_focus() {
    let mut fixture = Fixture::new();
    let typed = fixture.type_text("tj5qqq");
    let passive = last_table(&typed).expect("lookup table for tj5qqq");
    let tai_index = passive
        .cells
        .iter()
        .position(|cell| cell.text == "台")
        .expect("expected single-syllable 台 candidate for tj5qqq");

    let mut reply = fixture.key(&down_arrow());
    let mut table = last_table(&reply).expect("focused table");
    assert!(fixture.state.is_candidate_list_focused);
    let cell_count = table.cells.len();
    for _ in 0..cell_count {
        let cursor = table.cursor as usize;
        if cursor == tai_index {
            break;
        }
        let step = if cursor < tai_index {
            tab()
        } else {
            shift_tab()
        };
        reply = fixture.key(&step);
        table = last_table(&reply).expect("lookup table after navigation");
    }
    assert_eq!(table.cursor as usize, tai_index);

    let nailed = fixture.key(&enter());
    assert!(is_composing(&fixture.runtime, TOKEN));
    assert_eq!(last_preedit(&nailed), Some("台qqq"));
    assert!(
        nailed
            .emits
            .iter()
            .any(|emit| matches!(emit, Emit::HideLookupTable)),
        "expected HideLookupTable for empty tail, got {:?}",
        nailed.emits
    );
    assert!(!fixture.state.is_candidate_list_focused);
}
