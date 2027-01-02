//! The shared key-intent executor against the REAL engine and dictionaries,
//! through a surface that records every call — what each intent asks of
//! the document and the list, independent of either shell. The Linux
//! session tests (`taigi-linux-core/tests/session_characterisation.rs`) pin
//! the same paths end to end through that shell's adapter.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use taigi_desktop_core::composing::{
    composing_key_may_swallow, insert_symbol, pass_through_may_consume, pass_through_may_prepend,
    pass_through_may_swap, perform_intent, represent_list, represent_list_following,
    spaces_candidate_commits, symbol_may_swap, ArmedAutoSpace, CandidateSource,
    ComposingEffectExecutor, ComposingManager, EngineNextWord, IntentSurface, SystemClock,
};
use taigi_desktop_core::dictionary_artifacts::DictionaryArtifacts;
use taigi_desktop_core::engine::{self, Effect, HostContextAvailability, HostCursorContext};
use taigi_desktop_core::keys::{
    CandidateNavigation, CaretDirection, ComposingKeyBindings, ComposingKeyIntent, ComposingState,
    KeyEventSnapshot, KeyModifiers, NavigationKey, TpsKeyCapIndex,
};
use taigi_desktop_core::platform::DesktopPlatform;
use taigi_desktop_core::settings::{
    keys, CandidateDisplayMode, InputMode, SettingsDocument, SettingsProvider,
    StaticSettingsProvider, SyllableSeparator,
};

/// One lock, one lexicon install: the engine is one per process.
fn engine_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    static INSTALLED: OnceLock<()> = OnceLock::new();
    let guard = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    INSTALLED.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../assets/dictionaries");
        let artifacts = DictionaryArtifacts::locate(&dir).expect("repo dictionaries present");
        engine::lexicon_install(&artifacts, 1).expect("lexicon installs");
    });
    guard
}

/// Blocks of 100 so one manager's own session bumps never reach the next.
fn fresh_generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(900_000);
    NEXT.fetch_add(100, Ordering::Relaxed)
}

/// Every call the executor makes, in order.
#[derive(Debug, Default)]
struct Surface {
    calls: Vec<String>,
    /// Whether this key may swallow an idle Space (the shell's arm and document).
    can_swallow: bool,
    /// Whether this key may swap (the shell's arm AND its document).
    can_swap: bool,
    /// Whether a leading-hyphen commit finalizing on this key may swallow a
    /// preceding auto-inserted space (default `false` — armed only after a prior
    /// auto-space commit).
    can_swallow_composing: bool,
    /// Optional explicit host cursor override for Han-Lo / char_after tests.
    host_cursor: Option<HostCursorContext>,
    has_failed: bool,
    selected: Option<usize>,
    /// The caps of the TPS keys the engine took, in order
    /// (`tps_keyboard_cap_typed`).
    typed_tps_caps: Vec<TpsKeyCapIndex>,
}

impl ComposingEffectExecutor for Surface {
    fn execute(&mut self, effect: &Effect) {
        if let Effect::CommitTextReplacingPreedit(text) = effect {
            self.calls.push(format!("commit {text}"));
        }
    }

    fn commit_swallowing_preceding_space(&mut self, text: &str) {
        if self.can_swallow_composing {
            self.calls.push(format!("swallow_commit {text}"));
        } else {
            self.calls.push(format!("commit {text}"));
        }
    }

    fn host_cursor(&self, is_composing: bool) -> Option<HostCursorContext> {
        if let Some(override_ctx) = &self.host_cursor {
            return Some(override_ctx.clone());
        }
        let (caret_matches_arm, char_before, can_delete_surrounding) = if is_composing {
            (
                self.can_swallow_composing,
                if self.can_swallow_composing { " " } else { "" },
                self.can_swallow_composing,
            )
        } else {
            let armed = self.can_swap || self.can_swallow;
            (armed, if armed { " " } else { "" }, self.can_swap)
        };
        Some(HostCursorContext {
            availability: HostContextAvailability::HostContextAvailable as i32,
            caret_matches_arm,
            char_before: char_before.to_owned(),
            char_after: String::new(),
            can_delete_surrounding,
        })
    }
}

impl IntentSurface for Surface {
    fn insert_external(&mut self, text: &str) {
        self.calls.push(format!("insert {text:?}"));
    }

    fn swap_preceding_space(&mut self, replacement: &str) -> bool {
        self.calls.push(format!("swap {replacement:?}"));
        self.can_swap
    }

    fn arm_swap(&mut self) {
        self.calls.push("arm".to_owned());
    }

    fn disarm_composing_swallow(&mut self) {
        self.can_swallow_composing = false;
    }

    fn has_write_failed(&self) -> bool {
        self.has_failed
    }

    fn list_changed(&mut self, list: &mut CandidateSource) {
        self.calls.push(format!("list {}", list.len()));
    }

    fn list_closed(&mut self) {
        self.calls.push("list closed".to_owned());
    }

    fn selected_index(&self) -> Option<usize> {
        self.selected
    }

    fn index_for_key_slot(&self, slot: usize) -> Option<usize> {
        // The literal leads the list and takes no key here: slot 0 is cell 1.
        Some(slot + 1)
    }

    fn navigate(&mut self, direction: CandidateNavigation) {
        self.calls.push(format!("navigate {direction:?}"));
    }

    fn tps_keyboard_cap_typed(&mut self, cap: TpsKeyCapIndex) {
        self.typed_tps_caps.push(cap);
    }
}

struct Rig {
    _engine: MutexGuard<'static, ()>,
    settings: SettingsDocument,
    manager: ComposingManager,
    list: CandidateSource,
    surface: Surface,
}

fn new_rig(is_auto_space_enabled: bool) -> Rig {
    configured_rig(is_auto_space_enabled, |_| {})
}

fn configured_rig(
    is_auto_space_enabled: bool,
    configure: impl FnOnce(&mut SettingsDocument),
) -> Rig {
    let engine = engine_lock();
    let mut settings = SettingsDocument::default();
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, is_auto_space_enabled);
    // The surface's slot mapping assumes the §34 literal at cell 0, so Show
    // Typed Text First is pinned ON (it ships OFF since 2026-10-02).
    settings.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, true);
    configure(&mut settings);
    let manager = ComposingManager::new(
        Arc::new(StaticSettingsProvider::new(settings.clone())),
        Box::new(EngineNextWord),
        Arc::new(SystemClock),
        fresh_generation(),
    );
    Rig {
        _engine: engine,
        settings,
        manager,
        list: CandidateSource::default(),
        surface: Surface::default(),
    }
}

impl Rig {
    fn run(&mut self, intent: ComposingKeyIntent, key: &KeyEventSnapshot) -> bool {
        perform_intent(
            &intent,
            key,
            &self.settings,
            &mut self.manager,
            &mut self.list,
            &mut self.surface,
        )
    }

    fn type_word(&mut self, word: &str) {
        for letter in word.chars() {
            let text = letter.to_string();
            let key = KeyEventSnapshot::text(&text, KeyModifiers::NONE);
            assert!(self.run(ComposingKeyIntent::Input(text), &key));
        }
        self.surface.calls.clear();
    }

    fn arm_roman_space(&mut self) {
        let prev = self.surface.host_cursor.take();
        self.type_word("gua2");
        assert!(self.run(ComposingKeyIntent::Commit, &no_key()));
        self.surface.calls.clear();
        self.surface.host_cursor = prev;
    }

    fn arm_bracket_space(&mut self) {
        let prev = self.surface.host_cursor.take();
        self.type_word("gua");
        self.select_cell("我");
        assert!(self.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
        self.surface.calls.clear();
        self.surface.host_cursor = prev;
    }

    fn calls(&self) -> Vec<&str> {
        self.surface.calls.iter().map(String::as_str).collect()
    }

    fn select_cell(&mut self, text: &str) {
        let index = self.list.cells().iter().position(|cell| cell.text == text);
        self.surface.selected = Some(index.unwrap_or_else(|| panic!("a {text} cell")));
    }
}

fn no_key() -> KeyEventSnapshot {
    KeyEventSnapshot::default()
}

fn comma() -> KeyEventSnapshot {
    KeyEventSnapshot::text(",", KeyModifiers::NONE)
}

#[test]
fn typing_refetches_the_list_and_hands_it_to_the_surface() {
    let mut rig = new_rig(false);
    let key = KeyEventSnapshot::text("h", KeyModifiers::NONE);
    assert!(rig.run(ComposingKeyIntent::Input("h".to_owned()), &key));
    assert!(!rig.list.is_empty());
    assert_eq!(rig.calls(), [format!("list {}", rig.list.len())]);
}

#[test]
fn commit_writes_the_literal_then_the_auto_space_and_arms_it() {
    let mut rig = new_rig(true);
    rig.type_word("ho");
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        rig.calls(),
        ["commit ho", "list closed", "insert \" \"", "arm"]
    );
    assert!(rig.list.is_empty());
}

#[test]
fn no_auto_space_when_it_is_off_and_no_arm_after_a_failed_write() {
    let mut rig = new_rig(false);
    rig.type_word("ho");
    rig.run(ComposingKeyIntent::Commit, &no_key());
    assert_eq!(rig.calls(), ["commit ho", "list closed"]);

    drop(rig);
    let mut rig = new_rig(true);
    rig.type_word("ho");
    rig.surface.has_failed = true;
    rig.run(ComposingKeyIntent::Commit, &no_key());
    assert_eq!(
        rig.calls(),
        ["commit ho", "list closed", "insert \" \""],
        "the space is still written; the swap is not armed on it"
    );
}

#[test]
fn cancel_closes_the_list_and_writes_nothing() {
    let mut rig = new_rig(true);
    rig.type_word("ho");
    assert!(rig.run(ComposingKeyIntent::Cancel, &no_key()));
    assert_eq!(rig.calls(), ["list closed"]);
}

#[test]
fn a_slot_key_commits_its_hanji_cell_without_a_space() {
    let mut rig = new_rig(true);
    rig.type_word("ho");
    // The surface's slot 0 is cell 1 because the literal leads the list.
    assert!(rig.list.leads_with_literal_roman());
    let intent = ComposingKeyIntent::SelectCandidateSlot {
        slot: 0,
        flip: false,
    };
    assert!(rig.run(intent, &no_key()));
    assert_eq!(rig.calls(), ["commit 好", "list closed"]);
}

#[test]
fn a_mixed_han_lo_candidate_appends_a_space_only_with_auto_space_on() {
    for enabled in [false, true] {
        let mut rig = configured_rig(enabled, |settings| {
            settings.set_bool(&keys::IS_HANJI_FIRST, true);
            settings.set_bool(&keys::IS_LKK_ENABLED, true);
        });
        rig.type_word("siannmih");
        rig.surface.selected = Some(
            rig.list
                .cells()
                .iter()
                .position(|cell| cell.text == "啥mih")
                .expect("production dictionary offers 啥mih / siánn-mih"),
        );
        assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
        let expected = if enabled {
            vec!["commit 啥mih", "list closed", "insert \" \"", "arm"]
        } else {
            vec!["commit 啥mih", "list closed"]
        };
        assert_eq!(rig.calls(), expected);
    }
}

#[test]
fn hanji_led_multi_segment_selections_preserve_internal_and_trailing_roman_spacing() {
    // #853: `siannmihtaitsi` → pick `啥mih` → pick romanization `tāi-tsì` via
    // CommitAlternateScript commits `"啥mih tāi-tsì"` (and trailing space when
    // Auto-Space is on). Selecting Hanji `代誌` instead commits `"啥mih代誌"`
    // with neither internal nor trailing space.
    for enabled in [false, true] {
        let mut rig = configured_rig(enabled, |settings| {
            settings.set_bool(&keys::IS_HANJI_FIRST, true);
            settings.set_bool(&keys::IS_LKK_ENABLED, true);
        });
        rig.type_word("siannmihtaitsi");
        rig.surface.selected = Some(
            rig.list
                .cells()
                .iter()
                .position(|cell| cell.text == "啥mih")
                .expect("production dictionary offers 啥mih"),
        );
        assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
        rig.surface.calls.clear();

        rig.surface.selected = Some(
            rig.list
                .cells()
                .iter()
                .position(|cell| {
                    cell.text == "代誌" && cell.annotation.as_deref() == Some("tāi-tsì")
                })
                .expect("production dictionary offers 代誌 / tāi-tsì"),
        );
        assert!(rig.run(ComposingKeyIntent::CommitAlternateScript, &no_key()));
        let expected = if enabled {
            vec!["commit 啥mih tāi-tsì", "list closed", "insert \" \"", "arm"]
        } else {
            vec!["commit 啥mih tāi-tsì", "list closed"]
        };
        assert_eq!(rig.calls(), expected);
    }

    // Same `啥mih` prefix followed by Hanji `頭路`: no internal or trailing space.
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, true);
        settings.set_bool(&keys::IS_LKK_ENABLED, true);
    });
    rig.type_word("siannmihthauloo");
    rig.surface.selected = Some(
        rig.list
            .cells()
            .iter()
            .position(|cell| cell.text == "啥mih")
            .expect("production dictionary offers 啥mih"),
    );
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    rig.surface.calls.clear();

    rig.surface.selected = Some(
        rig.list
            .cells()
            .iter()
            .position(|cell| cell.text == "頭路")
            .expect("production dictionary offers 頭路"),
    );
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(rig.calls(), ["commit 啥mih頭路", "list closed"]);
    drop(rig);

    // Pure romanization picks under Hanji-first (`iauleh` → `iáu` → `leh`):
    // spaced internally (`"iáu leh"`) and followed by auto-space when enabled.
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, true);
    });
    rig.type_word("iauleh");
    rig.surface.selected = Some(
        rig.list
            .cells()
            .iter()
            .position(|cell| cell.text == "猶" && cell.annotation.as_deref() == Some("iáu"))
            .expect("production dictionary offers 猶 / iáu"),
    );
    assert!(rig.run(ComposingKeyIntent::CommitAlternateScript, &no_key()));
    rig.surface.calls.clear();

    rig.surface.selected = Some(
        rig.list
            .cells()
            .iter()
            .position(|cell| cell.text == "咧" && cell.annotation.as_deref() == Some("leh"))
            .expect("production dictionary offers 咧 / leh"),
    );
    assert!(rig.run(ComposingKeyIntent::CommitAlternateScript, &no_key()));
    assert_eq!(
        rig.calls(),
        ["commit iáu leh", "list closed", "insert \" \"", "arm"]
    );
}

#[test]
fn a_slot_past_the_list_or_no_highlight_is_consumed_and_commits_nothing() {
    let mut rig = new_rig(true);
    rig.type_word("ho");
    let intent = ComposingKeyIntent::SelectCandidateSlot {
        slot: 10_000,
        flip: false,
    };
    assert!(rig.run(intent, &no_key()));
    assert!(rig.calls().is_empty());
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert!(rig.calls().is_empty());
}

#[test]
fn navigate_moves_the_surfaces_highlight_only() {
    let mut rig = new_rig(true);
    rig.type_word("ho");
    assert!(rig.run(
        ComposingKeyIntent::Navigate(CandidateNavigation::Down),
        &no_key()
    ));
    assert_eq!(rig.calls(), ["navigate Down"]);
}

#[test]
fn a_typed_comma_swaps_an_armed_space_or_is_written_full_width() {
    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swap = true;
    assert!(rig.run(ComposingKeyIntent::PassThrough, &comma()));
    // trace: Hanji-first maps `,` to `，`, and the swap attaches that mark
    // even after a romanized commit, as the symbol picker does. Full width
    // is not spaced (`is_spaced_punctuation`): the mark takes the space's
    // place and arms nothing.
    assert_eq!(rig.calls(), ["swap \"，\""]);

    drop(rig);
    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swap = false;
    assert!(rig.run(ComposingKeyIntent::PassThrough, &comma()));
    assert_eq!(rig.calls(), ["insert \"，\""]);
}

/// #852: in the full width `^` and `_` write the two-cell ellipsis and dash,
/// whole. #879: both attach, so each takes an armed space's place and, being
/// full width, arms nothing — `啥mih……`, as `，` does.
#[test]
fn caret_and_underscore_write_the_two_cell_ellipsis_and_dash() {
    for (typed, mark) in [("^", "……"), ("_", "——")] {
        let mut rig = new_rig(true);
        rig.arm_roman_space();
        rig.surface.can_swap = true;
        let key = KeyEventSnapshot::text(typed, KeyModifiers::SHIFT);
        assert!(pass_through_may_swap(&key, &rig.settings), "{typed}");
        assert!(rig.run(ComposingKeyIntent::PassThrough, &key));
        assert_eq!(rig.calls(), [format!("swap \"{mark}\"")]);

        // Roman-first: half width, the client's key.
        drop(rig);
        let mut rig = new_rig(true);
        rig.settings.set_bool(&keys::IS_HANJI_FIRST, false);
        assert!(!rig.run(ComposingKeyIntent::PassThrough, &key));
        assert!(rig.calls().is_empty(), "{:?}", rig.calls());
    }
}

#[test]
fn half_width_punctuation_outside_a_composition_is_the_clients() {
    let mut rig = new_rig(true);
    rig.settings.set_bool(&keys::IS_HANJI_FIRST, false);
    rig.arm_roman_space();
    rig.surface.can_swap = false;
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &comma()));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());
}

#[test]
fn ideographic_comma_keys_follow_the_output_mode_idle_and_composing() {
    for platform in [
        DesktopPlatform::MacOS,
        DesktopPlatform::Windows,
        DesktopPlatform::Linux,
    ] {
        for hanji_first in [true, false] {
            for typed in ["\\", "'"] {
                let mut rig = new_rig(false);
                rig.settings.set_bool(&keys::IS_HANJI_FIRST, hanji_first);
                let bindings = ComposingKeyBindings::from_document(&rig.settings, platform);
                let key = KeyEventSnapshot::text(typed, KeyModifiers::NONE);
                let intent = ComposingKeyIntent::intent(
                    &key,
                    ComposingState::Idle,
                    false,
                    &bindings,
                    platform,
                );
                assert_eq!(rig.run(intent, &key), hanji_first);
                let mark = if hanji_first { "、" } else { typed };
                assert_eq!(
                    rig.calls(),
                    if hanji_first {
                        vec![format!("insert \"{mark}\"")]
                    } else {
                        vec![]
                    }
                );

                rig.type_word("ho");
                let intent = ComposingKeyIntent::intent(
                    &key,
                    rig.manager.composing_state(),
                    !rig.list.is_empty(),
                    &bindings,
                    platform,
                );
                assert!(rig.run(intent, &key));
                assert_eq!(
                    rig.calls(),
                    [format!("commit ho{mark}"), "list closed".into()]
                );
            }
        }
    }
}

#[test]
fn a_picked_symbol_swaps_only_when_it_attaches() {
    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swap = true;
    insert_symbol("「", &rig.settings, &mut rig.manager, &mut rig.surface);
    assert_eq!(
        rig.calls(),
        ["insert \"「\""],
        "opening bracket is not attaching: no swap asked"
    );
    rig.arm_roman_space();
    insert_symbol("·", &rig.settings, &mut rig.manager, &mut rig.surface);
    assert_eq!(
        rig.calls(),
        ["swap \"·\""],
        "khinsiann dot joins RomanSpace outside SyllableSeparator::Space"
    );
    rig.arm_roman_space();
    insert_symbol("，", &rig.settings, &mut rig.manager, &mut rig.surface);
    assert_eq!(
        rig.calls(),
        ["swap \"，\""],
        "full width: no space after it"
    );
    rig.arm_roman_space();
    insert_symbol(",", &rig.settings, &mut rig.manager, &mut rig.surface);
    assert_eq!(rig.calls(), ["swap \", \"", "arm"], "half width keeps it");
    drop(rig);

    let mut space_rig = configured_rig(true, |settings| {
        settings.set_choice(
            &keys::SYLLABLE_SEPARATOR,
            taigi_desktop_core::settings::SyllableSeparator::Space,
        );
    });
    space_rig.arm_roman_space();
    space_rig.surface.can_swap = true;
    insert_symbol(
        "·",
        &space_rig.settings,
        &mut space_rig.manager,
        &mut space_rig.surface,
    );
    assert_eq!(
        space_rig.calls(),
        ["insert \"·\""],
        "Space separator keeps the space before khinsiann dot"
    );
}

/// No chord types the other width (USER 2026-10-07): outside TPS, Ctrl on a
/// punctuation key is the host's in either width mode — not consumed, nothing
/// written, no swap even with one armed.
#[test]
fn outside_tps_ctrl_punctuation_is_never_consumed_or_written() {
    let mut rig = new_rig(true);
    rig.surface.can_swap = true;
    let ctrl_comma = KeyEventSnapshot::chord(None, ",", KeyModifiers::CONTROL);
    for is_hanji_first in [true, false] {
        rig.settings.set_bool(&keys::IS_HANJI_FIRST, is_hanji_first);
        assert!(!pass_through_may_consume(
            &ctrl_comma,
            &rig.settings,
            ArmedAutoSpace::SwapAndSwallow
        ));
        assert!(!rig.run(ComposingKeyIntent::PassThrough, &ctrl_comma));
        assert!(rig.calls().is_empty(), "{:?}", rig.calls());
    }
}

#[test]
fn a_pass_through_key_is_consumed_for_punctuation_or_an_armed_swap() {
    let mut settings = SettingsDocument::default();
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    // Hanji-first: full-width punctuation is written by the input method.
    assert!(pass_through_may_consume(
        &comma(),
        &settings,
        ArmedAutoSpace::None
    ));
    settings.set_bool(&keys::IS_HANJI_FIRST, false);
    // Roman-first: half width is the client's, unless a swap is armed.
    assert!(!pass_through_may_consume(
        &comma(),
        &settings,
        ArmedAutoSpace::None
    ));
    assert!(!pass_through_may_consume(
        &comma(),
        &settings,
        ArmedAutoSpace::SwallowOnly
    ));
    assert!(pass_through_may_consume(
        &comma(),
        &settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    let space = KeyEventSnapshot::text(" ", KeyModifiers::NONE);
    assert!(!pass_through_may_consume(
        &space,
        &settings,
        ArmedAutoSpace::None
    ));
    assert!(pass_through_may_consume(
        &space,
        &settings,
        ArmedAutoSpace::SwallowOnly
    ));
    assert!(pass_through_may_consume(
        &space,
        &settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, false);
    assert!(!pass_through_may_consume(
        &comma(),
        &settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    assert!(!pass_through_may_consume(
        &space,
        &settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    // A letter is never punctuation.
    let letter = KeyEventSnapshot::text("a", KeyModifiers::NONE);
    assert!(!pass_through_may_consume(
        &letter,
        &settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    assert!(!pass_through_may_consume(
        &no_key(),
        &settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
}

#[test]
fn a_pass_through_key_may_swap_when_what_the_swap_writes_attaches() {
    let mut settings = SettingsDocument::default();
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    let apostrophe = KeyEventSnapshot::text("'", KeyModifiers::NONE);
    for is_hanji_first in [true, false] {
        settings.set_bool(&keys::IS_HANJI_FIRST, is_hanji_first);
        assert!(pass_through_may_swap(&comma(), &settings));
        // trace: the swap writes what the key writes — Hanji-first maps the
        // straight quote to `、`, which attaches (`punctuation.rs`
        // ATTACHING); Roman-first leaves `'`, which does not.
        assert_eq!(
            pass_through_may_swap(&apostrophe, &settings),
            is_hanji_first
        );
    }
    // An opening bracket, a letter, a host chord, no key: nothing attaches.
    for key in [
        KeyEventSnapshot::text("(", KeyModifiers::NONE),
        KeyEventSnapshot::text("a", KeyModifiers::NONE),
        KeyEventSnapshot::chord(None, ",", KeyModifiers::CONTROL),
        no_key(),
    ] {
        assert!(!pass_through_may_swap(&key, &settings), "{key:?}");
    }
    // TPS is completely exempt from auto-space and swaps (D5).
    settings.set_choice(&keys::INPUT_MODE, InputMode::Tps);
    let ctrl_apostrophe = KeyEventSnapshot::chord(None, "'", KeyModifiers::CONTROL);
    assert!(!pass_through_may_swap(&ctrl_apostrophe, &settings));
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, false);
    assert!(!pass_through_may_swap(&ctrl_apostrophe, &settings));
}

/// A key read in the user's Dvorak / Colemak layout (`is_remapped`): the
/// host would type the QWERTY key's text, so the input method writes what
/// the user's layout types — Dvorak's `,` sits on the US `W`.
fn remapped(key: KeyEventSnapshot) -> KeyEventSnapshot {
    KeyEventSnapshot {
        is_remapped: true,
        ..key
    }
}

#[test]
fn remapped_half_width_text_outside_a_composition_is_written_not_passed() {
    let mut rig = new_rig(true);
    rig.settings.set_bool(&keys::IS_HANJI_FIRST, false);
    rig.surface.can_swap = false;
    let dvorak_comma = remapped(comma());
    assert!(pass_through_may_consume(
        &dvorak_comma,
        &rig.settings,
        ArmedAutoSpace::None
    ));
    assert!(rig.run(ComposingKeyIntent::PassThrough, &dvorak_comma));
    // trace: Roman-first → no full-width map; swap declined, so the remapped
    // text is written.
    assert_eq!(rig.calls(), ["insert \",\""]);
}

#[test]
fn a_remapped_mark_takes_an_armed_swap_and_writes_nothing_more() {
    let mut rig = new_rig(true);
    rig.settings.set_bool(&keys::IS_HANJI_FIRST, false);
    rig.arm_roman_space();
    rig.surface.can_swap = true;
    // trace: the swap is tried before the write (PassThrough arm), and a
    // swap that lands answers true there — the remapped text never writes.
    assert!(rig.run(ComposingKeyIntent::PassThrough, &remapped(comma())));
    assert_eq!(rig.calls(), ["swap \", \"", "arm"]);
}

#[test]
fn a_remapped_host_chord_stays_the_hosts() {
    let mut rig = new_rig(true);
    // trace: Ctrl held → `document_text` answers None (host chord), so
    // neither the consume check nor the PassThrough arm writes anything.
    let ctrl_comma = remapped(KeyEventSnapshot::chord(None, ",", KeyModifiers::CONTROL));
    assert!(!pass_through_may_consume(
        &ctrl_comma,
        &rig.settings,
        ArmedAutoSpace::None
    ));
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &ctrl_comma));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());
}

#[test]
fn confirm_commits_the_highlighted_cell_and_the_other_script_row_its_other_script() {
    // trace (read by running): cell 1 is 好 hó; Confirm Key writes 好 (Hanji
    // takes no space), Output the Other Script writes hó, which earns the
    // space and its arm.
    let mut rig = new_rig(true);
    rig.type_word("ho");
    rig.surface.selected = Some(1);
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(rig.calls(), ["commit 好", "list closed"]);

    drop(rig);
    let mut rig = new_rig(true);
    rig.type_word("ho");
    rig.surface.selected = Some(1);
    assert!(rig.run(ComposingKeyIntent::CommitAlternateScript, &no_key()));
    assert_eq!(
        rig.calls(),
        ["commit hó", "list closed", "insert \" \"", "arm"]
    );
}

#[test]
fn both_commit_keys_write_the_literal_spaced() {
    // trace: cell 0 is the §34 literal `ho` (no Hanji). Enter = LEAD → the
    // romanization, which earns the space; Output the Other Script = OTHER
    // on a one-script pick → the engine writes that one script, the same.
    for intent in [
        ComposingKeyIntent::CommitHighlightedCandidate,
        ComposingKeyIntent::CommitAlternateScript,
    ] {
        let mut rig = new_rig(true);
        rig.type_word("ho");
        rig.surface.selected = Some(0);
        assert!(rig.run(intent.clone(), &no_key()));
        assert_eq!(
            rig.calls(),
            ["commit ho", "list closed", "insert \" \"", "arm"],
            "{intent:?}"
        );
        assert!(!rig.manager.is_composing());
    }
}

#[test]
fn punctuation_commits_the_highlighted_candidate_in_one_write() {
    for platform in [
        DesktopPlatform::MacOS,
        DesktopPlatform::Windows,
        DesktopPlatform::Linux,
    ] {
        for (typed, mark) in [("?", "？"), (",", "，"), ("\\", "、")] {
            let mut rig = new_rig(true);
            rig.type_word("ho");
            rig.surface.selected = Some(1); // 好 hó, after the literal ho.
            let key = KeyEventSnapshot::text(typed, KeyModifiers::NONE);
            let bindings = ComposingKeyBindings::from_document(&rig.settings, platform);
            let intent = ComposingKeyIntent::intent(
                &key,
                ComposingState::Composing,
                true,
                &bindings,
                platform,
            );
            assert!(rig.run(intent, &key));
            assert_eq!(
                rig.calls(),
                [format!("commit 好{mark}"), "list closed".into()]
            );
            assert!(!rig.manager.is_composing());
        }
    }
}

#[test]
fn punctuation_uses_the_highlighted_cells_script_and_auto_space_verdict() {
    use taigi_desktop_core::settings::CandidateDisplayMode;

    for mode in [InputMode::Tl, InputMode::Poj] {
        for auto_space in [false, true] {
            // Roman-first keeps `?` half width, the mark the auto space
            // follows, so the verdict shows in the write.
            let mut rig = configured_rig(auto_space, |settings| {
                settings.set_choice(&keys::INPUT_MODE, mode);
                settings.set_choice(
                    &keys::CANDIDATE_DISPLAY_MODE,
                    CandidateDisplayMode::Combined,
                );
                settings.set_bool(&keys::IS_HANJI_FIRST, false);
            });
            rig.type_word("ho");
            let roman = rig
                .list
                .cells()
                .iter()
                .position(|cell| cell.text == "hó")
                .unwrap();
            rig.surface.selected = Some(roman);
            assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".into()), &no_key()));
            let mut expected = vec![
                format!("commit hó?{}", if auto_space { " " } else { "" }),
                "list closed".into(),
            ];
            if auto_space {
                expected.push("arm".into());
            }
            assert_eq!(rig.calls(), expected);
            assert!(!rig.manager.is_composing());
        }
    }
}

#[test]
fn punctuation_after_a_prefix_pick_keeps_the_unconsumed_tail() {
    let mut rig = new_rig(true);
    rig.type_word("taigi");
    let index = (0..rig.list.len())
        .find(|&index| {
            let (candidate, _) = rig.list.resolve(index, false).unwrap();
            candidate.hanji.as_deref() == Some("台") && candidate.consumed_span_end == 3
        })
        .expect("a prefix candidate for tai, leaving gi pending");
    rig.surface.selected = Some(index);
    assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".into()), &no_key()));
    // trace: `？` is full width, so it takes the tail's auto space's place.
    assert_eq!(rig.calls(), ["commit 台gi？", "list closed"]);
    assert!(!rig.manager.is_composing());
}

#[test]
fn punctuation_with_a_hidden_list_commits_the_preedit() {
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, false);
    });
    rig.type_word("ho");
    rig.surface.selected = Some(1); // A stale surface highlight has no cell to resolve.
    assert!(rig.list.is_empty());
    assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".into()), &no_key()));
    assert_eq!(rig.calls(), ["commit ho？", "list closed"]);
}

#[test]
fn punctuation_does_not_replace_a_rejected_pick_with_raw_text() {
    let mut rig = new_rig(true);
    rig.type_word("ho");
    let mut stale = rig.list.resolve(1, false).unwrap().0.clone();
    stale.consumed_span_end = 1000;
    rig.list.set(vec![stale], &rig.manager);
    rig.surface.selected = Some(0);
    assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".into()), &no_key()));
    assert_eq!(rig.calls(), [format!("list {}", rig.list.len())]);
    assert!(rig.manager.is_composing());
    assert_eq!(rig.manager.raw_input(), "ho");
}

#[test]
fn punctuation_on_a_literal_candidate_does_not_arm_after_a_failed_write() {
    // Roman-first: the half-width `?` is the mark that would arm.
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, false);
    });
    rig.type_word("ho");
    rig.surface.selected = Some(0);
    rig.surface.has_failed = true;
    assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".into()), &no_key()));
    assert_eq!(rig.calls(), ["commit ho? ", "list closed"]);
}

#[test]
fn punctuation_mid_composition_commits_both_in_one_write_and_arms_the_space() {
    // trace (read by running): the preedit as typed is romanization, so under
    // Roman-first the one write carries the auto space after the half-width
    // `?` and arms it. Hanji-first maps `?` to `？`, which takes the space's
    // place and arms nothing.
    let key = KeyEventSnapshot::text("?", KeyModifiers::NONE);
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, false);
    });
    rig.type_word("ho");
    assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".to_owned()), &key));
    assert_eq!(rig.calls(), ["commit ho? ", "list closed", "arm"]);

    drop(rig);
    let mut rig = new_rig(true);
    rig.type_word("ho");
    assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".to_owned()), &key));
    assert_eq!(rig.calls(), ["commit ho？", "list closed"]);
}

#[test]
fn a_key_that_finishes_the_composition_then_belongs_to_the_client() {
    let mut rig = new_rig(true);
    rig.type_word("ho");
    assert!(!rig.run(ComposingKeyIntent::CommitThenPassThrough, &no_key()));
    assert_eq!(rig.calls(), ["commit ho", "list closed"]);
}

#[test]
fn commit_then_pass_through_preserves_composing_swallow_and_han_lo_prepend_then_disarms() {
    for buffer in ["-", "--", "-xyz"] {
        let mut rig = new_rig(true);
        rig.type_word("gua2");
        assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
        rig.surface.calls.clear();
        rig.surface.can_swallow_composing = true;

        rig.type_word(buffer);
        assert!(
            !rig.run(ComposingKeyIntent::CommitThenPassThrough, &no_key()),
            "buffer={buffer:?}"
        );
        assert_eq!(
            rig.calls(),
            [format!("swallow_commit {buffer}"), "list closed".to_owned()],
            "buffer={buffer:?}"
        );

        // Any engine arm left by the commit (`RomanSpace` / `BareHanji`) must be
        // disarmed so the passed-through host key never leaves a stale arm.
        rig.surface.can_swap = true;
        rig.surface.can_swallow = true;
        assert_eq!(
            rig.manager
                .resolve_idle_key(".", false, false, &rig.surface)
                .map(|r| r.action()),
            Some(engine::IdleAutoSpaceAction::IdleAutoSpaceNone),
            "buffer={buffer:?} dot"
        );
        assert_eq!(
            rig.manager
                .resolve_idle_key(" ", true, false, &rig.surface)
                .map(|r| r.action()),
            Some(engine::IdleAutoSpaceAction::IdleAutoSpaceNone),
            "buffer={buffer:?} space"
        );
    }

    // Strict ASCII space guard: NBSP before the caret must not be swallowed.
    let mut rig = new_rig(true);
    rig.type_word("gua2");
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    rig.surface.calls.clear();
    rig.surface.can_swallow_composing = true;
    rig.surface.host_cursor = Some(HostCursorContext {
        availability: HostContextAvailability::HostContextAvailable as i32,
        caret_matches_arm: true,
        char_before: "\u{00A0}".to_owned(),
        char_after: String::new(),
        can_delete_surrounding: true,
    });
    rig.type_word("-");
    assert!(!rig.run(ComposingKeyIntent::CommitThenPassThrough, &no_key()));
    assert_eq!(rig.calls(), ["commit -", "list closed"]);
    drop(rig);

    // Han-Lo ON look-behind still prepends on CommitThenPassThrough and disarms afterward.
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    });
    rig.surface.host_cursor = Some(HostCursorContext {
        availability: HostContextAvailability::HostContextAvailable as i32,
        caret_matches_arm: false,
        char_before: "我".to_owned(),
        char_after: String::new(),
        can_delete_surrounding: true,
    });
    rig.type_word("xyz");
    assert!(!rig.run(ComposingKeyIntent::CommitThenPassThrough, &no_key()));
    assert_eq!(rig.calls(), ["commit  xyz", "list closed"]);
    rig.surface.host_cursor = None;
    rig.surface.can_swap = true;
    rig.surface.can_swallow = true;
    assert_eq!(
        rig.manager
            .resolve_idle_key(".", false, false, &rig.surface)
            .map(|r| r.action()),
        Some(engine::IdleAutoSpaceAction::IdleAutoSpaceNone)
    );
}

#[test]
fn a_switch_re_presents_an_open_list_and_never_opens_one() {
    let mut rig = new_rig(false);
    // No list open: neither kind of switch opens one.
    assert!(!represent_list(
        &rig.settings,
        &mut rig.manager,
        &mut rig.list,
        true
    ));
    assert!(rig.list.is_empty());

    rig.type_word("ho");
    let open = rig.list.len();
    assert!(open > 0);
    assert!(represent_list(
        &rig.settings,
        &mut rig.manager,
        &mut rig.list,
        false
    ));
    assert_eq!(rig.list.len(), open, "re-rendered in place");
    assert!(represent_list(
        &rig.settings,
        &mut rig.manager,
        &mut rig.list,
        true
    ));
    assert_eq!(rig.list.len(), open, "same composition, same candidates");

    // Show Candidate Window switched off since: a refetch fetches nothing.
    rig.settings
        .set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, false);
    assert!(!represent_list(
        &rig.settings,
        &mut rig.manager,
        &mut rig.list,
        true
    ));
    assert!(rig.list.is_empty());
}

/// A settings provider a test can switch mid-composition, as the swap chord
/// does to the shells' live document.
#[derive(Default)]
struct SwitchableSettings(Mutex<Arc<SettingsDocument>>);

impl SwitchableSettings {
    fn set(&self, document: SettingsDocument) {
        *self.0.lock().unwrap() = Arc::new(document);
    }
}

impl SettingsProvider for SwitchableSettings {
    fn current(&self) -> Arc<SettingsDocument> {
        Arc::clone(&self.0.lock().unwrap())
    }
}

// Side by side with romanized words as candidates: the Hanji/romanization
// swap fetches the list again (the twins are listed only when the Hanji
// leads), and the selection stays on its word — or, for a twin the swap took
// away, moves to the cell that took its place.
#[test]
fn the_swap_keeps_the_selection_on_its_word_across_a_refetch() {
    let _engine = engine_lock();
    let document = |hanji_first: bool| {
        let mut document = SettingsDocument::default();
        document.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, true);
        document.set_choice(
            &keys::CANDIDATE_DISPLAY_MODE,
            CandidateDisplayMode::SideBySide,
        );
        document.set_bool(&keys::IS_HAN_LO_MIXED_ENABLED, true);
        document.set_bool(&keys::IS_HANJI_FIRST, hanji_first);
        document
    };
    let provider = Arc::new(SwitchableSettings::default());
    let compose = |hanji_first: bool| {
        provider.set(document(hanji_first));
        let mut manager = ComposingManager::new(
            Arc::clone(&provider) as Arc<dyn SettingsProvider>,
            Box::new(EngineNextWord),
            Arc::new(SystemClock),
            fresh_generation(),
        );
        let mut list = CandidateSource::default();
        let mut surface = Surface::default();
        for letter in "tsiah".chars() {
            let text = letter.to_string();
            let key = KeyEventSnapshot::text(&text, KeyModifiers::NONE);
            perform_intent(
                &ComposingKeyIntent::Input(text),
                &key,
                &document(hanji_first),
                &mut manager,
                &mut list,
                &mut surface,
            );
        }
        (manager, list)
    };
    let word = |list: &CandidateSource, cell: usize| {
        let (candidate, _) = list.resolve(cell, false).expect("a cell");
        (candidate.display_text.clone(), candidate.hanji.is_some())
    };
    let find = |list: &CandidateSource, display: &str, hanji: bool| {
        (0..list.len())
            .find(|&cell| word(list, cell) == (display.to_owned(), hanji))
            .unwrap_or_else(|| panic!("{display} (hanji {hanji}) listed"))
    };

    // On the word after the `tsia̍h` twin: the swap takes the twin away, so
    // the word moves up a cell — the selection moves with it.
    let (mut manager, mut list) = compose(true);
    let after_twin = find(&list, "tsia̍h", false) + 1;
    let moved = word(&list, after_twin);
    provider.set(document(false));
    let cell =
        represent_list_following(&document(false), &mut manager, &mut list, true, after_twin)
            .expect("a list");
    assert_eq!(cell, after_twin - 1, "the word moved up with the twin gone");
    assert_eq!(word(&list, cell), moved);

    // On the `tsia̍h` romanization twin: Roman-first lists none, so the
    // selection goes to the cell that followed it.
    let (mut manager, mut list) = compose(true);
    let twin = find(&list, "tsia̍h", false);
    let (next, _) = word(&list, twin + 1);
    provider.set(document(false));
    let cell = represent_list_following(&document(false), &mut manager, &mut list, true, twin)
        .expect("a list");
    assert!(
        (0..list.len()).all(|cell| word(&list, cell) != ("tsia̍h".to_owned(), false)),
        "Roman-first lists no twin"
    );
    assert_eq!(word(&list, cell).0, next);
}

// TPS (desktop-tps-roadmap.md § D3, O1; Hanji conversion arm B)

fn new_tps_rig() -> Rig {
    configured_tps_rig(|_| {})
}

fn configured_tps_rig(configure: impl FnOnce(&mut SettingsDocument)) -> Rig {
    configured_rig(true, |settings| {
        settings.set_choice(&keys::INPUT_MODE, InputMode::Tps);
        configure(settings);
    })
}

impl Rig {
    fn type_tps(&mut self, glyphs: &str) {
        for glyph in glyphs.chars() {
            let key = glyph.to_string();
            assert!(self.run(ComposingKeyIntent::TpsKey(key), &no_key()));
        }
        self.surface.calls.clear();
    }

    /// ↓ (or a moving key) while typing: the window comes up (D7).
    fn open_window(&mut self) {
        assert!(self.run(ComposingKeyIntent::OpenCandidates, &no_key()));
        assert!(!self.list.is_empty(), "a window to pick from");
        self.surface.calls.clear();
    }

    /// Opens the window and picks its first cell — a pick that nails the
    /// word and keeps composing (Hanji conversion H4).
    fn pick_first(&mut self) {
        self.open_window();
        self.surface.selected = Some(0);
        assert!(self.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
        self.surface.calls.clear();
    }
}

/// D7: typing TPS fetches nothing, so no window comes up while the user
/// types; a key typed over an open window takes it down, the glyph kept.
#[test]
fn tps_typing_fetches_nothing_and_shuts_an_open_window() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛ");
    assert!(rig.list.is_empty());
    rig.open_window();
    assert!(rig.run(ComposingKeyIntent::TpsKey("ˋ".to_owned()), &no_key()));
    assert_eq!(rig.manager.raw_input(), "ㄏㄛˋ");
    assert!(rig.list.is_empty());
    assert_eq!(rig.calls(), ["list closed"]);
}

/// D7: Escape over the window closes it and keeps the glyphs; Backspace
/// over it closes it and deletes, with no refetch.
#[test]
fn tps_closing_or_backspacing_over_the_window_keeps_composing() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.open_window();
    assert!(rig.run(ComposingKeyIntent::CloseCandidates, &no_key()));
    assert_eq!(rig.calls(), ["list closed"]);
    assert_eq!(rig.manager.raw_input(), "ㄏㄛˋ");
    rig.open_window();
    assert!(rig.run(ComposingKeyIntent::DeleteBackward, &no_key()));
    assert_eq!(rig.manager.raw_input(), "ㄏㄛ");
    assert_eq!(rig.calls(), ["list closed"]);
    assert!(rig.run(ComposingKeyIntent::DeleteBackward, &no_key()));
    assert_eq!(rig.calls(), ["list closed"], "no window, nothing more");
}

/// D7: the caret chord over the window takes it down, nothing refetched.
#[test]
fn tps_moving_the_caret_shuts_the_window() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.open_window();
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::Left),
        &no_key()
    ));
    assert!(rig.list.is_empty());
    assert_eq!(rig.calls(), ["list closed"]);
}

/// The caret jumps (Ctrl+↑ / Ctrl+↓) refresh a TL list to the caret-scoped
/// prefix (empty/closed at index 0, restored at the end); under on-demand TPS
/// they take the window down, as a step does (D7).
#[test]
fn the_caret_jumps_refresh_a_tl_window_and_shut_a_tps_one() {
    let mut rig = new_rig(false);
    rig.type_word("tsiah");
    let shown = rig.list.len();
    assert!(shown > 0);
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::Start),
        &no_key()
    ));
    assert_eq!(rig.manager.raw_input(), "tsiah");
    assert!(rig.list.is_empty(), "|tsiah lists no candidates");
    assert_eq!(rig.manager.display_caret_utf16(), 0);
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::End),
        &no_key()
    ));
    assert_eq!(rig.manager.raw_input(), "tsiah");
    assert_eq!(rig.list.len(), shown);
    assert_eq!(rig.manager.display_caret_utf16(), 5);
    drop(rig);

    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.open_window();
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::Start),
        &no_key()
    ));
    assert!(rig.list.is_empty());
    assert_eq!(rig.calls(), ["list closed"]);
    assert_eq!(rig.manager.raw_input(), "ㄏㄛˋ");
}

#[test]
fn tl_caret_scoped_prefix_pick_and_left_unnail_preserve_suffix() {
    let mut rig = new_rig(false);
    rig.type_word("taigi");
    // Move to `tai|gi`.
    for _ in 0..2 {
        assert!(rig.run(
            ComposingKeyIntent::MoveCaret(CaretDirection::Left),
            &no_key()
        ));
    }
    assert_eq!(rig.manager.display_caret_utf16(), 3);
    assert!(!rig.list.is_empty());
    let tai_index = (0..rig.list.len())
        .find(|&idx| {
            rig.list.resolve(idx, false).is_some_and(|(cand, _)| {
                cand.hanji.as_deref() == Some("台") && cand.consumed_span_end == 3
            })
        })
        .expect("台 over caret-scoped `tai`");
    rig.surface.selected = Some(tai_index);
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    // Completing the caret-scoped prefix moves caret to the end of `gi`.
    assert!(rig.manager.is_composing());
    assert_eq!(rig.manager.raw_input(), "gi");
    assert_eq!(
        rig.manager.display_caret_utf16() as usize,
        rig.manager.display_text().encode_utf16().count()
    );
    // Stepping left to 0 and left again un-nails `台` keeping `gi` after the caret (`tai|gi`).
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::Start),
        &no_key()
    ));
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::Left),
        &no_key()
    ));
    assert_eq!(rig.manager.raw_input(), "taigi");
    assert_eq!(rig.manager.display_caret_utf16(), 3);
}

#[test]
fn tps_space_after_an_open_syllable_is_taken_as_the_separator() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛ");
    assert!(rig.run(ComposingKeyIntent::TpsKey(" ".to_owned()), &no_key()));
    assert_eq!(rig.manager.raw_input(), "ㄏㄛ ");
    assert!(rig.calls().is_empty(), "no fetch while typing (D7)");
}

#[test]
fn tps_space_on_a_closed_syllable_opens_the_window() {
    // O1 revised by D7: the refused separator puts the window up.
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    assert!(rig.run(ComposingKeyIntent::TpsKey(" ".to_owned()), &no_key()));
    assert!(!rig.list.is_empty());
    assert_eq!(rig.calls(), [format!("list {}", rig.list.len())]);
    assert_eq!(rig.manager.raw_input(), "ㄏㄛˋ");
}

/// The classifier reads Space over the window as the confirm (D7). The pick
/// nails the word and closes the window; nothing reaches the document until
/// a commit (Hanji conversion H4), which writes it as shown with no space.
#[test]
fn tps_with_the_window_up_space_picks_the_highlighted_word_and_keeps_composing() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.open_window();
    rig.surface.selected = Some(0);
    let expected = rig
        .list
        .resolve(0, false)
        .expect("a first cell")
        .0
        .hanji
        .clone()
        .expect("the first candidate carries Hanji");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(rig.calls(), ["list closed"]);
    assert!(rig.list.is_empty());
    assert!(rig.manager.is_composing());
    assert_eq!(rig.manager.display_text(), expected);
    rig.surface.calls.clear();
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        rig.calls(),
        [format!("commit {expected}"), "list closed".to_owned()]
    );
}

#[test]
fn tps_a_flipped_slot_commits_the_cells_own_hanji_never_the_tl() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.open_window();
    // The surface maps slot 0 to cell 1.
    let expected = rig
        .list
        .resolve(1, false)
        .expect("a second cell")
        .0
        .hanji
        .clone();
    let intent = ComposingKeyIntent::SelectCandidateSlot {
        slot: 0,
        flip: true,
    };
    assert!(rig.run(intent, &no_key()));
    let expected = expected.expect("the second candidate carries Hanji");
    assert_eq!(rig.calls(), ["list closed"]);
    assert_eq!(rig.manager.display_text(), expected);
}

#[test]
fn tps_ctrl_punctuation_writes_the_full_width_mark() {
    // trace: under TPS the derived width is full, so the chord's key maps:
    // `policies::full_width_mapped(",")` → `，`; TPS is exempt from auto-space
    // swaps (D5), so the mark is inserted directly.
    for (characters, unmodified, mark) in
        [("\u{1C}", "\\", "、"), ("'", "'", "、"), (",", ",", "，")]
    {
        let mut rig = new_tps_rig();
        let key = KeyEventSnapshot::chord(Some(characters), unmodified, KeyModifiers::CONTROL);
        assert!(rig.run(ComposingKeyIntent::PassThrough, &key));
        assert_eq!(rig.calls(), [format!("insert \"{mark}\"")]);
    }
}

#[test]
fn tps_space_on_a_closed_syllable_with_the_window_off_commits_the_glyphs_unspaced() {
    // trace: with Show Candidate Window off `refresh_list` keeps the list
    // empty, so no cell is highlighted and O1 commits; the settings ask for
    // no Hanji conversion (`is_hanji_conversion_enabled`), so the preedit
    // and the commit are the glyphs typed.
    let mut rig = configured_tps_rig(|settings| {
        settings.set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, false);
    });
    rig.type_tps("ㄏㄛˋ");
    assert_eq!(rig.manager.display_text(), "ㄏㄛˋ");
    assert!(rig.list.is_empty());
    assert!(rig.run(ComposingKeyIntent::TpsKey(" ".to_owned()), &no_key()));
    assert_eq!(rig.calls(), ["commit ㄏㄛˋ", "list closed"]);
}

/// Window off: Enter writes the glyphs, as TL / POJ write the romanization
/// with the window off (S33).
#[test]
fn tps_with_the_window_off_enter_commits_the_glyphs() {
    let mut rig = configured_tps_rig(|settings| {
        settings.set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, false);
    });
    rig.type_tps("ㄍㄚ ㄅㄚ˫");
    assert_eq!(rig.manager.display_text(), "ㄍㄚㄅㄚ˫");
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(rig.calls(), ["commit ㄍㄚㄅㄚ˫", "list closed"]);
}

/// Hanji conversion H1 + B2: a closed reading shows converted; Enter
/// commits the Hanji as shown, with no auto space even with Auto-Space on.
#[test]
fn tps_a_closed_reading_shows_converted_and_enter_commits_it_as_shown() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    // trace, read by running: `ㄏㄛˋ` → 好.
    assert_eq!(rig.manager.display_text(), "好");
    assert!(rig.list.is_empty(), "typing opens no window (D7)");
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(rig.calls(), ["commit 好", "list closed"]);
}

/// B2: Shift+Enter commits the glyphs of the whole composition — the pick
/// as typed too, separators dropped.
#[test]
fn tps_commit_as_typed_writes_the_glyphs_of_the_whole_composition() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.pick_first();
    rig.type_tps("ㄏㄛ ");
    assert!(rig.run(ComposingKeyIntent::CommitAsTyped, &no_key()));
    assert_eq!(rig.calls(), ["commit ㄏㄛˋㄏㄛ", "list closed"]);
}

/// H6: a key that commits first writes the composition as shown, then
/// itself, in one write. trace: `?` is full width under TPS → `？`.
#[test]
fn tps_punctuation_commits_the_composition_as_shown_then_itself() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    let question = KeyEventSnapshot::text("?", KeyModifiers::SHIFT);
    assert!(rig.run(
        ComposingKeyIntent::CommitThenInsert("?".to_owned()),
        &question
    ));
    assert_eq!(rig.calls(), ["commit 好？", "list closed"]);
}

#[test]
fn tps_punctuation_picks_the_highlighted_word_before_finishing() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.open_window();
    rig.surface.selected = Some(1);
    let expected = rig.list.resolve(1, false).unwrap().0.hanji.clone().unwrap();
    assert_ne!(
        rig.manager.display_text(),
        expected,
        "pick a different word"
    );
    assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".into()), &no_key()));
    assert_eq!(
        rig.calls(),
        [format!("commit {expected}？"), "list closed".into()]
    );
    assert!(!rig.manager.is_composing());
}

/// H3: Backspace on an empty tail un-nails the pick and the reading is
/// converted again; no window comes up.
#[test]
fn tps_backspace_after_a_pick_reopens_the_word_converted() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.pick_first();
    assert!(rig.run(ComposingKeyIntent::DeleteBackward, &no_key()));
    assert_eq!(rig.manager.raw_input(), "ㄏㄛˋ");
    assert_eq!(rig.manager.display_text(), "好");
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());
}

/// H8: a settings change closes an open TPS list instead of re-presenting
/// it; under TL the same change keeps it (see the represent tests above).
#[test]
fn tps_a_settings_change_closes_the_open_list() {
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.open_window();
    for refetch in [false, true] {
        assert!(!represent_list(
            &rig.settings,
            &mut rig.manager,
            &mut rig.list,
            refetch
        ));
        assert!(rig.list.is_empty());
        rig.open_window();
    }
}

/// D6 flash: the surface hears the cap of every TPS glyph the engine took,
/// and nothing else: not the separator (no cap), not a refused Space, not a
/// slot key picking.
#[test]
fn tps_the_surface_hears_the_cap_of_each_glyph_the_engine_took() {
    let mut rig = new_tps_rig();
    for key in ["ㄏ", "ㄛ", " "] {
        assert!(rig.run(ComposingKeyIntent::TpsKey(key.to_owned()), &no_key()));
    }
    // trace: KEYS `c` = ㄏ (row 3 cap 2: z x c), `i` = ㄛ (row 1 cap 7:
    // q w e r t y u i); the separator Space took, but has no cap.
    assert_eq!(
        rig.surface.typed_tps_caps,
        [
            TpsKeyCapIndex { row: 3, cap: 2 },
            TpsKeyCapIndex { row: 1, cap: 7 }
        ]
    );
    drop(rig);

    // trace: `ㄏㄛˋ` closes the syllable, so the Space is refused and opens
    // the window (O1 revised by D7); slot 0 then picks from it.
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛˋ");
    rig.surface.typed_tps_caps.clear();
    assert!(rig.run(ComposingKeyIntent::TpsKey(" ".to_owned()), &no_key()));
    assert!(!rig.list.is_empty(), "the refused Space opened the window");
    assert!(rig.run(
        ComposingKeyIntent::SelectCandidateSlot {
            slot: 0,
            flip: false
        },
        &no_key()
    ));
    assert!(
        rig.surface.typed_tps_caps.is_empty(),
        "{:?}",
        rig.surface.typed_tps_caps
    );
}

#[test]
fn tps_space_refused_inside_the_composition_does_nothing() {
    // trace: caret walked to the start of `ㄏㄛ`; nothing precedes it, so the
    // engine refuses Space away from the end — no commit, no list call.
    let mut rig = new_tps_rig();
    rig.type_tps("ㄏㄛ");
    for _ in 0..2 {
        rig.run(
            ComposingKeyIntent::MoveCaret(CaretDirection::Left),
            &no_key(),
        );
    }
    rig.surface.selected = Some(0);
    rig.surface.calls.clear();
    assert!(rig.run(ComposingKeyIntent::TpsKey(" ".to_owned()), &no_key()));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());
    assert_eq!(rig.manager.raw_input(), "ㄏㄛ");
}

/// TPS is full width with no way out (USER 2026-10-07): the Ctrl chord on a
/// mark outside the layout flips nothing, idle or composing.
#[test]
fn tps_ctrl_on_a_non_layout_mark_stays_full_width() {
    // trace: under TPS the derived width is full → `policies::full_width_mapped(
    // "[")` = `Some("「")`; `「` attaches to nothing, so no swap is tried.
    // Composing: the commit is TPS (no auto space, H6) → `好「`.
    let mut rig = new_tps_rig();
    let ctrl_bracket = KeyEventSnapshot::chord(Some("["), "[", KeyModifiers::CONTROL);
    assert!(rig.run(ComposingKeyIntent::PassThrough, &ctrl_bracket));
    assert_eq!(rig.calls(), ["insert \"「\""]);

    rig.surface.calls.clear();
    rig.type_tps("ㄏㄛˋ");
    assert!(rig.run(
        ComposingKeyIntent::CommitThenInsert("[".to_owned()),
        &ctrl_bracket
    ));
    assert_eq!(rig.calls(), ["commit 好「", "list closed"]);
}

/// Under D5, TPS is completely exempt from auto-space: a bare attaching mark
/// writes full width without swapping even when Auto-Space is stored ON.
#[test]
fn tps_a_bare_mark_inserts_full_width_without_swapping() {
    let mut rig = new_tps_rig();
    rig.surface.can_swap = true;
    let question = KeyEventSnapshot::text("?", KeyModifiers::SHIFT);
    assert!(rig.run(ComposingKeyIntent::PassThrough, &question));
    assert_eq!(rig.calls(), ["insert \"？\""]);
}

/// A composition a switch across TPS left behind, reached by a commit that
/// runs with no key (the picker's commit-first, a host's Finalize, the
/// Shift-tap English switch): written as shown, with no auto space even
/// though Auto-Space is on and the mode is now TL, and a highlighted cell is
/// not picked instead (Codex P3 post-impl BLOCK 1 and 2). trace, read by
/// running: without the guard in `perform_intent` the `Commit` wrote
/// `ㄍㄚ` then `" "` and armed it, and the highlighted pick wrote 共.
#[test]
fn a_keyless_commit_after_a_switch_across_tps_writes_the_glyphs_unspaced() {
    for (intent, expected) in [
        (
            ComposingKeyIntent::Commit,
            &["commit ㄍㄚ", "list closed", "list closed"][..],
        ),
        (
            ComposingKeyIntent::CommitHighlightedCandidate,
            &["commit ㄍㄚ", "list closed"][..],
        ),
    ] {
        let mut rig = new_tps_rig();
        rig.type_tps("ㄍㄚ");
        rig.surface.selected = Some(0);
        rig.settings.set_choice(&keys::INPUT_MODE, InputMode::Tl);
        assert!(rig.run(intent.clone(), &no_key()));
        assert_eq!(rig.calls(), expected, "{intent:?}");
    }
}

/// Auto-Space off, Annotate in Brackets on.
fn brackets_rig(configure: impl FnOnce(&mut SettingsDocument)) -> Rig {
    configured_rig(false, |settings| {
        settings.set_bool(&keys::OUTPUT_BOTH_SCRIPTS, true);
        configure(settings);
    })
}

/// `INVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS`: with brackets on, a candidate
/// commit that earns a space gets it whatever Auto-Space says.
#[test]
fn brackets_space_a_candidate_commit() {
    let mut rig = brackets_rig(|_| {});
    rig.type_word("gua");
    rig.select_cell("我");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        rig.calls(),
        ["commit 我 (guá)", "list closed", "insert \" \"", "arm"]
    );
}

/// The preedit committed as typed is no bracket unit: plain Auto-Space.
#[test]
fn brackets_leave_the_preedit_unspaced() {
    let mut rig = brackets_rig(|_| {});
    rig.type_word("gua");
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(rig.calls(), ["commit gua", "list closed"]);
}

/// Romanization Only shows no Hanji to annotate, so brackets are off and
/// with them the candidate spacing.
#[test]
fn romanization_only_masks_brackets_and_their_spacing() {
    use taigi_desktop_core::settings::CandidateDisplayMode;

    let mut rig = brackets_rig(|settings| {
        settings.set_choice(
            &keys::CANDIDATE_DISPLAY_MODE,
            CandidateDisplayMode::RomanOnly,
        );
    });
    rig.type_word("gua");
    rig.select_cell("guá");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(rig.calls(), ["commit guá", "list closed"]);
    assert!(!pass_through_may_swap(&comma(), &rig.settings));
}

/// Punctuation on a highlighted cell: the finalized pick takes the bracket
/// spacing, so a half-width mark keeps the space after it and arms it.
#[test]
fn brackets_space_punctuation_after_a_highlighted_pick() {
    let mut rig = brackets_rig(|settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, false);
    });
    rig.type_word("ho");
    rig.select_cell("hó");
    assert!(rig.run(ComposingKeyIntent::CommitThenInsert("?".into()), &no_key()));
    assert_eq!(rig.calls(), ["commit hó (好)? ", "list closed", "arm"]);
}

/// The swap reads the same switch: an armed space takes an attaching mark.
#[test]
fn brackets_keep_the_swap_with_auto_space_off() {
    let mut settings = SettingsDocument::default();
    settings.set_bool(&keys::OUTPUT_BOTH_SCRIPTS, true);
    settings.set_bool(&keys::IS_HANJI_FIRST, false);
    assert!(pass_through_may_consume(
        &comma(),
        &settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    assert!(pass_through_may_swap(&comma(), &settings));

    let mut rig = brackets_rig(|_| {});
    rig.arm_bracket_space();
    rig.surface.can_swap = true;
    assert!(rig.run(ComposingKeyIntent::PassThrough, &comma()));
    assert_eq!(rig.calls(), ["swap \"，\""]);
}

/// D4: desktop TPS commits its Hanji conversion as shown, so a stored
/// brackets switch is inert there — a pick writes the plain Hanji, no space
/// follows the commit, and no swap is offered.
#[test]
fn brackets_are_inert_under_tps() {
    let mut rig = configured_tps_rig(|settings| {
        settings.set_bool(&keys::OUTPUT_BOTH_SCRIPTS, true);
        settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, false);
    });
    rig.type_tps("ㄏㄛˋ");
    rig.pick_first();
    rig.type_tps("ㄌㄤˊ");
    rig.pick_first();
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    // trace (read by running): with brackets on this wrote `好 (ㄏㄛˋ) 人 (ㄌㄤˊ)`.
    assert_eq!(rig.calls(), ["commit 好人", "list closed"]);
    assert!(!pass_through_may_swap(&comma(), &rig.settings));
}

#[test]
fn symbol_may_swap_follows_attaching_punctuation_and_commit_spacing_switches() {
    let mut settings = SettingsDocument::default();
    assert!(!symbol_may_swap("，", &settings));
    assert!(!symbol_may_swap("?", &settings));

    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    assert!(symbol_may_swap("，", &settings));
    assert!(symbol_may_swap("?", &settings));
    assert!(!symbol_may_swap("★", &settings));
    assert!(!symbol_may_swap("}", &settings));
    assert!(!symbol_may_swap("", &settings));

    // Under TPS, auto-space and swaps are exempt (D5).
    settings.set_choice(&keys::INPUT_MODE, InputMode::Tps);
    assert!(!symbol_may_swap("}", &settings));
    assert!(!symbol_may_swap("』", &settings));

    // Idle khinsiann joiner `·` may swap under Hyphen / None, never under Space or TPS.
    settings.set_choice(&keys::INPUT_MODE, InputMode::Tl);
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    settings.set_choice(&keys::SYLLABLE_SEPARATOR, SyllableSeparator::Hyphen);
    assert!(symbol_may_swap("·", &settings));
    settings.set_choice(&keys::SYLLABLE_SEPARATOR, SyllableSeparator::None);
    assert!(symbol_may_swap("·", &settings));
    settings.set_choice(&keys::SYLLABLE_SEPARATOR, SyllableSeparator::Space);
    assert!(!symbol_may_swap("·", &settings));
    settings.set_choice(&keys::SYLLABLE_SEPARATOR, SyllableSeparator::Hyphen);
    settings.set_choice(&keys::INPUT_MODE, InputMode::Tps);
    assert!(!symbol_may_swap("·", &settings));

    // Auto-Space off, Annotate in Brackets on: swaps outside Romanization Only.
    settings.set_choice(&keys::INPUT_MODE, InputMode::Tl);
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, false);
    settings.set_bool(&keys::OUTPUT_BOTH_SCRIPTS, true);
    assert!(symbol_may_swap("，", &settings));
    settings.set_choice(
        &keys::CANDIDATE_DISPLAY_MODE,
        CandidateDisplayMode::RomanOnly,
    );
    assert!(!symbol_may_swap("，", &settings));
}

#[test]
fn composing_key_may_swallow_masks_candidates_when_window_is_disabled() {
    let mut settings = SettingsDocument::default();
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    settings.set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, false);
    let slot_q = KeyEventSnapshot::text("q", KeyModifiers::NONE);
    assert!(
        !composing_key_may_swallow(&slot_q, true, &settings, DesktopPlatform::MacOS),
        "stale list flag must not trigger client cursor IPC when candidate window is off"
    );
    let down = KeyEventSnapshot::navigation(NavigationKey::DownArrow, KeyModifiers::NONE);
    assert!(
        composing_key_may_swallow(&down, true, &settings, DesktopPlatform::MacOS),
        "candidate-requiring navigation commits when candidate window is off"
    );
    settings.set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, true);
    assert!(composing_key_may_swallow(
        &slot_q,
        true,
        &settings,
        DesktopPlatform::MacOS
    ));
    assert!(!composing_key_may_swallow(
        &down,
        true,
        &settings,
        DesktopPlatform::MacOS
    ));
}

#[test]
fn leading_hyphen_then_space_commits_without_candidate_window_or_swap_arm() {
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, true);
        settings.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, true);
    });
    let hyphen = KeyEventSnapshot::text("-", KeyModifiers::NONE);
    assert!(rig.run(ComposingKeyIntent::Input("-".to_owned()), &hyphen));
    assert!(
        rig.list.is_empty(),
        "hyphen-only buffer must not open candidate window"
    );
    assert_eq!(rig.calls(), ["list 0"]);
    rig.surface.calls.clear();

    let bindings = ComposingKeyBindings::from_document(&rig.settings, DesktopPlatform::MacOS);
    let space = KeyEventSnapshot::text(" ", KeyModifiers::NONE);
    let space_intent = ComposingKeyIntent::intent(
        &space,
        rig.manager.composing_state(),
        !rig.list.is_empty(),
        &bindings,
        DesktopPlatform::MacOS,
    );
    assert!(rig.run(space_intent, &space));
    assert_eq!(rig.calls(), ["commit - ", "list closed"]);
    assert!(!rig.manager.is_composing());
}

#[test]
fn tps_leading_hyphen_then_space_commits_hyphen_and_space() {
    let mut rig = configured_tps_rig(|_| {});
    rig.type_tps("-");
    assert!(rig.list.is_empty());
    rig.surface.calls.clear();

    let bindings = ComposingKeyBindings::from_document(&rig.settings, DesktopPlatform::MacOS);
    let space = KeyEventSnapshot::text(" ", KeyModifiers::NONE);
    let space_intent = ComposingKeyIntent::intent(
        &space,
        rig.manager.composing_state(),
        !rig.list.is_empty(),
        &bindings,
        DesktopPlatform::MacOS,
    );
    assert!(rig.run(space_intent, &space));
    assert_eq!(rig.calls(), ["commit - ", "list closed"]);
    assert!(!rig.manager.is_composing());
}

#[test]
fn tps_hyphen_only_commits_and_passes_arrows_and_handles_brackets_and_caret_start_space() {
    // 1. `-` + RightArrow commits `"-"` and passes through to the host.
    let mut rig = configured_tps_rig(|_| {});
    rig.type_tps("-");
    rig.surface.calls.clear();
    let bindings = ComposingKeyBindings::from_document(&rig.settings, DesktopPlatform::MacOS);
    let right = KeyEventSnapshot::navigation(NavigationKey::RightArrow, KeyModifiers::NONE);
    let right_intent = ComposingKeyIntent::intent(
        &right,
        rig.manager.composing_state(),
        !rig.list.is_empty(),
        &bindings,
        DesktopPlatform::MacOS,
    );
    assert!(!rig.run(right_intent, &right));
    assert_eq!(rig.calls(), ["commit -", "list closed"]);
    assert!(!rig.manager.is_composing());
    drop(rig);

    // 2. `-` + LeftArrow commits `"-"` and passes through to the host.
    let mut rig = configured_tps_rig(|_| {});
    rig.type_tps("-");
    rig.surface.calls.clear();
    let bindings = ComposingKeyBindings::from_document(&rig.settings, DesktopPlatform::MacOS);
    let left = KeyEventSnapshot::navigation(NavigationKey::LeftArrow, KeyModifiers::NONE);
    let left_intent = ComposingKeyIntent::intent(
        &left,
        rig.manager.composing_state(),
        !rig.list.is_empty(),
        &bindings,
        DesktopPlatform::MacOS,
    );
    assert!(!rig.run(left_intent, &left));
    assert_eq!(rig.calls(), ["commit -", "list closed"]);
    assert!(!rig.manager.is_composing());
    drop(rig);

    // 3. `-` + `[` commits `"-「"` (full-width under TPS) and consumes the key.
    let mut rig = configured_tps_rig(|_| {});
    rig.type_tps("-");
    rig.surface.calls.clear();
    let bindings = ComposingKeyBindings::from_document(&rig.settings, DesktopPlatform::MacOS);
    let bracket = KeyEventSnapshot::text("[", KeyModifiers::NONE);
    let bracket_intent = ComposingKeyIntent::intent(
        &bracket,
        rig.manager.composing_state(),
        !rig.list.is_empty(),
        &bindings,
        DesktopPlatform::MacOS,
    );
    assert!(rig.run(bracket_intent, &bracket));
    assert_eq!(rig.calls(), ["commit -「", "list closed"]);
    assert!(!rig.manager.is_composing());
    drop(rig);

    // 4. `-` + MoveCaret(Start) + Space still commits `"- "`.
    let mut rig = configured_tps_rig(|_| {});
    rig.type_tps("-");
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::Start),
        &no_key()
    ));
    assert_eq!(rig.manager.display_caret_utf16(), 0);
    rig.surface.calls.clear();
    let bindings = ComposingKeyBindings::from_document(&rig.settings, DesktopPlatform::MacOS);
    let space = KeyEventSnapshot::text(" ", KeyModifiers::NONE);
    let space_intent = ComposingKeyIntent::intent(
        &space,
        rig.manager.composing_state(),
        !rig.list.is_empty(),
        &bindings,
        DesktopPlatform::MacOS,
    );
    assert!(rig.run(space_intent, &space));
    assert_eq!(rig.calls(), ["commit - ", "list closed"]);
    assert!(!rig.manager.is_composing());
    drop(rig);

    // 5. `--` + `ㄚ` keeps LeftArrow as MoveCaret, then Backspace to `--` lets RightArrow commit.
    let mut rig = configured_tps_rig(|_| {});
    rig.type_tps("--ㄚ");
    assert!(!rig.manager.is_hyphen_only());
    let bindings = ComposingKeyBindings::from_document(&rig.settings, DesktopPlatform::MacOS);
    let left_intent = ComposingKeyIntent::intent(
        &left,
        rig.manager.composing_state(),
        !rig.list.is_empty(),
        &bindings,
        DesktopPlatform::MacOS,
    );
    assert_eq!(
        left_intent,
        ComposingKeyIntent::MoveCaret(CaretDirection::Left)
    );
    assert!(rig.run(left_intent, &left));
    assert!(rig.manager.is_composing());
    assert_eq!(rig.manager.display_caret_utf16(), 2);

    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::End),
        &no_key()
    ));
    assert!(rig.run(ComposingKeyIntent::DeleteBackward, &no_key()));
    assert_eq!(rig.manager.raw_input(), "--");
    assert!(rig.manager.is_hyphen_only());
    rig.surface.calls.clear();
    let right_intent = ComposingKeyIntent::intent(
        &right,
        rig.manager.composing_state(),
        !rig.list.is_empty(),
        &bindings,
        DesktopPlatform::MacOS,
    );
    assert!(!rig.run(right_intent, &right));
    assert_eq!(rig.calls(), ["commit --", "list closed"]);
    assert!(!rig.manager.is_composing());
}

#[test]
fn leading_double_dash_then_ah_composes_in_buffer_without_duplicating() {
    let mut rig = configured_rig(false, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, true);
        settings.set_bool(&keys::IS_KAUTIAN_ENABLED, true);
        settings.set_bool(&keys::IS_KHINSIANN_IN_HANJI_ENABLED, true);
    });
    rig.type_word("--ah");
    assert!(rig.manager.is_composing());
    assert_eq!(rig.manager.raw_input(), "--ah");
    assert_eq!(rig.manager.display_text(), "--ah");
    assert!(
        rig.list.cells().iter().all(|c| !c.text.contains("----")),
        "must not duplicate leading --: {:?}",
        rig.list.cells()
    );
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(rig.calls(), ["commit --ah", "list closed"]);
}

// INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
#[test]
fn idle_bare_space_swallows_armed_auto_space_without_rearming() {
    let space = KeyEventSnapshot::text(" ", KeyModifiers::NONE);
    let shift_space = KeyEventSnapshot::text(" ", KeyModifiers::SHIFT);
    let ctrl_space = KeyEventSnapshot::chord(Some(" "), " ", KeyModifiers::CONTROL);

    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swallow = true;
    assert!(pass_through_may_swap(&space, &rig.settings));
    assert!(!pass_through_may_swap(&shift_space, &rig.settings));
    assert!(!pass_through_may_swap(&ctrl_space, &rig.settings));

    assert!(rig.run(ComposingKeyIntent::PassThrough, &space));
    assert!(
        rig.calls().is_empty(),
        "swallow handled without surface delete"
    );

    // Surface refuses (unarmed / caret moved / non-space before caret): passes through.
    rig.surface.calls.clear();
    rig.surface.can_swallow = false;
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &space));
    assert!(rig.calls().is_empty());

    // Remapped space refused by swallow falls through to external insert.
    rig.surface.calls.clear();
    assert!(rig.run(ComposingKeyIntent::PassThrough, &remapped(space.clone())));
    assert_eq!(rig.calls(), ["insert \" \""]);

    // Shift+Space and Ctrl+Space never trigger swallow, even when armed.
    rig.surface.calls.clear();
    rig.surface.can_swallow = true;
    assert!(!pass_through_may_consume(
        &shift_space,
        &rig.settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    assert!(!pass_through_may_consume(
        &ctrl_space,
        &rig.settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &shift_space));
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &ctrl_space));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());
}

// INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
#[test]
fn brackets_swallow_idle_space_with_auto_space_off_except_under_roman_only() {
    let space = KeyEventSnapshot::text(" ", KeyModifiers::NONE);

    let mut rig = brackets_rig(|_| {});
    rig.arm_bracket_space();
    rig.surface.can_swallow = true;
    assert!(pass_through_may_consume(
        &space,
        &rig.settings,
        ArmedAutoSpace::SwallowOnly
    ));
    assert!(pass_through_may_swap(&space, &rig.settings));
    assert!(rig.run(ComposingKeyIntent::PassThrough, &space));
    assert!(rig.calls().is_empty());
    drop(rig);

    // Romanization Only masks Annotate in Brackets, so spacing and swallow are off.
    let mut roman_only = brackets_rig(|settings| {
        settings.set_choice(
            &keys::CANDIDATE_DISPLAY_MODE,
            CandidateDisplayMode::RomanOnly,
        );
    });
    roman_only.surface.can_swallow = true;
    assert!(!pass_through_may_consume(
        &space,
        &roman_only.settings,
        ArmedAutoSpace::SwapAndSwallow
    ));
    assert!(!pass_through_may_swap(&space, &roman_only.settings));
    assert!(!roman_only.run(ComposingKeyIntent::PassThrough, &space));
    assert!(roman_only.calls().is_empty(), "{:?}", roman_only.calls());
}

// INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
#[test]
fn leading_hyphen_commits_swallow_preceding_space_across_commit_paths() {
    // 1. Candidate pick (`--ah` → `--ah` + trailing auto space + re-arm).
    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swallow_composing = true;
    rig.type_word("--ah");
    rig.select_cell("--ah");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        rig.calls(),
        ["swallow_commit --ah", "list closed", "insert \" \"", "arm"]
    );
    drop(rig);

    // 2. `-siann` roman + `--tngkhi` Hanji under Hanji-first + khinsiann-in-Hanji.
    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swallow_composing = true;
    rig.type_word("-siann");
    rig.select_cell("-siann");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        rig.calls(),
        [
            "swallow_commit -siann",
            "list closed",
            "insert \" \"",
            "arm"
        ]
    );
    drop(rig);

    // 2b. Untyped leading hyphens: candidate pick `--ah` from `ah` and `--tńg-去` from `tngkhi`.
    let mut untyped_rig = new_rig(true);
    untyped_rig.arm_roman_space();
    untyped_rig.surface.can_swallow_composing = true;
    untyped_rig.type_word("ah");
    untyped_rig.select_cell("--ah");
    assert!(untyped_rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        untyped_rig.calls(),
        ["swallow_commit --ah", "list closed", "insert \" \"", "arm"]
    );
    drop(untyped_rig);

    let mut untyped_hanji_rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, true);
        settings.set_bool(&keys::IS_KAUTIAN_ENABLED, true);
        settings.set_bool(&keys::IS_KHINSIANN_IN_HANJI_ENABLED, true);
    });
    untyped_hanji_rig.arm_roman_space();
    untyped_hanji_rig.surface.can_swallow_composing = true;
    untyped_hanji_rig.type_word("tngkhi");
    untyped_hanji_rig.select_cell("--tńg-去");
    assert!(untyped_hanji_rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        untyped_hanji_rig.calls(),
        ["swallow_commit --tńg-去", "list closed"]
    );
    drop(untyped_hanji_rig);

    let mut hanji_rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, true);
        settings.set_bool(&keys::IS_KAUTIAN_ENABLED, true);
        settings.set_bool(&keys::IS_KHINSIANN_IN_HANJI_ENABLED, true);
    });
    hanji_rig.arm_roman_space();
    hanji_rig.surface.can_swallow_composing = true;
    hanji_rig.type_word("--tngkhi");
    hanji_rig.select_cell("--轉-去");
    assert!(hanji_rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(hanji_rig.calls(), ["swallow_commit --轉-去", "list closed"]);
    drop(hanji_rig);

    // 3. Raw Enter (`--ah`, `-`, `--`).
    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swallow_composing = true;
    rig.type_word("--ah");
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        rig.calls(),
        ["swallow_commit --ah", "list closed", "insert \" \"", "arm"]
    );
    drop(rig);

    for bare in ["-", "--"] {
        let mut rig = new_rig(true);
        rig.arm_roman_space();
        rig.surface.can_swallow_composing = true;
        rig.type_word(bare);
        assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
        assert_eq!(
            rig.calls(),
            [format!("swallow_commit {bare}"), "list closed".to_owned()]
        );
    }

    // 4. Mid-composition punctuation (half-width `.` under Roman-first, full-width `。` under Hanji-first).
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, false);
    });
    rig.arm_roman_space();
    rig.surface.can_swallow_composing = true;
    rig.type_word("--ah");
    assert!(rig.run(
        ComposingKeyIntent::CommitThenInsert(".".to_owned()),
        &KeyEventSnapshot::text(".", KeyModifiers::NONE)
    ));
    assert_eq!(rig.calls(), ["swallow_commit --ah. ", "list closed", "arm"]);
    drop(rig);

    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swallow_composing = true;
    rig.type_word("--ah");
    assert!(rig.run(
        ComposingKeyIntent::CommitThenInsert(".".to_owned()),
        &KeyEventSnapshot::text(".", KeyModifiers::NONE)
    ));
    assert_eq!(rig.calls(), ["swallow_commit --ah。", "list closed"]);
    drop(rig);

    // 5. Desktop TPS hyphen-only Space (`-` + Space): TPS is exempt from auto-space (D5).
    let mut tps = configured_tps_rig(|_| {});
    tps.surface.can_swallow_composing = true;
    tps.type_tps("-");
    let tps_bindings = ComposingKeyBindings::from_document(&tps.settings, DesktopPlatform::MacOS);
    let space = KeyEventSnapshot::text(" ", KeyModifiers::NONE);
    let space_intent = ComposingKeyIntent::intent(
        &space,
        tps.manager.composing_state(),
        !tps.list.is_empty(),
        &tps_bindings,
        DesktopPlatform::MacOS,
    );
    assert!(tps.run(space_intent, &space));
    assert_eq!(tps.calls(), ["commit - ", "list closed"]);
    drop(tps);

    // 6. Brackets ON with Auto-Space OFF still swallows candidate/raw leading-hyphen commits.
    let mut brackets = brackets_rig(|_| {});
    brackets.arm_bracket_space();
    brackets.surface.can_swallow_composing = true;
    brackets.type_word("--ah");
    brackets.select_cell("--ah");
    assert!(brackets.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        brackets.calls(),
        ["swallow_commit --ah", "list closed", "insert \" \"", "arm"]
    );
}

// INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
#[test]
fn leading_hyphen_partial_nail_swallows_once_on_finalize_and_edits_preserve_space() {
    // Partial nail (`--tngkhi` → pick `--tńg` then `khì`): nail must NOT swallow, finalize MUST swallow once.
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HANJI_FIRST, false);
    });
    rig.arm_roman_space();
    rig.surface.can_swallow_composing = true;
    rig.type_word("--tngkhi");
    rig.select_cell("--tńg");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert!(rig.manager.is_composing());
    assert!(
        !rig.calls().iter().any(|c| c.contains("commit")),
        "nail must not commit or swallow: {:?}",
        rig.calls()
    );
    rig.surface.calls.clear();
    rig.select_cell("khì");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        rig.calls(),
        [
            "swallow_commit --tńg-khì",
            "list closed",
            "insert \" \"",
            "arm"
        ]
    );
    drop(rig);

    // Deleting leading `-` inside buffer keeps preceding space on commit.
    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swallow_composing = true;
    rig.type_word("-tai");
    // Move to start, insert? Wait: move left 3 chars (past `i`, `a`, `t`, after `-`), delete `-`.
    for _ in 0..3 {
        assert!(rig.run(
            ComposingKeyIntent::MoveCaret(CaretDirection::Left),
            &no_key()
        ));
    }
    assert!(rig.run(ComposingKeyIntent::DeleteBackward, &no_key()));
    assert_eq!(rig.manager.raw_input(), "tai");
    rig.surface.calls.clear();
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        rig.calls(),
        ["commit tai", "list closed", "insert \" \"", "arm"]
    );
    drop(rig);

    // Cross-TPS mode change commit never swallows preceding space.
    let mut rig = new_rig(true);
    rig.arm_roman_space();
    rig.surface.can_swallow_composing = true;
    rig.type_word("--ah");
    rig.settings.set_choice(&keys::INPUT_MODE, InputMode::Tps);
    assert!(rig.run(
        ComposingKeyIntent::TpsKey("ㄏ".to_owned()),
        &KeyEventSnapshot::text("c", KeyModifiers::NONE)
    ));
    assert!(
        rig.calls().contains(&"commit --ah"),
        "mode-change commit must not swallow: {:?}",
        rig.calls()
    );
    assert!(!rig.calls().contains(&"swallow_commit --ah"));
}

// INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
#[test]
fn leading_hyphen_swallow_respects_syllable_separator_and_key_gate() {
    use taigi_desktop_core::settings::SyllableSeparator;

    // SyllableSeparator::None → `·ah` does not start with `-`, so it preserves preceding space;
    // raw `--ah` still swallows.
    let mut none_sep = configured_rig(true, |settings| {
        settings.set_choice(&keys::SYLLABLE_SEPARATOR, SyllableSeparator::None);
    });
    none_sep.arm_roman_space();
    none_sep.surface.can_swallow_composing = true;
    none_sep.type_word("--ah");
    none_sep.select_cell("·ah");
    assert!(none_sep.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        none_sep.calls(),
        ["commit ·ah", "list closed", "insert \" \"", "arm"]
    );
    drop(none_sep);

    let mut none_raw = configured_rig(true, |settings| {
        settings.set_choice(&keys::SYLLABLE_SEPARATOR, SyllableSeparator::None);
    });
    none_raw.arm_roman_space();
    none_raw.surface.can_swallow_composing = true;
    none_raw.type_word("--ah");
    assert!(none_raw.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        none_raw.calls(),
        ["swallow_commit --ah", "list closed", "insert \" \"", "arm"]
    );
    drop(none_raw);

    // SyllableSeparator::Space → `·ah` preserves preceding space; raw `--ah` still swallows.
    let mut space_sep = configured_rig(true, |settings| {
        settings.set_choice(&keys::SYLLABLE_SEPARATOR, SyllableSeparator::Space);
    });
    space_sep.arm_roman_space();
    space_sep.surface.can_swallow_composing = true;
    space_sep.type_word("--ah");
    space_sep.select_cell("·ah");
    assert!(space_sep.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        space_sep.calls(),
        ["commit ·ah", "list closed", "insert \" \"", "arm"]
    );
    drop(space_sep);

    let mut space_raw = configured_rig(true, |settings| {
        settings.set_choice(&keys::SYLLABLE_SEPARATOR, SyllableSeparator::Space);
    });
    space_raw.arm_roman_space();
    space_raw.surface.can_swallow_composing = true;
    space_raw.type_word("--ah");
    assert!(space_raw.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        space_raw.calls(),
        ["swallow_commit --ah", "list closed", "insert \" \"", "arm"]
    );
    drop(space_raw);

    // composing_key_may_swallow truth table.
    let mut settings = SettingsDocument::default();
    let enter = KeyEventSnapshot::text("\r", KeyModifiers::NONE);
    let space = KeyEventSnapshot::text(" ", KeyModifiers::NONE);
    let question = KeyEventSnapshot::text("?", KeyModifiers::SHIFT);
    let letter_a = KeyEventSnapshot::text("a", KeyModifiers::NONE);
    let backspace = KeyEventSnapshot::text("\u{7F}", KeyModifiers::NONE);
    let esc = KeyEventSnapshot::text("\u{1B}", KeyModifiers::NONE);
    let down = KeyEventSnapshot::navigation(NavigationKey::DownArrow, KeyModifiers::NONE);
    let slot_one = KeyEventSnapshot::text("1", KeyModifiers::NONE);

    assert!(!composing_key_may_swallow(
        &enter,
        false,
        &settings,
        DesktopPlatform::MacOS
    ));
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    assert!(composing_key_may_swallow(
        &enter,
        false,
        &settings,
        DesktopPlatform::MacOS
    ));
    assert!(composing_key_may_swallow(
        &enter,
        true,
        &settings,
        DesktopPlatform::MacOS
    ));
    assert!(composing_key_may_swallow(
        &space,
        true,
        &settings,
        DesktopPlatform::MacOS
    ));
    assert!(composing_key_may_swallow(
        &question,
        false,
        &settings,
        DesktopPlatform::MacOS
    ));
    let mut telex_settings = settings.clone();
    telex_settings.set_choice(
        &keys::TONE_INPUT_SCHEME,
        taigi_desktop_core::keys::ToneInputScheme::Telex,
    );
    assert!(composing_key_may_swallow(
        &slot_one,
        true,
        &telex_settings,
        DesktopPlatform::MacOS
    ));
    assert!(!composing_key_may_swallow(
        &letter_a,
        false,
        &settings,
        DesktopPlatform::MacOS
    ));
    assert!(!composing_key_may_swallow(
        &backspace,
        false,
        &settings,
        DesktopPlatform::MacOS
    ));
    assert!(!composing_key_may_swallow(
        &esc,
        false,
        &settings,
        DesktopPlatform::MacOS
    ));
    assert!(!composing_key_may_swallow(
        &down,
        true,
        &settings,
        DesktopPlatform::MacOS
    ));
    settings.set_choice(&keys::INPUT_MODE, InputMode::Tps);
    assert!(!composing_key_may_swallow(
        &space,
        false,
        &settings,
        DesktopPlatform::MacOS
    ));
    let right = KeyEventSnapshot::navigation(NavigationKey::RightArrow, KeyModifiers::NONE);
    assert!(!composing_key_may_swallow(
        &right,
        false,
        &settings,
        DesktopPlatform::MacOS
    ));
    assert!(!composing_key_may_swallow(
        &down,
        true,
        &settings,
        DesktopPlatform::MacOS
    ));
}

#[test]
fn han_lo_prepend_swallow_bracket_preservation_char_after_and_tps_exemption() {
    let cursor = |before: &str, after: &str, caret_matches: bool, can_delete: bool| {
        Some(HostCursorContext {
            availability: HostContextAvailability::HostContextAvailable as i32,
            caret_matches_arm: caret_matches,
            char_before: before.to_owned(),
            char_after: after.to_owned(),
            can_delete_surrounding: can_delete,
        })
    };

    // Han-Lo prepend: 我| + guá -> " guá", á| + 我 -> " 我".
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    });
    rig.surface.host_cursor = cursor("我", "", false, false);
    rig.type_word("gua2");
    assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        rig.calls(),
        ["commit  guá", "list closed", "insert \" \"", "arm"]
    );
    rig.surface.host_cursor = cursor("á", "", false, false);
    rig.type_word("gua");
    rig.select_cell("我");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(rig.calls(), ["commit  我", "list closed"]);
    drop(rig);

    // RomanSpace + Hanji swallow: OFF swallows; ON keeps the space.
    let mut off = new_rig(true);
    off.arm_roman_space();
    off.surface.can_swallow_composing = true;
    off.type_word("gua");
    off.select_cell("我");
    assert!(off.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(off.calls(), ["swallow_commit 我", "list closed"]);
    drop(off);

    let mut on = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    });
    on.arm_roman_space();
    on.surface.can_swallow_composing = true;
    on.type_word("gua");
    on.select_cell("我");
    assert!(on.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(on.calls(), ["commit 我", "list closed"]);
    drop(on);

    // BracketSpace never swallows before Hanji even with Han-Lo OFF.
    let mut brackets = brackets_rig(|_| {});
    brackets.arm_bracket_space();
    brackets.surface.can_swallow_composing = true;
    brackets.type_word("gua");
    brackets.select_cell("我");
    assert!(brackets.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        brackets.calls(),
        ["commit 我 (guá)", "list closed", "insert \" \"", "arm"]
    );
    drop(brackets);

    // char_after suppresses trailing space before space, NBSP, or attaching punct.
    for after in [" ", "\u{00A0}", ","] {
        let mut rig = new_rig(true);
        rig.surface.host_cursor = cursor("", after, false, true);
        rig.type_word("gua2");
        assert!(rig.run(ComposingKeyIntent::Commit, &no_key()));
        assert_eq!(
            rig.calls(),
            ["commit guá", "list closed"],
            "after={after:?}"
        );
    }

    // TPS masks all three auto-space switches off.
    let tps = configured_tps_rig(|settings| {
        settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
        settings.set_bool(&keys::IS_HAN_LO_IN_WORD_HYPHEN_ENABLED, true);
    });
    assert!(!tps.settings.effective_auto_space());
    assert!(!tps.settings.effective_han_lo_auto_space());
    assert!(!tps.settings.effective_han_lo_in_word_hyphen());
    assert!(!spaces_candidate_commits(&tps.settings));
}

/// The flash under a romanization: each key the composition took, and only
/// while the mini keyboard is wanted.
#[test]
fn a_romanization_key_flashes_its_cap_only_while_the_panel_is_wanted() {
    for (is_shown, expected) in [
        (false, vec![]),
        // trace: `g` is row 2 cap 4 (a s d f g), `7` row 0 cap 6.
        (
            true,
            vec![
                TpsKeyCapIndex { row: 2, cap: 4 },
                TpsKeyCapIndex { row: 0, cap: 6 },
            ],
        ),
    ] {
        let mut rig = new_rig(true);
        rig.settings.set_bool(&keys::TPS_KEYBOARD_SHOWN, is_shown);
        for key in ["g", "7"] {
            assert!(rig.run(ComposingKeyIntent::Input(key.to_owned()), &no_key()));
        }
        assert_eq!(rig.surface.typed_tps_caps, expected);
    }
}

#[test]
fn idle_alphanumeric_prepend_gates_and_executes_without_arming_trailing_space() {
    use taigi_desktop_core::keys::ToneInputScheme;

    let key = |ch: &str| KeyEventSnapshot::text(ch, KeyModifiers::NONE);
    let cursor = |before: &str| {
        Some(HostCursorContext {
            availability: HostContextAvailability::HostContextAvailable as i32,
            caret_matches_arm: false,
            char_before: before.to_owned(),
            char_after: String::new(),
            can_delete_surrounding: true,
        })
    };

    // Gate truth table: `pass_through_may_prepend` / `pass_through_may_consume`.
    let mut settings = SettingsDocument::default();
    settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
    settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    // Standard: `q` starts composition (false), digits, non-ASCII Latin, and Hanji pass through (true).
    assert!(!pass_through_may_prepend(&key("q"), &settings));
    assert!(pass_through_may_prepend(&key("1"), &settings));
    assert!(pass_through_may_prepend(&key("箍"), &settings));
    assert!(pass_through_may_consume(
        &key("1"),
        &settings,
        ArmedAutoSpace::None
    ));
    assert!(pass_through_may_consume(
        &key("箍"),
        &settings,
        ArmedAutoSpace::None
    ));
    assert!(pass_through_may_prepend(&key("é"), &settings));
    assert!(!pass_through_may_prepend(&key("５"), &settings));
    assert!(!pass_through_may_prepend(&key("a"), &settings));
    assert!(!pass_through_may_prepend(
        &KeyEventSnapshot::chord(None, "q", KeyModifiers::CONTROL),
        &settings
    ));
    // Telex: tone keys `q`/`w`/`Q`, digits, and Hanji pass through and may prepend.
    settings.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Telex);
    for ch in ["q", "w", "Q", "1", "箍"] {
        assert!(pass_through_may_prepend(&key(ch), &settings), "{ch}");
        assert!(
            pass_through_may_consume(&key(ch), &settings, ArmedAutoSpace::None),
            "{ch}"
        );
    }
    assert!(!pass_through_may_prepend(&key("a"), &settings));
    // Han-Lo OFF and TPS never prepend.
    settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, false);
    assert!(!pass_through_may_prepend(&key("q"), &settings));
    assert!(!pass_through_may_prepend(&key("1"), &settings));
    assert!(!pass_through_may_prepend(&key("箍"), &settings));
    settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    settings.set_choice(&keys::INPUT_MODE, InputMode::Tps);
    assert!(!pass_through_may_prepend(&key("q"), &settings));
    assert!(!pass_through_may_prepend(&key("1"), &settings));
    assert!(!pass_through_may_prepend(&key("箍"), &settings));

    // Execution: 我 + q -> " q" (no arm), then w -> unhandled.
    let mut rig = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
        settings.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Telex);
    });
    rig.surface.host_cursor = cursor("我");
    assert!(rig.run(ComposingKeyIntent::PassThrough, &key("q")));
    assert_eq!(rig.calls(), ["insert \" q\""]);
    rig.surface.calls.clear();
    rig.surface.host_cursor = cursor("q");
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &key("w")));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());

    // Execution: 我 + 1 -> " 1", then 0 -> unhandled.
    rig.surface.host_cursor = cursor("我");
    assert!(rig.run(ComposingKeyIntent::PassThrough, &key("1")));
    assert_eq!(rig.calls(), ["insert \" 1\""]);
    rig.surface.calls.clear();
    rig.surface.host_cursor = cursor("1");
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &key("0")));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());

    // Execution: 0| + idle PassThrough Hanji "箍" -> " 箍"; 我| + "箍" -> unhandled.
    rig.surface.host_cursor = cursor("0");
    assert!(rig.run(ComposingKeyIntent::PassThrough, &key("箍")));
    assert_eq!(rig.calls(), ["insert \" 箍\""]);
    rig.surface.calls.clear();
    rig.surface.host_cursor = cursor("我");
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &key("箍")));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());

    // Execution: 0| + commit Hanji "我" under Han-Lo ON -> " 我".
    rig.surface.calls.clear();
    rig.surface.host_cursor = cursor("0");
    rig.type_word("gua");
    rig.select_cell("我");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(rig.calls(), ["commit  我", "list closed"]);
    rig.surface.calls.clear();

    // Remapped key: 我 + remapped q -> " q"; q + remapped q -> "q".
    rig.surface.host_cursor = cursor("我");
    assert!(rig.run(ComposingKeyIntent::PassThrough, &remapped(key("q"))));
    assert_eq!(rig.calls(), ["insert \" q\""]);
    rig.surface.calls.clear();
    rig.surface.host_cursor = cursor("q");
    assert!(rig.run(ComposingKeyIntent::PassThrough, &remapped(key("q"))));
    assert_eq!(rig.calls(), ["insert \"q\""]);
    rig.surface.calls.clear();

    // Unavailable host falls back to BareHanji once; Selection suppresses prepend.
    rig.surface.host_cursor = cursor("我");
    rig.type_word("gua");
    rig.select_cell("我");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    rig.surface.calls.clear();
    rig.surface.host_cursor = Some(HostCursorContext {
        availability: HostContextAvailability::HostContextUnavailable as i32,
        ..HostCursorContext::default()
    });
    assert!(rig.run(ComposingKeyIntent::PassThrough, &key("q")));
    assert_eq!(rig.calls(), ["insert \" q\""]);
    rig.surface.calls.clear();
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &key("w")));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());

    rig.surface.host_cursor = cursor("我");
    rig.type_word("gua");
    rig.select_cell("我");
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    rig.surface.calls.clear();
    rig.surface.host_cursor = Some(HostCursorContext {
        availability: HostContextAvailability::HostContextSelection as i32,
        ..HostCursorContext::default()
    });
    assert!(!rig.run(ComposingKeyIntent::PassThrough, &key("q")));
    assert!(rig.calls().is_empty(), "{:?}", rig.calls());
    drop(rig);

    // (ON, OFF) and TPS never prepend even after Hanji or digits.
    let mut off = new_rig(true);
    off.surface.host_cursor = cursor("我");
    assert!(!off.run(ComposingKeyIntent::PassThrough, &key("1")));
    assert!(off.calls().is_empty(), "{:?}", off.calls());
    off.surface.host_cursor = cursor("0");
    off.type_word("gua");
    off.select_cell("我");
    assert!(off.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(off.calls(), ["commit 我", "list closed"]);
    drop(off);

    let mut tps = configured_tps_rig(|settings| {
        settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    });
    tps.surface.host_cursor = cursor("我");
    assert!(!tps.run(ComposingKeyIntent::PassThrough, &key("1")));
    assert!(tps.calls().is_empty(), "{:?}", tps.calls());
}

#[test]
fn tps_direct_candidate_window_lists_sentence_candidates_and_obeys_master_toggle() {
    let mut rig = configured_tps_rig(|settings| {
        settings.set_bool(&keys::IS_TPS_DIRECT_CANDIDATE_WINDOW_ENABLED, true);
    });
    rig.type_tps("ㄏㄛˋ");
    assert!(
        !rig.list.is_empty(),
        "typing TPS glyphs opens the candidate list directly"
    );

    // Typing a multi-word TPS sequence produces a whole-sentence candidate
    // (ListShape::Sentence), matching TL / POJ rather than on-demand TPS's
    // single-word ListShape::Word.
    rig.type_tps("ㄌㄤˊㄏㄛˋ");
    assert!(!rig.list.is_empty());
    let first = rig.list.resolve(0, false).expect("slot 0 candidate").0;
    assert_eq!(
        first.syllable_count, 3,
        "slot 0 should cover all 3 syllables as a whole-sentence candidate, got {:?}",
        first
    );
    let whole_sentence = first.display_text.clone();

    // Moving the caret refreshes the caret-scoped sentence list in direct mode.
    rig.surface.calls.clear();
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::Left),
        &no_key()
    ));
    assert!(
        !rig.list.is_empty(),
        "caret move refreshes the candidate list in direct mode"
    );

    // Deleting backward refreshes instead of closing.
    rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::End),
        &no_key(),
    );
    assert!(rig.run(ComposingKeyIntent::DeleteBackward, &no_key()));
    assert!(
        !rig.list.is_empty(),
        "delete backward refreshes the candidate list in direct mode"
    );

    // Re-complete the last syllable and confirm highlighted cell 0 (whole sentence): commits and closes.
    rig.type_tps("ˋ");
    rig.surface.selected = Some(0);
    rig.surface.calls.clear();
    assert!(rig.run(ComposingKeyIntent::CommitHighlightedCandidate, &no_key()));
    assert_eq!(
        rig.calls(),
        [format!("commit {whole_sentence}"), "list closed".to_owned()]
    );
    assert!(rig.list.is_empty());
    drop(rig);

    // With candidateWindowEnabled OFF, direct mode does not open a list.
    let mut suppressed = configured_tps_rig(|settings| {
        settings.set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, false);
        settings.set_bool(&keys::IS_TPS_DIRECT_CANDIDATE_WINDOW_ENABLED, true);
    });
    suppressed.type_tps("ㄏㄛˋ");
    assert!(suppressed.list.is_empty());
}

#[test]
fn tps_direct_candidate_window_off_preserves_original_tps_behavior() {
    let mut rig = configured_tps_rig(|settings| {
        settings.set_bool(&keys::IS_TPS_DIRECT_CANDIDATE_WINDOW_ENABLED, false);
    });
    assert!(rig.settings.engine_settings().is_hanji_conversion_enabled);
    rig.type_tps("ㄏㄛˋㄌㄤˊㄏㄛˋ");
    assert!(
        rig.list.is_empty(),
        "on-demand TPS must not open the candidate list while typing"
    );

    // Opening on demand lists single-word candidates for the word before the caret (ListShape::Word).
    rig.open_window();
    let first = rig.list.resolve(0, false).expect("slot 0 candidate").0;
    assert_eq!(
        first.display_text, "好",
        "on-demand TPS keeps single-word ListShape::Word candidates for the last word"
    );
    assert_eq!(first.syllable_count, 1);

    // Moving the caret still closes the on-demand list.
    assert!(rig.run(
        ComposingKeyIntent::MoveCaret(CaretDirection::Left),
        &no_key()
    ));
    assert!(
        rig.list.is_empty(),
        "on-demand TPS closes the candidate list on caret move"
    );
}

#[test]
fn digit_before_roman_commit_and_mid_composition_han_lo_digit_insert() {
    use taigi_desktop_core::keys::ToneInputScheme;

    let cursor = |before: &str| {
        Some(HostCursorContext {
            availability: HostContextAvailability::HostContextAvailable as i32,
            caret_matches_arm: false,
            char_before: before.to_owned(),
            char_after: String::new(),
            can_delete_surrounding: true,
        })
    };

    // (ON, OFF, *): 0| + Roman commit prepends; 0| + Hanji commit does not.
    let mut on_off = new_rig(true);
    on_off.surface.host_cursor = cursor("0");
    on_off.type_word("gua2");
    assert!(on_off.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        on_off.calls(),
        ["commit  guá", "list closed", "insert \" \"", "arm"]
    );
    on_off.surface.calls.clear();
    on_off.surface.host_cursor = cursor("0");
    on_off.type_word("gua");
    on_off.select_cell("我");
    assert!(on_off.run(ComposingKeyIntent::CommitAlternateScript, &no_key()));
    assert_eq!(
        on_off.calls(),
        ["commit  guá", "list closed", "insert \" \"", "arm"]
    );
    drop(on_off);

    // (ON, ON, *): 0| + Roman commit prepends.
    let mut on_on = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    });
    on_on.surface.host_cursor = cursor("0");
    on_on.type_word("gua2");
    assert!(on_on.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(
        on_on.calls(),
        ["commit  guá", "list closed", "insert \" \"", "arm"]
    );
    on_on.surface.calls.clear();
    on_on.surface.host_cursor = cursor("0");
    on_on.type_word("gua");
    on_on.select_cell("我");
    assert!(on_on.run(ComposingKeyIntent::CommitAlternateScript, &no_key()));
    assert_eq!(
        on_on.calls(),
        ["commit  guá", "list closed", "insert \" \"", "arm"]
    );
    drop(on_on);

    // (OFF, *, *) and TPS do not prepend before Roman commits after a digit.
    let mut off = new_rig(false);
    off.surface.host_cursor = cursor("0");
    off.type_word("gua2");
    assert!(off.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(off.calls(), ["commit guá", "list closed"]);
    drop(off);

    let mut tps = configured_tps_rig(|settings| {
        settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true);
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
    });
    tps.surface.host_cursor = cursor("0");
    tps.type_word("gua2");
    assert!(tps.run(ComposingKeyIntent::Commit, &no_key()));
    assert_eq!(tps.calls(), ["commit guá", "list closed"]);
    drop(tps);

    // Mid-composition Telex: gua (我) + CommitThenInsert("0") spaces under (ON, ON, *) only.
    let mut telex_on = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
        settings.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Telex);
    });
    telex_on.surface.host_cursor = cursor("");
    telex_on.type_word("gua");
    telex_on.select_cell("我");
    assert!(telex_on.run(
        ComposingKeyIntent::CommitThenInsert("0".to_owned()),
        &no_key()
    ));
    assert_eq!(telex_on.calls(), ["commit 我 0", "list closed"]);
    drop(telex_on);

    let mut telex_off = configured_rig(true, |settings| {
        settings.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, false);
        settings.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Telex);
    });
    telex_off.surface.host_cursor = cursor("");
    telex_off.type_word("gua");
    telex_off.select_cell("我");
    assert!(telex_off.run(
        ComposingKeyIntent::CommitThenInsert("0".to_owned()),
        &no_key()
    ));
    assert_eq!(telex_off.calls(), ["commit 我0", "list closed"]);
}
