//! What one key does through the whole Linux session path —
//! `process_raw_key` over a runtime on the repo's real dictionaries — pinned
//! before the key-intent executor moves into `taigi-desktop-core`
//! (maintainability roadmap R3(c)). Every expected value here was read by
//! running HEAD, not derived.
//!
//! Hermetic: nothing is learned (the data directory cannot be created), so a
//! commit never reorders a later test's list; and the tests take one lock,
//! because the lexicon and the engine's user data are one per process.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use taigi_desktop_core::composing::ContextToken;
use taigi_desktop_core::keys::CandidateNavigation;
use taigi_desktop_core::settings::{keys, CandidateLayout, SettingChoice};
use taigi_desktop_storage::SettingsFileStore;
use taigi_linux_core::session::{
    begin_session, click_from_panel, end_session, navigate_from_panel, process_raw_key,
    set_capabilities, set_surrounding_text, EngineState, SurroundingCursor,
};
use taigi_linux_core::{new_engine_state, route_list, Emit, LookupTableContent, Runtime};
use taigi_linux_platform::key_translation::state;
use taigi_linux_platform::{RawKeyEvent, UserDirectories};

const SPACE: u32 = 0x20;
const COMMA: u32 = 0x2c;
const PERIOD: u32 = 0x2e;
const RETURN: u32 = 0xff0d;
const ESCAPE: u32 = 0xff1b;
const BACKSPACE: u32 = 0xff08;
const HOME: u32 = 0xff50;
const LEFT: u32 = 0xff51;
/// `IBUS_CAP_SURROUNDING_TEXT`.
const CAP_SURROUNDING_TEXT: u32 = 1 << 5;

/// A session over the real dictionaries with auto-space on or off, and a
/// client that can (or cannot) delete surrounding text.
struct Session {
    _directory: tempfile::TempDir,
    runtime: Runtime,
    token: ContextToken,
    state: EngineState,
}

/// Ends the composition like a focus-out, so the engine singleton carries
/// nothing into the next test.
impl Drop for Session {
    fn drop(&mut self) {
        end_session(&self.runtime, self.token, &mut self.state);
    }
}

/// One test at a time: the lexicon and the user data are one per process.
/// Held for the whole test, so a test may open several sessions.
fn serial() -> MutexGuard<'static, ()> {
    static SERIAL: Mutex<()> = Mutex::new(());
    SERIAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Session {
    fn new(is_auto_space_enabled: bool, can_delete_surrounding: bool) -> Self {
        let directory = tempfile::tempdir().expect("tempdir");
        let config = directory.path().join("config");
        std::fs::create_dir_all(&config).expect("config directory");
        SettingsFileStore::new(&config)
            .update(|document| {
                document.set_bool(&keys::IS_AUTO_SPACE_ENABLED, is_auto_space_enabled);
                // These characterisations are written around the §34 literal
                // leading the list; Show Typed Text First ships OFF since
                // 2026-10-02, so it is pinned ON here.
                document.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, true);
            })
            .expect("settings written");
        // A data directory under a FILE cannot be created: no learning.
        let blocker = directory.path().join("not-a-directory");
        std::fs::write(&blocker, "").expect("blocker file");
        let runtime = Runtime::from_directories(
            Some(UserDirectories {
                config,
                data: blocker.join("data"),
            }),
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../assets/dictionaries"),
        );
        let state = EngineState {
            can_delete_surrounding,
            ..EngineState::default()
        };
        let token = runtime.allocate_token();
        Self {
            _directory: directory,
            runtime,
            token,
            state,
        }
    }

    fn press_with(&mut self, keyval: u32, modifiers: u32) -> (bool, Vec<Emit>) {
        self.press_key(keyval, 0, modifiers)
    }

    fn press_key(&mut self, keyval: u32, keycode: u32, modifiers: u32) -> (bool, Vec<Emit>) {
        let reply = process_raw_key(
            &self.runtime,
            self.token,
            &mut self.state,
            RawKeyEvent {
                keyval,
                keycode,
                state: modifiers,
            },
        );
        (reply.handled, reply.emits)
    }

    /// A consumed key's emits.
    fn press(&mut self, keyval: u32) -> Vec<Emit> {
        let (is_handled, emits) = self.press_with(keyval, 0);
        assert!(is_handled, "key {keyval:#x} is consumed");
        emits
    }

    /// Types `letters` into a composition and answers the last key's list.
    fn type_word(&mut self, letters: &str) -> LookupTableContent {
        let mut last = Vec::new();
        for letter in letters.chars() {
            last = self.press(letter as u32);
        }
        match last.as_slice() {
            [Emit::Preedit { text, .. }, Emit::LookupTable(table)] => {
                assert_eq!(text, letters);
                table.clone()
            }
            other => panic!("typing shows the preedit and its list, got {other:?}"),
        }
    }
}

fn commit(text: &str) -> Emit {
    Emit::Commit(text.to_owned())
}

#[test]
fn typing_shows_the_preedit_and_a_labelled_list_led_by_the_literal() {
    let _serial = serial();
    let mut session = Session::new(false, false);
    let table = session.type_word("ho");
    // trace: cell 0 is the literal roman; the first hanji cell is 好 hó; the
    // literal takes no key (§34, as on macOS / Windows), so the Standard slot
    // keys label the page from cell 1; vertical, cursor on the literal.
    assert_eq!(&table.joined_candidates()[..2], ["ho", "好 hó"]);
    assert_eq!(table.labels, ["", "q", "w", "d", "f", "z", "x", "v", "y"]);
    assert_eq!((table.cursor, table.cursor_visible), (0, true));
    assert_eq!((table.page_size, table.vertical), (9, true));
}

/// The framework has one table to draw (#684): a wanted Telex guide gives way
/// to the candidates and comes back when they go, by commit or by cancel.
#[test]
fn the_telex_guide_gives_way_to_the_candidates_and_returns() {
    let _serial = serial();
    let mut session = Session::new(false, true);
    let (handled, emits) = session.press_with(u32::from(b'/'), state::CONTROL | state::MOD1);
    assert!(handled);
    let [Emit::LookupTable(guide)] = emits.as_slice() else {
        panic!("the chord raises the guide: {emits:?}");
    };
    let guide = guide.clone();
    assert!(!guide.cursor_visible);

    let list = session.type_word("ho");
    assert!(list.cursor_visible, "the candidates hold the table");

    assert_eq!(
        session.press(ESCAPE),
        [Emit::ClearPreedit, Emit::LookupTable(guide.clone())]
    );

    session.type_word("ho");
    assert_eq!(
        session.press(RETURN),
        [
            Emit::ClearPreedit,
            commit("ho"),
            Emit::LookupTable(guide.clone())
        ]
    );

    assert_eq!(
        end_session(&session.runtime, session.token, &mut session.state),
        [Emit::HideLookupTable]
    );
    assert_eq!(
        begin_session(&session.runtime, &mut session.state),
        [Emit::LookupTable(guide)],
        "the next focus brings it back from the stored setting"
    );
}

#[test]
fn begin_session_shows_nothing_unless_the_guide_is_wanted() {
    let _serial = serial();
    let mut session = Session::new(false, true);
    assert!(begin_session(&session.runtime, &mut session.state).is_empty());
}

#[test]
fn a_slot_key_commits_its_cell_and_closes_the_list() {
    let _serial = serial();
    for is_auto_space_enabled in [false, true] {
        let mut session = Session::new(is_auto_space_enabled, true);
        session.type_word("ho");
        // The first slot key picks the first dictionary cell, not the literal.
        assert_eq!(
            session.press('q' as u32),
            [Emit::ClearPreedit, commit("好"), Emit::HideLookupTable],
            "auto_space={is_auto_space_enabled}: a Hanji commit takes no space"
        );
        assert!(!session.state.armed_auto_space);
    }
}

#[test]
fn return_commits_the_literal_and_auto_space_follows_a_romanization() {
    let _serial = serial();
    let mut session = Session::new(false, true);
    session.type_word("ho");
    assert_eq!(
        session.press(RETURN),
        [Emit::ClearPreedit, commit("ho"), Emit::HideLookupTable]
    );
    assert!(!session.state.armed_auto_space);

    let mut session = Session::new(true, true);
    session.type_word("ho");
    assert_eq!(
        session.press(RETURN),
        [
            Emit::ClearPreedit,
            commit("ho"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
    assert!(session.state.armed_auto_space, "the space is swappable");
}

#[test]
fn escape_abandons_the_composition() {
    let _serial = serial();
    let mut session = Session::new(true, true);
    session.type_word("ho");
    assert_eq!(
        session.press(ESCAPE),
        [Emit::ClearPreedit, Emit::HideLookupTable]
    );
    assert!(!session.state.armed_auto_space);
}

/// trace: Space ships on Confirm Key (USER 2026-10-15) — it commits the
/// highlighted cell, here the literal `tsiah`, like Return. Before, Space
/// wrote the other script, which the literal cell has none of, so the list
/// only redrew.
#[test]
fn space_inside_a_composition_confirms_the_highlighted_cell() {
    let _serial = serial();
    let mut session = Session::new(true, true);
    session.type_word("tsiah");
    assert_eq!(
        session.press(SPACE),
        [
            Emit::ClearPreedit,
            commit("tsiah"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
    assert!(session.state.armed_auto_space, "the space is swappable");
}

#[test]
fn punctuation_confirms_the_highlighted_hanji_without_an_auto_space() {
    let _serial = serial();
    let mut session = Session::new(true, true);
    session.type_word("ho");
    session.press(0xff09); // Tab: move from the literal ho to 好.
    assert_eq!(
        session.press(COMMA),
        [Emit::ClearPreedit, commit("好，"), Emit::HideLookupTable]
    );
    assert!(!session.state.armed_auto_space);
}

#[test]
fn punctuation_inside_a_composition_commits_the_literal_with_the_full_width_mark() {
    let _serial = serial();
    let mut session = Session::new(false, true);
    session.type_word("tsiah");
    assert_eq!(
        session.press(COMMA),
        [Emit::ClearPreedit, commit("tsiah，"), Emit::HideLookupTable]
    );
    assert!(!session.state.armed_auto_space);

    let mut session = Session::new(true, true);
    session.type_word("tsiah");
    assert_eq!(
        session.press(COMMA),
        [Emit::ClearPreedit, commit("tsiah，"), Emit::HideLookupTable]
    );
    // trace: auto-space on, but a full-width mark takes the space's place
    // (`is_spaced_punctuation`), so there is no space to arm.
    assert!(!session.state.armed_auto_space);
}

#[test]
fn bare_punctuation_after_hanji_is_full_width() {
    let _serial = serial();
    let mut session = Session::new(true, true);
    session.type_word("ho");
    session.press('w' as u32);
    assert_eq!(session.press(PERIOD), [commit("。")]);
}

#[test]
fn the_auto_space_swap_needs_the_surrounding_text_capability() {
    let _serial = serial();
    // Without it the space stays and the mark is typed after it, full width.
    let mut session = Session::new(true, false);
    session.type_word("ho");
    session.press(RETURN);
    assert!(session.state.armed_auto_space);
    assert_eq!(session.press(COMMA), [commit("，")]);
    assert!(!session.state.armed_auto_space);

    // With it the space goes and the mark takes its place in the width the
    // output writes. Full width (Hanji-first) adds no space after itself.
    let mut session = Session::new(true, true);
    session.type_word("ho");
    session.press(RETURN);
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("hó ", 3, 3)),
    );
    assert_eq!(
        session.press(COMMA),
        [
            Emit::DeleteSurrounding {
                offset: -1,
                count: 1
            },
            commit("，")
        ]
    );
    // trace: with no space after the mark there is nothing left to swap.
    assert!(!session.state.armed_auto_space);
}

#[test]
fn the_armed_swap_lasts_exactly_one_key() {
    let _serial = serial();
    let mut session = Session::new(true, true);
    session.type_word("ho");
    session.press(RETURN);
    assert!(session.state.armed_auto_space);
    session.press('x' as u32);
    assert!(!session.state.armed_auto_space, "any key spends the arm");
    session.press(ESCAPE);
    assert_eq!(session.press(COMMA), [commit("，")], "no swap two keys on");
}

#[test]
fn a_key_the_client_takes_spends_the_arm() {
    let _serial = serial();
    // #866: each of these reaches the document unseen — a newline, a typed
    // digit, a deleted space, a caret move — so the swap after it would
    // delete whatever now precedes the caret.
    for keyval in [RETURN, '2' as u32, BACKSPACE, LEFT, HOME] {
        let mut session = Session::new(true, true);
        session.type_word("ho");
        session.press(RETURN);
        assert!(session.state.armed_auto_space);
        assert_eq!(session.press_with(keyval, 0), (false, Vec::new()));
        assert!(!session.state.armed_auto_space, "key {keyval:#x}");
        assert_eq!(session.press(COMMA), [commit("，")], "key {keyval:#x}");
    }
}

#[test]
fn a_reported_text_lets_the_swap_take_only_a_space() {
    let _serial = serial();
    let armed = || {
        let mut session = Session::new(true, true);
        set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
        session.type_word("ho");
        session.press(RETURN);
        assert!(session.state.armed_auto_space);
        session
    };
    let swapped = [
        Emit::DeleteSurrounding {
            offset: -1,
            count: 1,
        },
        commit("，"),
    ];

    // The commit outdated the last report, and none came after it.
    let mut session = armed();
    assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
    assert_eq!(session.press(COMMA), [commit("，")]);

    let mut session = armed();
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("hó ", 3, 3)),
    );
    assert_eq!(session.press(COMMA), swapped);

    // What the arm cannot see: a character before the caret that is not
    // the space, or a selection.
    for (text, cursor, anchor) in [("hó 2", 4, 4), ("hó ", 2, 2), ("hó ", 3, 0)] {
        let mut session = armed();
        set_surrounding_text(
            &session.runtime,
            session.token,
            &mut session.state,
            Some((text, cursor, anchor)),
        );
        assert_eq!(
            session.press(COMMA),
            [commit("，")],
            "{text:?} caret {cursor} anchor {anchor}"
        );
    }
}

#[test]
fn the_symbol_picker_neither_swaps_nor_keeps_the_arm() {
    let _serial = serial();
    let mut session = Session::new(true, true);
    session.type_word("ho");
    session.press(RETURN);
    assert!(session.state.armed_auto_space);
    let (is_handled, emits) = session.press_with(COMMA, state::CONTROL | state::MOD1);
    assert!(is_handled);
    let [Emit::LookupTable(picker)] = emits.as_slice() else {
        panic!("Ctrl+Alt+, opens the picker, got {emits:?}");
    };
    let first = picker.joined_candidates()[0].clone();
    assert_eq!(
        session.press(RETURN),
        [commit(&first), Emit::HideLookupTable]
    );
    assert!(!session.state.armed_auto_space);
}

#[test]
fn backspace_with_nothing_composed_is_the_clients() {
    let _serial = serial();
    let mut session = Session::new(true, true);
    assert_eq!(session.press_with(BACKSPACE, 0), (false, Vec::new()));
}

#[test]
fn a_refetching_switch_obeys_the_candidate_window_setting() {
    let _serial = serial();
    // trace (read by running): Ctrl+Alt+H = CycleCandidateDisplayMode, which
    // re-fetches the open list under the new mode.
    let mut session = Session::new(true, true);
    session.type_word("ho");
    let (is_handled, emits) = session.press_with('h' as u32, state::CONTROL | state::MOD1);
    assert!(is_handled);
    assert!(
        matches!(emits.first(), Some(Emit::LookupTable(_))),
        "window on: the refetched list is shown, got {emits:?}"
    );

    // The window switched off (in the settings window) while the list was
    // up: the next refetch fetches nothing and takes the list down.
    drop(session);
    let mut session = Session::new(true, true);
    session.type_word("ho");
    let config = session._directory.path().join("config");
    SettingsFileStore::new(&config)
        .update(|document| document.set_bool(&keys::IS_CANDIDATE_WINDOW_ENABLED, false))
        .expect("settings written");
    let (is_handled, emits) = session.press_with('h' as u32, state::CONTROL | state::MOD1);
    assert!(is_handled);
    assert_eq!(
        emits,
        [Emit::HideLookupTable, Emit::ModeChanged, Emit::AnnounceMode]
    );
    assert!(session.state.candidates.is_empty());
}

#[test]
fn the_literal_stays_unkeyed_when_a_switch_presents_the_list_again() {
    let _serial = serial();
    // Ctrl+Alt+H re-fetches and re-presents the open list outside the key
    // path that builds a list; the literal must still take no key there.
    let mut session = Session::new(false, false);
    session.type_word("ho");
    let (_, emits) = session.press_with('h' as u32, state::CONTROL | state::MOD1);
    let Some(Emit::LookupTable(table)) = emits.first() else {
        panic!("the refetched list is shown, got {emits:?}");
    };
    assert_eq!(table.joined_candidates()[0], "ho");
    assert_eq!(table.labels[..2], ["", "q"]);

    // Show Typed Text First OFF: the list leads with a dictionary cell, which
    // takes the first key.
    let config = session._directory.path().join("config");
    SettingsFileStore::new(&config)
        .update(|document| document.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, false))
        .expect("settings written");
    let (_, emits) = session.press_with('h' as u32, state::CONTROL | state::MOD1);
    let Some(Emit::LookupTable(table)) = emits.first() else {
        panic!("the refetched list is shown, got {emits:?}");
    };
    assert_ne!(table.joined_candidates()[0], "ho");
    assert_eq!(table.labels[0], "q");
}

const CTRL_ALT: u32 = state::CONTROL | state::MOD1;

/// Desktop TPS P3: Ctrl+Alt+P enters TPS from TL; a second press returns to
/// TL with the glyphs still composing, and the next key commits them as
/// shown before it starts the TL composition. Read by running HEAD
/// (2026-10-03): `e` ㄍ, `8` ㄚ (D2 table).
#[test]
fn switch_tps_round_trip_commits_the_glyphs_on_the_next_key() {
    let _serial = serial();
    let mut session = Session::new(false, false);
    let (_, emits) = session.press_with('p' as u32, CTRL_ALT);
    assert_eq!(emits, [Emit::ModeChanged, Emit::AnnounceMode]);
    session.press('e' as u32);
    session.press('8' as u32);
    let (_, emits) = session.press_with('p' as u32, CTRL_ALT);
    assert_eq!(
        emits,
        [Emit::ModeChanged, Emit::AnnounceMode],
        "the switch commits nothing itself; TPS typing put no table up (D7)"
    );
    let emits = session.press('a' as u32);
    assert_eq!(
        emits[..3],
        [
            Emit::ClearPreedit,
            commit("ㄍㄚ"),
            Emit::Preedit {
                text: "a".to_owned(),
                caret: 1
            }
        ]
    );
}

/// Negative control: TL ↔ POJ crosses no TPS, so the composition carries on.
#[test]
fn switch_romanization_keeps_the_composition() {
    let _serial = serial();
    let mut session = Session::new(false, false);
    session.press('t' as u32);
    session.press('a' as u32);
    session.press_with('c' as u32, CTRL_ALT);
    let emits = session.press('i' as u32);
    assert!(
        matches!(emits.as_slice(), [Emit::Preedit { text, .. }, Emit::LookupTable(_)] if text == "tai"),
        "{emits:?}"
    );
}

/// The other way: a TL composition left under TPS is committed by the first
/// glyph key, which then starts the TPS composition.
#[test]
fn switch_into_tps_commits_the_romanization_on_the_next_key() {
    let _serial = serial();
    let mut session = Session::new(false, false);
    session.type_word("tai");
    session.press_with('p' as u32, CTRL_ALT);
    let emits = session.press('e' as u32);
    // trace, read by running: the commit, then `e` as ㄍ (D2).
    assert_eq!(
        emits[..3],
        [
            Emit::ClearPreedit,
            commit("tai"),
            Emit::Preedit {
                text: "ㄍ".to_owned(),
                caret: 1
            }
        ]
    );
}

/// Desktop TPS D7 on Linux: typing puts no table up; ↓ opens it; the
/// number-row `2` (X keycode 11) then picks the second cell; Escape over it
/// closes it and keeps the glyphs. The pick nails the word and closes the
/// table, the composition stays up; Enter writes it (Hanji conversion H4,
/// B2).
#[test]
fn tps_opens_the_table_on_demand_and_the_number_row_picks() {
    const DOWN: u32 = 0xff54;
    let _serial = serial();
    let mut session = Session::new(false, false);
    session.press_with('p' as u32, CTRL_ALT);
    session.press('e' as u32);
    let emits = session.press('8' as u32);
    assert!(
        !emits
            .iter()
            .any(|emit| matches!(emit, Emit::LookupTable(_))),
        "no table while typing: {emits:?}"
    );
    let opened = session.press(DOWN);
    let [Emit::LookupTable(table)] = opened.as_slice() else {
        panic!("↓ opens the table: {opened:?}");
    };
    let second = table.joined_candidates()[1].clone();
    assert_eq!(session.press(ESCAPE), [Emit::HideLookupTable]);
    let reopened = session.press(DOWN);
    assert!(
        matches!(reopened.as_slice(), [Emit::LookupTable(_)]),
        "↓ opens it again: {reopened:?}"
    );
    let (is_handled, emits) = session.press_key('2' as u32, 11, 0);
    assert!(is_handled);
    assert_eq!(
        emits,
        [
            Emit::Preedit {
                text: second.clone(),
                caret: 1
            },
            Emit::HideLookupTable
        ],
        "the number row picks the second cell"
    );
    assert_eq!(session.press(RETURN), [Emit::ClearPreedit, commit(&second)]);
}

/// Hanji conversion on Linux: `e` `8` `4` (ㄍㄚˋ) shows converted; plain ←
/// steps the caret over the word; Shift+Enter writes the glyphs, Enter the
/// Hanji. trace, read by running: ㄍㄚˋ → 絞 (E1 P5a corpus pick: 絞/ká 66 > 假/ká 25).
#[test]
fn tps_converts_a_closed_reading_and_the_commit_keys_part_ways() {
    const LEFT: u32 = 0xff51;
    let _serial = serial();
    let mut session = Session::new(false, false);
    session.press_with('p' as u32, CTRL_ALT);
    session.press('e' as u32);
    session.press('8' as u32);
    let typed = session.press('4' as u32);
    assert_eq!(
        typed,
        [Emit::Preedit {
            text: "絞".to_owned(),
            caret: 1
        }]
    );
    assert_eq!(
        session.press(LEFT),
        [Emit::Preedit {
            text: "絞".to_owned(),
            caret: 0
        }]
    );
    let (is_handled, emits) = session.press_with(RETURN, state::SHIFT);
    assert!(is_handled);
    assert_eq!(emits, [Emit::ClearPreedit, commit("ㄍㄚˋ")]);
    session.press('e' as u32);
    session.press('8' as u32);
    session.press('4' as u32);
    assert_eq!(session.press(RETURN), [Emit::ClearPreedit, commit("絞")]);
}

// INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
#[test]
fn first_idle_space_after_auto_space_is_swallowed_even_without_surrounding_text() {
    let _serial = serial();

    // Client without CAP_SURROUNDING_TEXT (`can_delete_surrounding == false`):
    // Fcitx5 delivering `set_surrounding_text(None)` still swallows via the
    // provenance arm alone (`ArmedAutoSpace::SwallowOnly`), whereas a capable
    // client reporting `None` refuses (pinned below by
    // `idle_space_swallow_honors_reported_surrounding_text`). The second idle
    // Space then passes through.
    let mut terminal = Session::new(true, false);
    set_surrounding_text(&terminal.runtime, terminal.token, &mut terminal.state, None);
    terminal.type_word("ho");
    terminal.press(RETURN);
    assert!(terminal.state.armed_auto_space);
    assert_eq!(terminal.press_with(SPACE, 0), (true, Vec::new()));
    assert!(!terminal.state.armed_auto_space);
    assert_eq!(terminal.press_with(SPACE, 0), (false, Vec::new()));

    // With surrounding-text support: swallowing consumes the arm so a following
    // punctuation mark does not swap.
    let mut rich = Session::new(true, true);
    set_capabilities(&mut rich.state, CAP_SURROUNDING_TEXT);
    rich.type_word("ho");
    rich.press(RETURN);
    assert!(rich.state.armed_auto_space);
    set_surrounding_text(
        &rich.runtime,
        rich.token,
        &mut rich.state,
        Some(("hó ", 3, 3)),
    );
    assert_eq!(rich.press_with(SPACE, 0), (true, Vec::new()));
    assert!(!rich.state.armed_auto_space);
    assert_eq!(rich.press(COMMA), [commit("，")]);
}

// INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
#[test]
fn idle_space_swallow_honors_reported_surrounding_text() {
    let _serial = serial();
    let armed = || {
        let mut session = Session::new(true, true);
        set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
        session.type_word("ho");
        session.press(RETURN);
        assert!(session.state.armed_auto_space);
        session
    };

    // Stale/unreported surrounding text, non-space before caret, moved caret,
    // and selection all decline swallow and disarm.
    let mut stale = armed();
    assert_eq!(stale.press_with(SPACE, 0), (false, Vec::new()));
    assert!(!stale.state.armed_auto_space);

    for (text, cursor, anchor) in [("hó 2", 4, 4), ("hó ", 2, 2), ("hó ", 3, 0)] {
        let mut session = armed();
        set_surrounding_text(
            &session.runtime,
            session.token,
            &mut session.state,
            Some((text, cursor, anchor)),
        );
        assert_eq!(
            session.press_with(SPACE, 0),
            (false, Vec::new()),
            "{text:?} caret {cursor} anchor {anchor}"
        );
        assert!(!session.state.armed_auto_space);
    }

    // Valid space right before collapsed caret: swallowed, zero emits.
    let mut valid = armed();
    set_surrounding_text(
        &valid.runtime,
        valid.token,
        &mut valid.state,
        Some(("hó ", 3, 3)),
    );
    assert_eq!(valid.press_with(SPACE, 0), (true, Vec::new()));
    assert!(!valid.state.armed_auto_space);
}

// INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
#[test]
fn shift_space_is_not_swallowed_and_spends_the_arm() {
    let _serial = serial();
    let mut session = Session::new(true, false);
    session.type_word("ho");
    session.press(RETURN);
    assert!(session.state.armed_auto_space);
    assert_eq!(session.press_with(SPACE, state::SHIFT), (false, Vec::new()));
    assert!(!session.state.armed_auto_space);
}

// INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
#[test]
fn leading_hyphen_commit_swallows_armed_space_when_surrounding_text_allows() {
    let _serial = serial();

    let delete_one = Emit::DeleteSurrounding {
        offset: -1,
        count: 1,
    };

    // Capable client: raw commit and candidate pick of `--ah` both swallow the
    // preceding auto space and re-arm trailing auto-space.
    let mut rich = Session::new(true, true);
    set_capabilities(&mut rich.state, CAP_SURROUNDING_TEXT);
    rich.type_word("tsiah");
    rich.press('8' as u32);
    rich.press(RETURN);
    assert!(rich.state.armed_auto_space);
    set_surrounding_text(
        &rich.runtime,
        rich.token,
        &mut rich.state,
        Some(("tsia̍h ", 7, 7)),
    );
    rich.type_word("--ah");
    assert!(rich.state.composing_auto_space);
    let raw_emits = rich.press_with(RETURN, state::SHIFT).1;
    assert_eq!(
        raw_emits,
        [
            Emit::ClearPreedit,
            delete_one.clone(),
            commit("--ah"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
    assert!(rich.state.armed_auto_space);
    assert!(!rich.state.composing_auto_space);

    // Capable client: candidate pick (`--矣` in Hanji-first, `·ah` in Roman-first) swallows.
    let mut rich_pick = Session::new(true, true);
    set_capabilities(&mut rich_pick.state, CAP_SURROUNDING_TEXT);
    rich_pick.type_word("tsiah");
    rich_pick.press('8' as u32);
    rich_pick.press(RETURN);
    set_surrounding_text(
        &rich_pick.runtime,
        rich_pick.token,
        &mut rich_pick.state,
        Some(("tsia̍h ", 7, 7)),
    );
    let hanji_table = rich_pick.type_word("--ah");
    assert_eq!(hanji_table.joined_candidates()[1], "--矣 --ah");
    let hanji_pick_emits = rich_pick.press('q' as u32);
    assert_eq!(
        hanji_pick_emits,
        [
            Emit::ClearPreedit,
            delete_one.clone(),
            commit("--矣"),
            Emit::HideLookupTable
        ]
    );
    assert!(!rich_pick.state.armed_auto_space);

    // Flip to roman-first (`): `tsiah8` + Return arms, then roman candidate pick swallows & re-arms.
    rich_pick.press('`' as u32);
    rich_pick.type_word("tsiah");
    rich_pick.press('8' as u32);
    rich_pick.press(RETURN);
    let ctx = "tsia̍h--矣tsia̍h ";
    let end = ctx.chars().count();
    set_surrounding_text(
        &rich_pick.runtime,
        rich_pick.token,
        &mut rich_pick.state,
        Some((ctx, end, end)),
    );
    let roman_table = rich_pick.type_word("--ah");
    assert_eq!(roman_table.joined_candidates()[1], "--ah --矣");
    let pick_emits = rich_pick.press('q' as u32);
    assert_eq!(
        pick_emits,
        [
            Emit::ClearPreedit,
            delete_one.clone(),
            commit("--ah"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
    assert!(rich_pick.state.armed_auto_space);

    // Untyped leading hyphens: typing `ah` (no `-`) and picking `--ah` swallows too.
    let ctx = "tsia̍h--矣tsia̍h--ah ";
    let end = ctx.chars().count();
    set_surrounding_text(
        &rich_pick.runtime,
        rich_pick.token,
        &mut rich_pick.state,
        Some((ctx, end, end)),
    );
    let untyped_table = rich_pick.type_word("ah");
    assert!(rich_pick.state.composing_auto_space);
    let slot_idx = untyped_table
        .cells
        .iter()
        .position(|cell| cell.text == "--ah")
        .expect("`ah` should list `--ah`");
    rich_pick.state.selection.select(slot_idx);
    let untyped_pick_emits = rich_pick.press(RETURN);
    assert_eq!(
        untyped_pick_emits,
        [
            Emit::ClearPreedit,
            delete_one,
            commit("--ah"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
    assert!(rich_pick.state.armed_auto_space);

    // Client without CAP_SURROUNDING_TEXT (terminal): fails safe — does not emit
    // DeleteSurrounding, leaves space alone.
    let mut terminal = Session::new(true, false);
    terminal.type_word("tsiah");
    terminal.press('8' as u32);
    terminal.press(RETURN);
    terminal.type_word("--ah");
    let term_emits = terminal.press_with(RETURN, state::SHIFT).1;
    assert_eq!(
        term_emits,
        [
            Emit::ClearPreedit,
            commit("--ah"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );

    // Capable client whose reported surrounding text has no trailing space: fails safe.
    let mut moved = Session::new(true, true);
    set_capabilities(&mut moved.state, CAP_SURROUNDING_TEXT);
    moved.type_word("ho");
    moved.press(RETURN);
    set_surrounding_text(
        &moved.runtime,
        moved.token,
        &mut moved.state,
        Some(("hó", 2, 2)),
    );
    moved.type_word("--ah");
    let moved_emits = moved.press_with(RETURN, state::SHIFT).1;
    assert_eq!(
        moved_emits,
        [
            Emit::ClearPreedit,
            commit("--ah"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
}

// INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
#[test]
fn leading_hyphen_cancel_and_backspace_preserve_preceding_space() {
    let _serial = serial();

    let mut cancelled = Session::new(true, true);
    set_capabilities(&mut cancelled.state, CAP_SURROUNDING_TEXT);
    cancelled.type_word("ho");
    cancelled.press(RETURN);
    set_surrounding_text(
        &cancelled.runtime,
        cancelled.token,
        &mut cancelled.state,
        Some(("hó ", 3, 3)),
    );
    cancelled.press('-' as u32);
    assert!(cancelled.state.composing_auto_space);
    cancelled.press(ESCAPE);
    assert!(!cancelled.state.composing_auto_space);
    assert!(!cancelled.state.armed_auto_space);
    assert_eq!(cancelled.press(COMMA), [commit("，")]);

    let mut backspaced = Session::new(true, true);
    set_capabilities(&mut backspaced.state, CAP_SURROUNDING_TEXT);
    backspaced.type_word("ho");
    backspaced.press(RETURN);
    set_surrounding_text(
        &backspaced.runtime,
        backspaced.token,
        &mut backspaced.state,
        Some(("hó ", 3, 3)),
    );
    backspaced.press('-' as u32);
    backspaced.press(BACKSPACE);
    assert!(!backspaced.state.composing_auto_space);
    assert!(!backspaced.state.armed_auto_space);
    assert_eq!(backspaced.press(COMMA), [commit("，")]);
}

#[test]
fn han_lo_look_behind_char_after_roman_space_swallow_and_terminal_fallback() {
    let _serial = serial();

    // 1. Han-Lo look-behind: 我| + gua2 + Shift+Return -> " guá" + " ".
    let mut look_behind = Session::new(true, true);
    set_capabilities(&mut look_behind.state, CAP_SURROUNDING_TEXT);
    SettingsFileStore::new(&look_behind._directory.path().join("config"))
        .update(|doc| doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true))
        .expect("settings");
    for ch in "gua2".chars() {
        look_behind.press(ch as u32);
    }
    set_surrounding_text(
        &look_behind.runtime,
        look_behind.token,
        &mut look_behind.state,
        Some(("我", 1, 1)),
    );
    assert_eq!(
        look_behind.press_with(RETURN, state::SHIFT).1,
        [
            Emit::ClearPreedit,
            commit(" guá"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );

    // 2. char_after suppression: |, suppresses trailing space.
    let mut look_ahead = Session::new(true, true);
    set_capabilities(&mut look_ahead.state, CAP_SURROUNDING_TEXT);
    for ch in "gua2".chars() {
        look_ahead.press(ch as u32);
    }
    set_surrounding_text(
        &look_ahead.runtime,
        look_ahead.token,
        &mut look_ahead.state,
        Some((",", 0, 0)),
    );
    assert_eq!(
        look_ahead.press_with(RETURN, state::SHIFT).1,
        [Emit::ClearPreedit, commit("guá"), Emit::HideLookupTable]
    );

    // 3. RomanSpace + Hanji swallow: Han-Lo OFF swallows; Han-Lo ON keeps space.
    for han_lo_on in [false, true] {
        let mut session = Session::new(true, true);
        set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
        SettingsFileStore::new(&session._directory.path().join("config"))
            .update(|doc| {
                doc.set_bool(&keys::IS_HANJI_FIRST, true);
                doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, han_lo_on);
            })
            .expect("settings");
        for ch in "gua2".chars() {
            session.press(ch as u32);
        }
        let _ = session.press_with(RETURN, state::SHIFT);
        set_surrounding_text(
            &session.runtime,
            session.token,
            &mut session.state,
            Some(("guá ", 4, 4)),
        );
        session.type_word("gua");
        let idx = session
            .state
            .candidates
            .cells()
            .iter()
            .position(|cell| cell.text == "我")
            .expect("我 for gua");
        session.state.selection.select(idx);
        let emits = session.press(RETURN);
        if han_lo_on {
            assert_eq!(
                emits,
                [Emit::ClearPreedit, commit("我"), Emit::HideLookupTable]
            );
        } else {
            assert_eq!(
                emits,
                [
                    Emit::ClearPreedit,
                    Emit::DeleteSurrounding {
                        offset: -1,
                        count: 1,
                    },
                    commit("我"),
                    Emit::HideLookupTable,
                ]
            );
        }
    }

    // 4. Terminal lacking surrounding text: BareHanji fallback + SwallowOnly on bare Space.
    let mut terminal = Session::new(true, false);
    set_capabilities(&mut terminal.state, 0);
    SettingsFileStore::new(&terminal._directory.path().join("config"))
        .update(|doc| {
            doc.set_bool(&keys::IS_HANJI_FIRST, true);
            doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
        })
        .expect("settings");
    terminal.type_word("gua");
    let idx = terminal
        .state
        .candidates
        .cells()
        .iter()
        .position(|cell| cell.text == "我")
        .expect("我 for gua");
    terminal.state.selection.select(idx);
    assert_eq!(
        terminal.press(RETURN),
        [Emit::ClearPreedit, commit("我"), Emit::HideLookupTable]
    );
    for ch in "gua2".chars() {
        terminal.press(ch as u32);
    }
    assert_eq!(
        terminal.press_with(RETURN, state::SHIFT).1,
        [
            Emit::ClearPreedit,
            commit(" guá"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
    // Armed RomanSpace on terminal swallows bare Space without DeleteSurrounding.
    assert_eq!(terminal.press_with(' ' as u32, 0), (true, Vec::new()));
}

#[test]
fn end_session_and_dropping_capability_clear_stale_surrounding_cursor() {
    let _serial = serial();

    let mut session = Session::new(true, true);
    set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
    SettingsFileStore::new(&session._directory.path().join("config"))
        .update(|doc| doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true))
        .expect("settings");
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我,", 1, 1)),
    );
    assert_eq!(
        session.state.surrounding,
        SurroundingCursor::Available {
            before: "我".into(),
            after: ",".into(),
        }
    );

    // end_session clears stale surrounding so the next field does not see "我" or ",".
    end_session(&session.runtime, session.token, &mut session.state);
    assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
    session.token = session.runtime.allocate_token();
    begin_session(&session.runtime, &mut session.state);
    for ch in "gua2".chars() {
        session.press(ch as u32);
    }
    assert_eq!(
        session.press_with(RETURN, state::SHIFT).1,
        [
            Emit::ClearPreedit,
            commit("guá"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );

    // Dropping CAP_SURROUNDING_TEXT also clears stale surrounding state.
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我,", 1, 1)),
    );
    set_capabilities(&mut session.state, 0);
    assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
}

#[test]
fn unhandled_pass_through_key_outdates_surrounding_cursor() {
    let _serial = serial();

    let mut session = Session::new(true, true);
    set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
    SettingsFileStore::new(&session._directory.path().join("config"))
        .update(|doc| doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true))
        .expect("settings");
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我", 1, 1)),
    );
    assert_eq!(session.press_with(SPACE, 0), (false, Vec::new()));
    assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
    assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
    for ch in "gua2".chars() {
        session.press(ch as u32);
    }
    assert_eq!(
        session.press_with(RETURN, state::SHIFT).1,
        [
            Emit::ClearPreedit,
            commit("guá"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
}

#[test]
fn active_selection_disarms_bare_hanji_arm_without_prepending_space() {
    let _serial = serial();

    let mut session = Session::new(true, true);
    set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
    SettingsFileStore::new(&session._directory.path().join("config"))
        .update(|doc| {
            doc.set_bool(&keys::IS_HANJI_FIRST, true);
            doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
        })
        .expect("settings");
    // Commit 我 to arm BareHanji in the engine.
    session.type_word("gua");
    let idx = session
        .state
        .candidates
        .cells()
        .iter()
        .position(|cell| cell.text == "我")
        .expect("我 for gua");
    session.state.selection.select(idx);
    assert_eq!(
        session.press(RETURN),
        [Emit::ClearPreedit, commit("我"), Emit::HideLookupTable]
    );

    // Selecting text disarms engine BareHanji and keeps SurroundingCursor::Selection.
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我", 1, 0)),
    );
    assert_eq!(session.state.surrounding, SurroundingCursor::Selection);
    for ch in "gua2".chars() {
        session.press(ch as u32);
    }
    assert_eq!(
        session.press_with(RETURN, state::SHIFT).1,
        [
            Emit::ClearPreedit,
            commit("guá"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
}

#[test]
fn non_editing_passthrough_keys_keep_surrounding_while_editing_keys_outdate_it() {
    let _serial = serial();

    let mut session = Session::new(true, true);
    set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
    SettingsFileStore::new(&session._directory.path().join("config"))
        .update(|doc| doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true))
        .expect("settings");
    let seed = |session: &mut Session| {
        set_surrounding_text(
            &session.runtime,
            session.token,
            &mut session.state,
            Some(("我", 1, 1)),
        );
    };
    let expected_available = SurroundingCursor::from_cursor("我", "");

    // Non-editing Ctrl+S keeps Available { before: "我" } so the next Roman commit gets its space.
    seed(&mut session);
    assert_eq!(
        session.press_with('s' as u32, state::CONTROL),
        (false, Vec::new())
    );
    assert_eq!(session.state.surrounding, expected_available);
    for ch in "gua2".chars() {
        session.press(ch as u32);
    }
    assert_eq!(
        session.press_with(RETURN, state::SHIFT).1,
        [
            Emit::ClearPreedit,
            commit(" guá"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );

    // Editing or caret-moving pass-through keys outdate the cached report.
    for (keysym, mods) in [(BACKSPACE, 0), (LEFT, 0), ('v' as u32, state::CONTROL)] {
        seed(&mut session);
        assert_eq!(session.press_with(keysym, mods), (false, Vec::new()));
        assert_eq!(
            session.state.surrounding,
            SurroundingCursor::Unavailable,
            "keysym={keysym:#x} mods={mods:#x}"
        );
    }
}

#[test]
fn reset_session_clears_arms_while_preserving_surrounding_cursor() {
    let _serial = serial();

    let mut session = Session::new(true, true);
    set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我", 1, 1)),
    );
    session.state.armed_auto_space = true;
    session.state.composing_auto_space = true;
    let _ = taigi_linux_core::session::reset_session(
        &session.runtime,
        session.token,
        &mut session.state,
    );
    assert!(!session.state.armed_auto_space);
    assert!(!session.state.composing_auto_space);
    assert_eq!(
        session.state.surrounding,
        SurroundingCursor::from_cursor("我", "")
    );
}

#[test]
fn idle_alphanumeric_keys_prepend_han_lo_space_across_capable_terminal_and_selection() {
    use taigi_desktop_core::keys::ToneInputScheme;
    use taigi_desktop_core::settings::InputMode;

    let _serial = serial();

    // Capable client with Telex + Han-Lo ON: 我 + q -> Commit(" q"), w -> unhandled.
    let mut session = Session::new(true, true);
    set_capabilities(&mut session.state, CAP_SURROUNDING_TEXT);
    SettingsFileStore::new(&session._directory.path().join("config"))
        .update(|doc| {
            doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
            doc.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Telex);
        })
        .expect("settings");
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我", 1, 1)),
    );
    assert_eq!(
        session.press_with('q' as u32, 0),
        (true, vec![commit(" q")])
    );
    assert!(!session.state.armed_auto_space);
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我 q", 3, 3)),
    );
    assert_eq!(session.press_with('w' as u32, 0), (false, Vec::new()));

    // Standard digits: 我 + 1 -> Commit(" 1"), 0 -> unhandled.
    SettingsFileStore::new(&session._directory.path().join("config"))
        .update(|doc| doc.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Standard))
        .expect("settings");
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我", 1, 1)),
    );
    assert_eq!(
        session.press_with('1' as u32, 0),
        (true, vec![commit(" 1")])
    );
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我 1", 3, 3)),
    );
    assert_eq!(session.press_with('0' as u32, 0), (false, Vec::new()));

    // Selection suppresses prepend.
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我", 1, 0)),
    );
    assert_eq!(session.press_with('1' as u32, 0), (false, Vec::new()));

    // Han-Lo OFF and TPS never prepend.
    SettingsFileStore::new(&session._directory.path().join("config"))
        .update(|doc| doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, false))
        .expect("settings");
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我", 1, 1)),
    );
    assert_eq!(session.press_with('1' as u32, 0), (false, Vec::new()));

    SettingsFileStore::new(&session._directory.path().join("config"))
        .update(|doc| {
            doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
            doc.set_choice(&keys::INPUT_MODE, InputMode::Tps);
        })
        .expect("settings");
    set_surrounding_text(
        &session.runtime,
        session.token,
        &mut session.state,
        Some(("我", 1, 1)),
    );
    // Use a non-TPS-layout alphanumeric key (`é`); ASCII `1` types `ㄅ` under TPS.
    assert_eq!(session.press_with('é' as u32, 0), (false, Vec::new()));

    // Terminal (no CAP_SURROUNDING_TEXT): BareHanji fallback prepends once, then clears.
    let mut terminal = Session::new(true, true);
    set_capabilities(&mut terminal.state, 0);
    SettingsFileStore::new(&terminal._directory.path().join("config"))
        .update(|doc| {
            doc.set_bool(&keys::IS_HANJI_FIRST, true);
            doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
            doc.set_choice(&keys::TONE_INPUT_SCHEME, ToneInputScheme::Telex);
        })
        .expect("settings");
    terminal.type_word("gua");
    let idx = terminal
        .state
        .candidates
        .cells()
        .iter()
        .position(|cell| cell.text == "我")
        .expect("我 for gua");
    terminal.state.selection.select(idx);
    assert_eq!(
        terminal.press(RETURN),
        [Emit::ClearPreedit, commit("我"), Emit::HideLookupTable]
    );
    assert_eq!(
        terminal.press_with('q' as u32, 0),
        (true, vec![commit(" q")])
    );
    assert_eq!(terminal.press_with('w' as u32, 0), (false, Vec::new()));

    // Commit look-around across digits: 100| + 我 -> " 我", 100| + guá -> " guá ",
    // (ON, OFF) 100| + guá -> " guá " and 100| + 我 -> "我", and (OFF, *, *) 100| + guá -> "guá".
    let mut digit_commit = Session::new(true, true);
    set_capabilities(&mut digit_commit.state, CAP_SURROUNDING_TEXT);
    SettingsFileStore::new(&digit_commit._directory.path().join("config"))
        .update(|doc| {
            doc.set_bool(&keys::IS_HANJI_FIRST, true);
            doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, true);
        })
        .expect("settings");
    set_surrounding_text(
        &digit_commit.runtime,
        digit_commit.token,
        &mut digit_commit.state,
        Some(("100", 3, 3)),
    );
    digit_commit.type_word("gua");
    let idx = digit_commit
        .state
        .candidates
        .cells()
        .iter()
        .position(|cell| cell.text == "我")
        .expect("我 for gua");
    digit_commit.state.selection.select(idx);
    assert_eq!(
        digit_commit.press(RETURN),
        [Emit::ClearPreedit, commit(" 我"), Emit::HideLookupTable]
    );

    set_surrounding_text(
        &digit_commit.runtime,
        digit_commit.token,
        &mut digit_commit.state,
        Some(("100", 3, 3)),
    );
    for ch in "gua2".chars() {
        digit_commit.press(ch as u32);
    }
    assert_eq!(
        digit_commit.press_with(RETURN, state::SHIFT).1,
        [
            Emit::ClearPreedit,
            commit(" guá"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );

    SettingsFileStore::new(&digit_commit._directory.path().join("config"))
        .update(|doc| doc.set_bool(&keys::IS_HAN_LO_AUTO_SPACE_ENABLED, false))
        .expect("settings");
    set_surrounding_text(
        &digit_commit.runtime,
        digit_commit.token,
        &mut digit_commit.state,
        Some(("100", 3, 3)),
    );
    for ch in "gua2".chars() {
        digit_commit.press(ch as u32);
    }
    assert_eq!(
        digit_commit.press_with(RETURN, state::SHIFT).1,
        [
            Emit::ClearPreedit,
            commit(" guá"),
            commit(" "),
            Emit::HideLookupTable
        ]
    );
    set_surrounding_text(
        &digit_commit.runtime,
        digit_commit.token,
        &mut digit_commit.state,
        Some(("100", 3, 3)),
    );
    digit_commit.type_word("gua");
    let idx = digit_commit
        .state
        .candidates
        .cells()
        .iter()
        .position(|cell| cell.text == "我")
        .expect("我 for gua");
    digit_commit.state.selection.select(idx);
    assert_eq!(
        digit_commit.press(RETURN),
        [Emit::ClearPreedit, commit("我"), Emit::HideLookupTable]
    );

    SettingsFileStore::new(&digit_commit._directory.path().join("config"))
        .update(|doc| doc.set_bool(&keys::IS_AUTO_SPACE_ENABLED, false))
        .expect("settings");
    set_surrounding_text(
        &digit_commit.runtime,
        digit_commit.token,
        &mut digit_commit.state,
        Some(("100", 3, 3)),
    );
    for ch in "gua2".chars() {
        digit_commit.press(ch as u32);
    }
    assert_eq!(
        digit_commit.press_with(RETURN, state::SHIFT).1,
        [Emit::ClearPreedit, commit("guá"), Emit::HideLookupTable]
    );
}

/// Fcitx5 classic UI and the IBus panel show rows `cursor / page_size *
/// page_size ..` of the table. Under every layout a slot key and a click must
/// mean the row they are shown beside, on the later pages too.
#[test]
fn the_frameworks_page_is_the_page_the_keys_and_clicks_index() {
    let _serial = serial();
    for layout in CandidateLayout::ALL.iter().copied() {
        let mut session = Session::new(false, false);
        SettingsFileStore::new(&session._directory.path().join("config"))
            .update(|document| {
                document.set_choice(&keys::CANDIDATE_LAYOUT, layout);
            })
            .expect("settings written");
        session.state = new_engine_state();
        // A Wayland app: no screen caret, so the framework draws.
        route_list(
            &mut session.state,
            &session.runtime.settings.current(),
            false,
        );
        let mut table = session.type_word("tai");
        for page in 0..3 {
            if page > 0 {
                table = table_of(navigate_from_panel(
                    &session.runtime,
                    session.token,
                    &mut session.state,
                    CandidateNavigation::PageDown,
                ));
            }
            let page_size = table.page_size as usize;
            let start = table.cursor as usize / page_size * page_size;
            assert_eq!(start, page * page_size, "{layout:?}: the page turned");
            // The literal leads the first page and takes no key.
            let unkeyed = usize::from(page == 0);
            for position in 0..page_size.min(table.cells.len() - start) {
                if let Some(slot) = position.checked_sub(unkeyed) {
                    assert_eq!(
                        session.state.selection.candidate_index_for_key_slot(slot),
                        Some(start + position),
                        "{layout:?} page {page} key {slot}"
                    );
                }
                let clicked = table_of(click_from_panel(
                    &session.runtime,
                    &mut session.state,
                    position,
                ));
                assert_eq!(
                    clicked.cursor as usize,
                    start + position,
                    "{layout:?} page {page} click {position}"
                );
            }
        }
    }
}

fn table_of(emits: Vec<Emit>) -> LookupTableContent {
    emits
        .into_iter()
        .find_map(|emit| match emit {
            Emit::LookupTable(table) => Some(table),
            _ => None,
        })
        .expect("a list")
}
