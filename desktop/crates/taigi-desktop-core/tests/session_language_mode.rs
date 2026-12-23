//! The session paths a shell opts in to: the commit before the caret leaves,
//! and the Taigi/English switch. A binary of its own, because the engine is
//! one per process and these assert what it committed; tests take turns and
//! leave it idle.

use std::sync::{Arc, Mutex, MutexGuard};

use taigi_desktop_core::composing::{ContextToken, SystemClock};
use taigi_desktop_core::keys::{KeyEventSnapshot, KeyModifiers, NavigationKey};
use taigi_desktop_core::platform::DesktopPlatform;
use taigi_desktop_core::runtime::{DesktopRuntime, RuntimeParts};
use taigi_desktop_core::session::{
    commit_composition, end_session, is_composing, process_key, toggle_language_mode,
    tps_keyboard_press, Emit, EngineState, SurroundingCursor,
};
use taigi_desktop_core::settings::{keys, InputMode, SettingsDocument, StaticSettingsProvider};

const TOKEN: ContextToken = ContextToken(1);

static ENGINE: Mutex<()> = Mutex::new(());

struct Fixture {
    runtime: DesktopRuntime,
    state: EngineState,
    _turn: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        Self::with_settings(SettingsDocument::default())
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

    fn press(&mut self, snapshot: &KeyEventSnapshot) -> bool {
        process_key(&self.runtime, TOKEN, &mut self.state, snapshot).handled
    }

    fn letter(&mut self, character: &str) -> bool {
        self.press(&KeyEventSnapshot::text(character, KeyModifiers::NONE))
    }

    fn toggle(&mut self) -> Vec<Emit> {
        toggle_language_mode(&self.runtime, TOKEN, &mut self.state)
    }

    fn is_composing(&self) -> bool {
        is_composing(&self.runtime, TOKEN)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        end_session(&self.runtime, TOKEN, &mut self.state);
    }
}

#[test]
fn commit_composition_writes_the_composition_and_leaves_no_arm() {
    let mut fixture = Fixture::new();
    fixture.letter("a");
    fixture.state.armed_auto_space = true;
    // trace: no lexicon, `commit_raw` writes the raw composition "a".
    let emits = commit_composition(&fixture.runtime, TOKEN, &mut fixture.state);
    assert_eq!(
        emits,
        vec![Emit::ClearPreedit, Emit::Commit("a".to_owned())]
    );
    assert!(!fixture.is_composing());
    assert!(!fixture.state.armed_auto_space);
}

#[test]
fn commit_composition_with_nothing_composing_writes_nothing() {
    let mut fixture = Fixture::new();
    fixture.letter("a");
    fixture.toggle();
    fixture.toggle();
    fixture.state.armed_auto_space = true;
    let emits = commit_composition(&fixture.runtime, TOKEN, &mut fixture.state);
    assert_eq!(emits, Vec::new());
    assert!(!fixture.state.armed_auto_space);
}

#[test]
fn toggling_to_english_commits_and_the_next_key_is_the_documents() {
    let mut fixture = Fixture::new();
    fixture.letter("a");
    let emits = fixture.toggle();
    assert!(emits.contains(&Emit::Commit("a".to_owned())), "{emits:?}");
    assert_eq!(
        emits[emits.len() - 2..],
        [Emit::ModeChanged, Emit::AnnounceMode]
    );
    assert!(fixture.state.language_mode.is_english());
    assert!(!fixture.is_composing());

    assert!(!fixture.letter("b"));
    assert!(!fixture.is_composing());

    fixture.toggle();
    assert!(fixture.letter("b"));
    assert!(fixture.is_composing());
}

#[test]
fn english_keeps_the_host_chords_and_gives_up_the_bare_one() {
    // trace: `default_chord` — ToggleTranslateSwapped = bare "`",
    // ShowSymbolPicker = Ctrl+Alt+",".
    let mut fixture = Fixture::new();
    fixture.toggle();
    assert!(!fixture.letter("`"));
    fixture.press(&KeyEventSnapshot::text(
        ",",
        KeyModifiers::CONTROL.with(KeyModifiers::ALT),
    ));
    assert!(fixture.state.symbol_picker.is_some());
}

// INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
#[test]
fn composing_auto_space_promotes_survives_edits_and_swallows_on_leading_hyphen_commit() {
    let mut settings = SettingsDocument::default();
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    let mut fixture = Fixture::with_settings(settings);
    fixture.state.can_delete_surrounding = true;

    let shift_enter = KeyEventSnapshot::text("\r", KeyModifiers::SHIFT);
    let esc = KeyEventSnapshot::text("\u{1B}", KeyModifiers::NONE);
    let bs = KeyEventSnapshot::text("\u{7F}", KeyModifiers::NONE);

    // First commit leaves an auto space and arms `armed_auto_space`.
    assert!(fixture.letter("h"));
    assert!(fixture.letter("o"));
    assert!(fixture.press(&shift_enter));
    assert!(fixture.state.armed_auto_space);
    assert!(!fixture.state.composing_auto_space);
    fixture.state.surrounding = SurroundingCursor::from_surrounding("ho ", 3, 3);
    fixture.state.text_before_caret = fixture.state.surrounding.to_text_before_caret();

    // Typing `-` moves the idle arm into `composing_auto_space`.
    assert!(fixture.letter("-"));
    assert!(!fixture.state.armed_auto_space);
    assert!(fixture.state.composing_auto_space);

    // Mid-composition typing & backspace preserve `composing_auto_space`.
    assert!(fixture.letter("-"));
    assert!(fixture.letter("a"));
    assert!(fixture.press(&bs));
    assert!(fixture.state.composing_auto_space);
    assert!(fixture.letter("a"));
    assert!(fixture.letter("h"));
    assert!(fixture.state.composing_auto_space);

    // Committing `--ah` swallows the preceding space and re-arms trailing space.
    let reply = process_key(&fixture.runtime, TOKEN, &mut fixture.state, &shift_enter);
    assert!(reply.handled);
    assert_eq!(
        reply.emits,
        vec![
            Emit::ClearPreedit,
            Emit::DeleteSurrounding {
                offset: -1,
                count: 1
            },
            Emit::Commit("--ah".into()),
            Emit::Commit(" ".into()),
        ]
    );
    assert!(!fixture.state.composing_auto_space);
    assert!(fixture.state.armed_auto_space);

    // Cancel (`Esc`) leaves the space intact and clears `composing_auto_space`.
    assert!(fixture.letter("-"));
    assert!(fixture.state.composing_auto_space);
    let cancel_reply = process_key(&fixture.runtime, TOKEN, &mut fixture.state, &esc);
    assert_eq!(cancel_reply.emits, vec![Emit::ClearPreedit]);
    assert!(!fixture.state.composing_auto_space);
    assert!(!fixture.state.armed_auto_space);

    // Lifecycle `commit_composition` (focus-out) never swallows even if composing arm is set.
    fixture.state.armed_auto_space = true;
    assert!(fixture.letter("-"));
    assert!(fixture.state.composing_auto_space);
    let emits = commit_composition(&fixture.runtime, TOKEN, &mut fixture.state);
    assert_eq!(emits, vec![Emit::ClearPreedit, Emit::Commit("-".into())]);
    assert!(!fixture.state.composing_auto_space);
    assert!(!fixture.state.armed_auto_space);

    // Typing a plain letter (no leading `-`) also promotes `armed_auto_space` into `composing_auto_space`.
    fixture.state.armed_auto_space = true;
    assert!(fixture.letter("a"));
    assert!(!fixture.state.armed_auto_space);
    assert!(fixture.state.composing_auto_space);
    let cancel_reply = process_key(&fixture.runtime, TOKEN, &mut fixture.state, &esc);
    assert_eq!(cancel_reply.emits, vec![Emit::ClearPreedit]);
    assert!(!fixture.state.composing_auto_space);
}

#[test]
fn hyphen_only_tps_commits_and_passes_arrows_like_tl() {
    let right = KeyEventSnapshot::navigation(NavigationKey::RightArrow, KeyModifiers::NONE);
    let left = KeyEventSnapshot::navigation(NavigationKey::LeftArrow, KeyModifiers::NONE);

    // Control: TL `-` + RightArrow commits `"-"` and returns handled=false.
    let mut tl = Fixture::new();
    assert!(tl.letter("-"));
    assert!(tl.is_composing());
    let tl_reply = process_key(&tl.runtime, TOKEN, &mut tl.state, &right);
    assert!(!tl_reply.handled);
    assert_eq!(
        tl_reply.emits,
        vec![Emit::ClearPreedit, Emit::Commit("-".into())]
    );
    assert!(!tl.is_composing());
    drop(tl);

    // TPS `=` (`-`) + RightArrow matches TL: commits `"-"` and returns handled=false.
    let mut tps_settings = SettingsDocument::default();
    tps_settings.set_choice(&keys::INPUT_MODE, InputMode::Tps);
    let mut tps = Fixture::with_settings(tps_settings);
    assert!(tps.letter("="));
    assert!(tps.is_composing());
    let tps_reply = process_key(&tps.runtime, TOKEN, &mut tps.state, &right);
    assert!(!tps_reply.handled);
    assert_eq!(
        tps_reply.emits,
        vec![Emit::ClearPreedit, Emit::Commit("-".into())]
    );
    assert!(!tps.is_composing());

    // Once a non-hyphen TPS glyph is added (`--ㄚ`), LeftArrow moves the composing caret.
    assert!(tps.letter("="));
    assert!(tps.letter("="));
    assert!(tps.letter("8"));
    let caret_reply = process_key(&tps.runtime, TOKEN, &mut tps.state, &left);
    assert!(caret_reply.handled);
    assert!(tps.is_composing());
}

#[test]
fn a_mini_keyboard_click_under_a_romanization_is_the_key_pressed() {
    let mut fixture = Fixture::new();
    fixture.state = EngineState::default();
    tps_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, "g");
    assert!(is_composing(&fixture.runtime, TOKEN), "a letter composes");
    end_session(&fixture.runtime, TOKEN, &mut fixture.state);

    // Text no cap of a romanization panel types is nothing.
    tps_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, "ㄅ");
    assert!(!is_composing(&fixture.runtime, TOKEN));

    // Outside a composition the host got no key, so the digit is written.
    let emits = tps_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, "7");
    assert!(
        emits
            .iter()
            .any(|emit| matches!(emit, Emit::Commit(text) if text == "7")),
        "{emits:?}"
    );
}

#[test]
fn a_mini_keyboard_click_types_nothing_in_a_password_field_or_english() {
    for input_mode in [InputMode::Tl, InputMode::Tps] {
        let mut settings = SettingsDocument::default();
        settings.set_choice(&keys::INPUT_MODE, input_mode);
        let mut fixture = Fixture::with_settings(settings);
        let text = if input_mode == InputMode::Tps {
            "ㄍ"
        } else {
            "g"
        };

        fixture.state.is_password_field = true;
        assert!(tps_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, text).is_empty());
        fixture.state.is_password_field = false;
        toggle_language_mode(&fixture.runtime, TOKEN, &mut fixture.state);
        assert!(tps_keyboard_press(&fixture.runtime, TOKEN, &mut fixture.state, text).is_empty());
        assert!(!is_composing(&fixture.runtime, TOKEN));
    }
}
