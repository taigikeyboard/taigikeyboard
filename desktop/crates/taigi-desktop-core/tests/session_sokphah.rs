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
            sh_preedit_syllable_spaces: false,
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
        sh_preedit_syllable_spaces: false,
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

#[test]
fn sokphah_executor_guards_and_opt_in_spaced_preedit() {
    use taigi_desktop_core::composing::{composing_key_may_swallow, pass_through_may_prepend};
    use taigi_desktop_core::keys::ToneInputScheme;

    // Bug 1: TPS_KEYBOARD_SHOWN under Sok-phah emits ONLY SokphahKeyboardCapTyped,
    // never TpsKeyboardCapTyped (42-cap vs 36-cap coordinate mismatch).
    let mut settings = SettingsDocument::default();
    settings.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
    settings.set_bool(&keys::TPS_KEYBOARD_SHOWN, true);
    let mut fixture = Fixture::with_settings(settings);
    for ch in ["c", "-"] {
        let reply = process_key(
            &fixture.runtime,
            TOKEN,
            &mut fixture.state,
            &KeyEventSnapshot::text(ch, KeyModifiers::NONE),
        );
        assert!(reply.handled);
        assert!(
            reply
                .emits
                .iter()
                .any(|emit| matches!(emit, Emit::SokphahKeyboardCapTyped(_))),
            "{ch}: expected SokphahKeyboardCapTyped; got {:?}",
            reply.emits
        );
        assert!(
            !reply
                .emits
                .iter()
                .any(|emit| matches!(emit, Emit::TpsKeyboardCapTyped(_))),
            "{ch}: must not emit TpsKeyboardCapTyped under Sok-phah; got {:?}",
            reply.emits
        );
    }
    drop(fixture);

    // Bug 2: pass_through_may_prepend treats stored Telex as Standard under Sok-phah,
    // so q/w/z start compositions instead of passing through for Han-Lo prepend.
    let mut telex_sh = SettingsDocument::default();
    telex_sh.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
    telex_sh.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Telex);
    telex_sh.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    telex_sh.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    for ch in ["q", "w", "z"] {
        assert!(
            !pass_through_may_prepend(&KeyEventSnapshot::text(ch, KeyModifiers::NONE), &telex_sh),
            "{ch} starts a Sok-phah composition even with stored Telex"
        );
    }

    // Bug 3: composing_key_may_swallow covers passive quick-pick keys (;, ', /)
    // and focused digit slots (1..=9) when Sok-phah candidates are on screen.
    let mut spaced_sh = SettingsDocument::default();
    spaced_sh.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
    spaced_sh.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    for ch in [";", "'", "/", "1", "9"] {
        assert!(
            composing_key_may_swallow(
                &KeyEventSnapshot::text(ch, KeyModifiers::NONE),
                true,
                &spaced_sh,
                DesktopPlatform::MacOS,
            ),
            "{ch} can pick/commit under Sok-phah with candidates visible"
        );
    }

    // Opt-in sh_preedit_syllable_spaces renders spaced preedit and commits space-free.
    let turn = ENGINE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let runtime = DesktopRuntime::new(RuntimeParts {
        settings: Arc::new(StaticSettingsProvider::new(spaced_sh)),
        settings_store: None,
        data_directory: None,
        dictionaries: Box::new(|| None),
        dictionary_version: 1,
        system_locale: Box::new(|| "en-US".to_owned()),
        platform: DesktopPlatform::MacOS,
        clock: Arc::new(SystemClock),
        sh_preedit_syllable_spaces: true,
    });
    let mut state = EngineState::default();
    let mut last_preedit = None;
    for ch in ["t", "j", "5", "g", "i", "2"] {
        let reply = process_key(
            &runtime,
            TOKEN,
            &mut state,
            &KeyEventSnapshot::text(ch, KeyModifiers::NONE),
        );
        assert!(reply.handled);
        last_preedit = reply.emits.iter().rev().find_map(|emit| match emit {
            Emit::Preedit { text, caret } => Some((text.clone(), *caret)),
            _ => None,
        });
    }
    assert_eq!(last_preedit, Some(("tj5 gi2".into(), 7)));
    let enter = KeyEventSnapshot {
        characters: Some("\r".into()),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    };
    let reply = process_key(&runtime, TOKEN, &mut state, &enter);
    assert!(reply.emits.contains(&Emit::Commit("tâigí".into())));
    end_session(&runtime, TOKEN, &mut state);
    drop(turn);
}

#[test]
fn mid_composition_mode_switch_commits_under_drawn_settings() {
    use taigi_desktop_core::session::commit_composition;

    let turn = ENGINE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut initial = SettingsDocument::default();
    initial.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
    let store = MutableSettings::new(initial);
    let runtime = DesktopRuntime::new(RuntimeParts {
        settings: Arc::new(store.handle()),
        settings_store: Some(Box::new(store.handle())),
        data_directory: None,
        dictionaries: Box::new(|| None),
        dictionary_version: 1,
        system_locale: Box::new(|| "en-US".to_owned()),
        platform: DesktopPlatform::MacOS,
        clock: Arc::new(SystemClock),
        sh_preedit_syllable_spaces: true,
    });
    let mut state = EngineState::default();
    let type_str = |runtime: &DesktopRuntime, state: &mut EngineState, text: &str| {
        for ch in text.chars() {
            let s = ch.to_string();
            let reply = process_key(
                runtime,
                TOKEN,
                state,
                &KeyEventSnapshot::text(&s, KeyModifiers::NONE),
            );
            assert!(reply.handled);
        }
    };

    // Sok-phah -> TPS: tj5gi2 commits decoded "tâigí", not raw "tj5gi2".
    type_str(&runtime, &mut state, "tj5gi2");
    store
        .update_document(&mut |doc| doc.set_choice(&keys::INPUT_MODE, InputMode::Tps))
        .unwrap();
    let next = process_key(
        &runtime,
        TOKEN,
        &mut state,
        &KeyEventSnapshot::text("1", KeyModifiers::NONE),
    );
    assert!(
        next.emits.contains(&Emit::Commit("tâigí".into())),
        "expected Commit(tâigí), got {:?}",
        next.emits
    );
    end_session(&runtime, TOKEN, &mut state);

    // Sok-phah -> TPS: cqh8 commits decoded "tsia̍h", not raw "cqh8".
    store
        .update_document(&mut |doc| {
            doc.set_choice(&keys::INPUT_MODE, InputMode::Tl);
            doc.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
        })
        .unwrap();
    type_str(&runtime, &mut state, "cqh8");
    store
        .update_document(&mut |doc| doc.set_choice(&keys::INPUT_MODE, InputMode::Tps))
        .unwrap();
    let next = process_key(
        &runtime,
        TOKEN,
        &mut state,
        &KeyEventSnapshot::text("1", KeyModifiers::NONE),
    );
    assert!(
        next.emits.contains(&Emit::Commit("tsia\u{030D}h".into())),
        "expected Commit(tsia̍h), got {:?}",
        next.emits
    );
    end_session(&runtime, TOKEN, &mut state);

    // Sok-phah -> TPS followed by focus loss (lifecycle commit): still decodes.
    store
        .update_document(&mut |doc| {
            doc.set_choice(&keys::INPUT_MODE, InputMode::Tl);
            doc.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
        })
        .unwrap();
    type_str(&runtime, &mut state, "cqh8");
    store
        .update_document(&mut |doc| doc.set_choice(&keys::INPUT_MODE, InputMode::Tps))
        .unwrap();
    let focus_loss = commit_composition(&runtime, TOKEN, &mut state);
    assert!(
        focus_loss.contains(&Emit::Commit("tsia\u{030D}h".into())),
        "expected focus-loss Commit(tsia̍h), got {focus_loss:?}"
    );
    end_session(&runtime, TOKEN, &mut state);

    // Sok-phah -> TL: tj5gi2 commits decoded "tâigí", not "tj5gí".
    store
        .update_document(&mut |doc| {
            doc.set_choice(&keys::INPUT_MODE, InputMode::Tl);
            doc.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
        })
        .unwrap();
    type_str(&runtime, &mut state, "tj5gi2");
    store
        .update_document(&mut |doc| doc.set_bool(&keys::IS_SOKPHAH_ENABLED, false))
        .unwrap();
    let next = process_key(
        &runtime,
        TOKEN,
        &mut state,
        &KeyEventSnapshot::text("a", KeyModifiers::NONE),
    );
    assert!(
        next.emits.contains(&Emit::Commit("tâigí".into())),
        "expected Commit(tâigí), got {:?}",
        next.emits
    );
    end_session(&runtime, TOKEN, &mut state);

    // TL -> Sok-phah: tai5 commits "tâi", not raw "tai5".
    store
        .update_document(&mut |doc| {
            doc.set_choice(&keys::INPUT_MODE, InputMode::Tl);
            doc.set_bool(&keys::IS_SOKPHAH_ENABLED, false);
        })
        .unwrap();
    type_str(&runtime, &mut state, "tai5");
    store
        .update_document(&mut |doc| doc.set_bool(&keys::IS_SOKPHAH_ENABLED, true))
        .unwrap();
    let next = process_key(
        &runtime,
        TOKEN,
        &mut state,
        &KeyEventSnapshot::text("c", KeyModifiers::NONE),
    );
    assert!(
        next.emits.contains(&Emit::Commit("tâi".into())),
        "expected Commit(tâi), got {:?}",
        next.emits
    );
    end_session(&runtime, TOKEN, &mut state);

    // Same-family control: TL <-> POJ inside Sok-phah still adopts the new output script.
    store
        .update_document(&mut |doc| {
            doc.set_choice(&keys::INPUT_MODE, InputMode::Tl);
            doc.set_bool(&keys::IS_SOKPHAH_ENABLED, true);
        })
        .unwrap();
    type_str(&runtime, &mut state, "cqh8");
    store
        .update_document(&mut |doc| doc.set_choice(&keys::INPUT_MODE, InputMode::Poj))
        .unwrap();
    let enter = KeyEventSnapshot {
        characters: Some("\r".into()),
        is_named_special_key: true,
        ..KeyEventSnapshot::default()
    };
    let reply = process_key(&runtime, TOKEN, &mut state, &enter);
    assert!(
        reply.emits.contains(&Emit::Commit("chia\u{030D}h".into())),
        "expected Commit(chia̍h), got {:?}",
        reply.emits
    );
    end_session(&runtime, TOKEN, &mut state);
    drop(turn);
}
