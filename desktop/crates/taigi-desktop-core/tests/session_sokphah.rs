//! Sok-phah session integration tests. A binary of its own because the engine
//! keeps one composition per process (`session_language_mode.rs`).

use std::sync::{Arc, Mutex, MutexGuard};

use taigi_desktop_core::composing::{ContextToken, SystemClock};
use taigi_desktop_core::keys::{KeyEventSnapshot, KeyModifiers, ShortcutAction};
use taigi_desktop_core::platform::DesktopPlatform;
use taigi_desktop_core::runtime::{DesktopRuntime, RuntimeParts};
use taigi_desktop_core::session::{
    end_session, is_composing, perform_global, process_key, sokphah_keyboard_press, Emit,
    EngineState,
};
use taigi_desktop_core::settings::{
    keys, CandidateDisplayMode, InputMode, SettingsDocument, SettingsStore, StaticSettingsProvider,
};

const TOKEN: ContextToken = ContextToken(1);

static ENGINE: Mutex<()> = Mutex::new(());

struct MutableSettings(Arc<Mutex<SettingsDocument>>);

impl MutableSettings {
    fn new(doc: SettingsDocument) -> Self {
        Self(Arc::new(Mutex::new(doc)))
    }

    fn handle(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl taigi_desktop_core::settings::SettingsProvider for MutableSettings {
    fn current(&self) -> Arc<SettingsDocument> {
        Arc::new(self.0.lock().unwrap().clone())
    }
}

impl SettingsStore for MutableSettings {
    fn update_document(
        &self,
        mutate: &mut dyn FnMut(&mut SettingsDocument),
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let mut doc = self.0.lock().unwrap();
        mutate(&mut doc);
        Ok(())
    }
}

struct Fixture {
    runtime: DesktopRuntime,
    state: EngineState,
    _turn: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        let mut settings = SettingsDocument::default();
        settings.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
        Self::with_settings(settings)
    }

    fn with_settings(settings: SettingsDocument) -> Self {
        let turn = ENGINE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let runtime = DesktopRuntime::new(RuntimeParts {
            settings: Arc::new(StaticSettingsProvider::new(settings)),
            settings_store: None,
            data_directory: None,
            dictionaries: Box::new(|| None),
            dictionary_version: 1,
            system_locale: Box::new(|| "en-US".to_owned()),
            platform: DesktopPlatform::Linux,
            clock: Arc::new(SystemClock),
        });
        Self {
            runtime,
            state: EngineState::default(),
            _turn: turn,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        end_session(&self.runtime, TOKEN, &mut self.state);
    }
}

#[test]
fn sokphah_typing_oov_enter_and_mini_keyboard_press() {
    let mut fixture = Fixture::new();

    for ch in ["f", "i", "k", "5"] {
        let reply = process_key(
            &fixture.runtime,
            TOKEN,
            &mut fixture.state,
            &KeyEventSnapshot::text(ch, KeyModifiers::NONE),
        );
        assert!(reply.handled);
        assert!(!fixture.state.is_candidate_list_focused);
        assert!(reply
            .emits
            .iter()
            .any(|emit| matches!(emit, Emit::SokphahKeyboardCapTyped(_))));
    }

    let enter = KeyEventSnapshot {
        characters: Some("\r".into()),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    };
    let reply = process_key(&fixture.runtime, TOKEN, &mut fixture.state, &enter);
    assert!(reply.handled);
    assert!(
        reply.emits.contains(&Emit::Commit("phîk".into())),
        "expected Commit(phîk), got {:?}",
        reply.emits
    );
    assert!(!is_composing(&fixture.runtime, TOKEN));

    let emits = sokphah_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, "c");
    assert!(emits
        .iter()
        .any(|emit| matches!(emit, Emit::SokphahKeyboardCapTyped(_))));
    assert!(is_composing(&fixture.runtime, TOKEN));
    let zero_init_emits = sokphah_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, "w");
    assert!(zero_init_emits
        .iter()
        .any(|emit| matches!(emit, Emit::SokphahKeyboardCapTyped(_))));
    assert!(is_composing(&fixture.runtime, TOKEN));
    assert!(
        sokphah_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, ";").is_empty(),
        "; is off the 36-cap panel and must be ignored"
    );

    // Shift-click uppercase preserves case for D10 per-syllable recasing.
    end_session(&fixture.runtime, TOKEN, &mut fixture.state);
    let upper_emits = sokphah_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, "C");
    assert!(upper_emits
        .iter()
        .any(|emit| matches!(emit, Emit::SokphahKeyboardCapTyped(_))));
    assert!(upper_emits.iter().any(|emit| matches!(
        emit,
        Emit::Preedit { text, .. } if text == "C"
    )));
    for key in ["q", "h", "8"] {
        let _ = sokphah_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, key);
    }
    let reply = process_key(&fixture.runtime, TOKEN, &mut fixture.state, &enter);
    assert!(
        reply.emits.contains(&Emit::Commit("Tsia\u{030D}h".into())),
        "expected Commit(Tsia̍h), got {:?}",
        reply.emits
    );
}

#[test]
fn sokphah_poj_output_and_toggle_romanization_stays_in_sokphah() {
    let mut settings = SettingsDocument::default();
    settings.set_choice(&keys::INPUT_MODE, InputMode::Poj);
    settings.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
    let mut fixture = Fixture::with_settings(settings);

    for ch in ["f", "i", "k", "5"] {
        let reply = process_key(
            &fixture.runtime,
            TOKEN,
            &mut fixture.state,
            &KeyEventSnapshot::text(ch, KeyModifiers::NONE),
        );
        assert!(reply.handled);
    }
    let enter = KeyEventSnapshot {
        characters: Some("\r".into()),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    };
    let reply = process_key(&fixture.runtime, TOKEN, &mut fixture.state, &enter);
    assert!(
        reply.emits.contains(&Emit::Commit("phêk".into())),
        "expected Commit(phêk), got {:?}",
        reply.emits
    );
    drop(fixture);

    // ToggleRomanization flips TL ↔ POJ while keeping Sok-phah active.
    let mut initial = SettingsDocument::default();
    initial.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
    let store = MutableSettings::new(initial);
    let runtime = DesktopRuntime::new(RuntimeParts {
        settings: Arc::new(store.handle()),
        settings_store: Some(Box::new(store)),
        data_directory: None,
        dictionaries: Box::new(|| None),
        dictionary_version: 1,
        system_locale: Box::new(|| "en-US".to_owned()),
        platform: DesktopPlatform::Linux,
        clock: Arc::new(SystemClock),
    });
    let mut state = EngineState::default();
    perform_global(
        &runtime,
        TOKEN,
        &mut state,
        ShortcutAction::ToggleRomanization,
    );
    let after = runtime.settings.current();
    assert_eq!(after.choice::<InputMode>(&keys::INPUT_MODE), InputMode::Poj);
    assert!(after.is_typing_sokphah());
    assert_eq!(
        taigi_desktop_core::session::mode_label(&runtime, &after),
        "Pe\u{030d}h-\u{014d}e-j\u{012b} · Sok-phah · Hanji–Romanization Pairing · Hanji"
    );
    end_session(&runtime, TOKEN, &mut state);
}

#[test]
fn sokphah_punctuation_idle_and_mid_composition() {
    // Default Hanji-first full-width punctuation: idle `;` -> `；`, `'` -> `、`.
    let mut fixture = Fixture::new();
    let semi = process_key(
        &fixture.runtime,
        TOKEN,
        &mut fixture.state,
        &KeyEventSnapshot::text(";", KeyModifiers::NONE),
    );
    assert!(semi.handled, "idle ; writes full-width semicolon");
    assert!(
        semi.emits.contains(&Emit::Commit("；".into())),
        "idle ;: expected Commit(；), got {:?}",
        semi.emits
    );
    assert!(!is_composing(&fixture.runtime, TOKEN));

    let reply = process_key(
        &fixture.runtime,
        TOKEN,
        &mut fixture.state,
        &KeyEventSnapshot::text("'", KeyModifiers::NONE),
    );
    assert!(reply.handled, "idle ' writes full-width punctuation");
    assert!(
        reply.emits.contains(&Emit::Commit("、".into())),
        "idle ': expected Commit(、), got {:?}",
        reply.emits
    );

    // Mid-composition Shift+; (`:`) and `\` commit decoded OOV and append `：` / `、`.
    for (text, key, expected_commit) in [("fik5", ":", "phîk："), ("fik5", "\\", "phîk、")] {
        for ch in text.chars() {
            let s = ch.to_string();
            let reply = process_key(
                &fixture.runtime,
                TOKEN,
                &mut fixture.state,
                &KeyEventSnapshot::text(&s, KeyModifiers::NONE),
            );
            assert!(reply.handled);
        }
        let snapshot = if key == ":" {
            KeyEventSnapshot::chord(Some(":"), ";", KeyModifiers::SHIFT).with_key_code(0xBA)
        } else {
            KeyEventSnapshot::text(key, KeyModifiers::NONE)
        };
        let reply = process_key(&fixture.runtime, TOKEN, &mut fixture.state, &snapshot);
        assert!(reply.handled);
        assert!(
            reply.emits.contains(&Emit::Commit(expected_commit.into())),
            "mid-composition {key}: expected Commit({expected_commit}), got {:?}",
            reply.emits
        );
        assert!(!is_composing(&fixture.runtime, TOKEN));
    }
    drop(fixture);

    // Romanization Only (half-width punctuation): idle `;` and `'` both pass through.
    let mut half_width = SettingsDocument::default();
    half_width.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
    half_width.set_choice(
        &keys::CANDIDATE_DISPLAY_MODE,
        CandidateDisplayMode::RomanOnly,
    );
    let mut fixture = Fixture::with_settings(half_width);
    let semi = process_key(
        &fixture.runtime,
        TOKEN,
        &mut fixture.state,
        &KeyEventSnapshot::text(";", KeyModifiers::NONE),
    );
    assert!(
        !semi.handled,
        "idle half-width ; should pass through, got {:?}",
        semi.emits
    );
    assert!(semi.emits.is_empty());

    let reply = process_key(
        &fixture.runtime,
        TOKEN,
        &mut fixture.state,
        &KeyEventSnapshot::text("'", KeyModifiers::NONE),
    );
    assert!(
        !reply.handled,
        "idle half-width ' should pass through, got {:?}",
        reply.emits
    );
    assert!(reply.emits.is_empty());
}
