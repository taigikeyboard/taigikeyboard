//! One tab's input session: the shared `taigi_desktop_core::session` with the
//! browser's clock, its settings document and its key events. One textarea,
//! so one context token.

use std::sync::Arc;

use taigi_desktop_core::composing::{Clock, ContextToken};
use taigi_desktop_core::keys::{
    CandidateNavigation, ComposingKeyBindings, ShiftTapTracker, ShortcutAction, VK_SHIFT_CODE,
};
use taigi_desktop_core::mode_indicator::ModeIndicator;
use taigi_desktop_core::platform::DesktopPlatform;
use taigi_desktop_core::runtime::{DesktopRuntime, RuntimeParts};
use taigi_desktop_core::session::{
    begin_session, click_from_panel, commit_composition, end_session, navigate_from_panel,
    process_key, refresh_composition, toggle_language_mode, tps_keyboard_press, tps_shift_tap,
    Emit, EngineState, ListSelection, SurroundingCursor,
};
use taigi_desktop_core::settings::{InputMode, SettingsProvider};

use crate::key::{
    core_tier_snapshot, is_mac_core_tier, shift_index, tps_punctuation_snapshot, BrowserKey,
    SHIFT_SCAN_CODES,
};
use crate::layout::{page_lengths, PageListLayout, TextRuler};
use crate::page_settings::PageSettings;
use crate::reply::{
    mode_line_json, telex_guide_json, tps_rows_json, wire_emit, wire_list, ModeText, Reply,
    WireLengths,
};
use crate::shortcuts::shortcuts;

const CONTEXT: ContextToken = ContextToken(1);
/// A stamp for the log only, until a page ships dictionaries of a version.
pub(crate) const DICTIONARY_VERSION: u32 = 1;

pub(crate) struct WebSession {
    runtime: DesktopRuntime,
    settings: PageSettings,
    clock: Arc<dyn Clock>,
    state: EngineState,
    shift_tap: ShiftTapTracker,
    /// Which Shift keys are down, left then right. `shiftKey` cannot say:
    /// it is true for the press of the first one too.
    shifts_down: [bool; 2],
}

impl WebSession {
    pub(crate) fn new(
        settings_json: &str,
        platform: DesktopPlatform,
        locale: String,
        clock: Arc<dyn Clock>,
        ruler: Arc<dyn TextRuler>,
    ) -> Result<Self, serde_json::Error> {
        let settings = PageSettings::from_json(settings_json)?;
        let runtime = DesktopRuntime::new(RuntimeParts {
            settings: Arc::new(settings.clone()),
            settings_store: Some(Box::new(settings.clone())),
            data_directory: None,
            // `DictionaryArtifacts::locate` needs a file system; the bytes
            // arrive after the page starts, and `Session.install` names them.
            dictionaries: Box::new(|| None),
            dictionary_version: DICTIONARY_VERSION,
            system_locale: Box::new(move || locale.clone()),
            platform,
            clock: Arc::clone(&clock),
        });
        Ok(Self {
            runtime,
            settings,
            clock,
            state: EngineState {
                // The page can reach the character before the caret.
                can_delete_surrounding: true,
                surrounding: SurroundingCursor::Unavailable,
                list_layout: Some(Arc::new(PageListLayout::new(ruler))),
                // The page's card, apart from the list (`telex_guide.js`).
                draws_telex_guide: true,
                ..EngineState::default()
            },
            shift_tap: ShiftTapTracker::default(),
            shifts_down: [false; 2],
        })
    }

    /// Install the developer page's comparison order and re-fetch the open
    /// list so the candidates follow it. `null` restores the engine's field
    /// order. The order lives on this thread only.
    pub(crate) fn set_sort_order(&mut self, json: &str) -> Result<String, String> {
        if json == "null" {
            dispatch::reset_dev_sort_order();
        } else {
            let names: Vec<String> =
                serde_json::from_str(json).map_err(|error| error.to_string())?;
            let fields: Vec<&str> = names.iter().map(String::as_str).collect();
            if !dispatch::set_dev_sort_order(&fields) {
                return Err("sort order".into());
            }
        }
        let emits = refresh_composition(&self.runtime, CONTEXT, &mut self.state);
        Ok(self.reply(true, &emits, None))
    }

    /// The custom dictionary, newest edit first, as `{ "entries": [{ "id",
    /// "roman", "displayRoman", "hanji" }] }`: `roman` as saved,
    /// `displayRoman` in the settings input mode.
    pub(crate) fn list_custom_entries(&self) -> Result<String, String> {
        let mode = self.runtime.settings.current().engine_settings().input_mode;
        let listing = taigi_desktop_core::engine::user_data::list_custom_entries("", 200, 0, mode)
            .map_err(|error| error.to_string())?;
        let entries: Vec<serde_json::Value> = listing
            .entries
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "id": entry.id,
                    "roman": entry.roman,
                    "displayRoman": entry.display_roman,
                    "hanji": entry.hanji,
                })
            })
            .collect();
        Ok(serde_json::json!({ "entries": entries }).to_string())
    }

    /// Adds a custom word and fetches the open list again. A word already
    /// stored with the same romanization and Hanji is left as it is.
    pub(crate) fn save_custom_entry(&mut self, roman: &str, hanji: &str) -> Result<String, String> {
        let roman = roman.trim();
        let hanji = hanji.trim();
        let stored = taigi_desktop_core::engine::user_data::list_custom_entries(
            roman,
            50,
            0,
            taigi_desktop_core::settings::InputMode::Tl,
        )
        .map_err(|error| error.to_string())?;
        let already = stored
            .entries
            .iter()
            .any(|entry| entry.roman == roman && entry.hanji == hanji);
        if !already {
            taigi_desktop_core::engine::user_data::save_custom_entry("", roman, hanji)
                .map_err(|error| error.to_string())?;
        }
        let emits = refresh_composition(&self.runtime, CONTEXT, &mut self.state);
        Ok(self.reply(true, &emits, None))
    }

    /// Removes one custom word and fetches the open list again.
    pub(crate) fn delete_custom_entry(&mut self, id: &str) -> Result<String, String> {
        taigi_desktop_core::engine::user_data::delete_custom_entry(id)
            .map_err(|error| error.to_string())?;
        let emits = refresh_composition(&self.runtime, CONTEXT, &mut self.state);
        Ok(self.reply(true, &emits, None))
    }

    /// Empties word frequency, next-word association and learned phrases.
    /// Custom words stay. The open list is fetched again, so a weight that
    /// came from a pick is gone.
    pub(crate) fn clear_learning_records(&mut self) -> Result<String, String> {
        taigi_desktop_core::engine::user_data::clear_learning_records()
            .map_err(|error| error.to_string())?;
        let emits = refresh_composition(&self.runtime, CONTEXT, &mut self.state);
        Ok(self.reply(true, &emits, None))
    }

    /// The open composition's segmentation and candidate order, JSON, or
    /// `null` when nothing is being composed. The dev page draws it.
    pub(crate) fn explain(&self) -> String {
        let Some(coordinator) = self.runtime.try_coordinator() else {
            return "null".into();
        };
        let Some(manager) = coordinator.manager_ref(CONTEXT) else {
            return "null".into();
        };
        let generation = manager.generation();
        drop(coordinator);
        let settings = self.runtime.settings.current().engine_settings();
        let config = taigi_desktop_core::engine::app_config(&settings);
        dispatch::explain_composition(
            &config,
            generation,
            self.clock.now_ms(),
            !settings.is_literal_roman_candidate_enabled,
        )
        .unwrap_or_else(|| "null".into())
    }

    pub(crate) fn key_down(&mut self, key: &BrowserKey) -> String {
        self.observe_press(key);
        let Some(snapshot) = key.snapshot(self.runtime.platform()) else {
            return self.reply(false, &[], None);
        };
        let platform = self.runtime.platform();
        let document = self.runtime.settings.current();
        // A chord as pressed comes first, so a stored ⌃⌘ row keeps its action.
        // The rewrite only stands for a chord that exists: ⌃⌘F and the like
        // stay the browser's.
        let as_pressed = ShortcutAction::matching(&snapshot, &document, platform);
        // The Mac app has no ⌃⌥ tier, so the page has none there either.
        if as_pressed.is_some() && is_mac_core_tier(&snapshot, platform) {
            return self.reply(false, &[], None);
        }
        let rewritten = core_tier_snapshot(&snapshot, platform)
            .filter(|_| as_pressed.is_none())
            .and_then(|rewritten| {
                let action = ShortcutAction::matching(&rewritten, &document, platform)?;
                Some((action, rewritten))
            });
        let (action, snapshot) = match rewritten {
            Some((action, rewritten)) => (Some(action), rewritten),
            None => (as_pressed, snapshot),
        };
        // The page's TPS punctuation chord (USER 2026-12-21): Ctrl on the
        // number row, `/`, `-`, `=` types its Shift mark; ⌥ instead of ⌃ on a
        // Mac. A chord the user recorded keeps its action, as the core reads
        // bindings before its own chord (`ComposingKeyIntent::intent` tier 4).
        let rewritten =
            if action.is_none() && document.engine_settings().input_mode == InputMode::Tps {
                tps_punctuation_snapshot(key, &snapshot, platform)
            } else {
                None
            };
        let snapshot = match rewritten {
            Some(rewritten)
                if ComposingKeyBindings::from_document(&document, platform)
                    .action_for(&snapshot, platform)
                    .is_none() =>
            {
                rewritten
            }
            _ => snapshot,
        };
        // A toggle here, where the desktops open a window: a repeat would flip
        // it back. The core latches only its own toggles.
        if action == Some(ShortcutAction::OpenLastSettingsPane) && key.repeat {
            return self.reply(true, &[], None);
        }
        // The event says what the wire elsewhere cannot: this is a new press,
        // so a held chord's latch is over even if its release went to another
        // window.
        if !key.repeat {
            self.state.latched_chord = None;
        }
        let reply = process_key(&self.runtime, CONTEXT, &mut self.state, &snapshot);
        let announced = action
            .filter(|_| reply.emits.contains(&Emit::AnnounceMode))
            .and_then(|action| self.switched_label(action));
        self.reply(reply.handled, &reply.emits, announced)
    }

    /// What a chord just switched, and only that: the macOS and Windows flash
    /// (`TaigiInputController.performShortcutAction`, `perform_global`), not
    /// the whole mode line Linux shows in its panel (`mode_label`).
    fn switched_label(&self, action: ShortcutAction) -> Option<String> {
        let key = action.switched_label_key(&self.runtime.settings.current())?;
        Some(self.runtime.strings().resolve(key).to_owned())
    }

    /// The release: it ends a held chord, and may complete a Shift tap. Only
    /// a Shift release reaches the tracker: another key let go during the tap
    /// was pressed before it, and on Windows that release is never delivered
    /// (`OnTestKeyUp` answers false).
    pub(crate) fn key_up(&mut self, key: &BrowserKey) -> String {
        self.state.latched_chord = None;
        let Some(index) = shift_index(&key.code) else {
            return self.reply(false, &[], None);
        };
        self.shifts_down[index] = false;
        let now = self.now();
        let is_tap =
            self.shift_tap
                .take_tap_on_release(VK_SHIFT_CODE, SHIFT_SCAN_CODES[index], now);
        if !is_tap {
            return self.reply(false, &[], None);
        }
        if let Some(emits) = tps_shift_tap(&self.runtime, CONTEXT, &mut self.state) {
            return self.reply(true, &emits, None);
        }
        self.toggle_language_mode()
    }

    /// Taigi to English or back, as a Shift tap does. The browser extension
    /// calls it to put a reloaded tab back in the mode it was in.
    pub(crate) fn toggle_language_mode(&mut self) -> String {
        let emits = toggle_language_mode(&self.runtime, CONTEXT, &mut self.state);
        let label = self
            .runtime
            .strings()
            .resolve(self.state.language_mode.flash_label_key())
            .to_owned();
        self.reply(true, &emits, Some(label))
    }

    pub(crate) fn click_candidate(&mut self, position: usize) -> String {
        let emits = click_from_panel(&self.runtime, &mut self.state, position);
        self.reply(true, &emits, None)
    }

    /// A click on the panel's page arrows.
    pub(crate) fn turn_page(&mut self, is_forward: bool) -> String {
        let direction = if is_forward {
            CandidateNavigation::PageDown
        } else {
            CandidateNavigation::PageUp
        };
        let emits = navigate_from_panel(&self.runtime, CONTEXT, &mut self.state, direction);
        self.reply(true, &emits, None)
    }

    pub(crate) fn viewport_scrolled(&mut self, offset: f32) {
        if let Some(model) = self.selection_mut().expandable_mut() {
            model.on_viewport_scrolled(offset);
        }
    }

    pub(crate) fn commit_composition(&mut self) -> String {
        let emits = commit_composition(&self.runtime, CONTEXT, &mut self.state);
        self.reply(true, &emits, None)
    }

    /// The host's text field took the composition as it stood (ChromeOS
    /// confirms the preedit itself on blur, as Linux frameworks do), so the
    /// engine drops its copy without a commit.
    pub(crate) fn end_session(&mut self) -> String {
        let emits = end_session(&self.runtime, CONTEXT, &mut self.state);
        self.clear_host_cursor();
        self.shift_tap.clear();
        self.shifts_down = [false; 2];
        self.reply(true, &emits, None)
    }

    /// A text field gained focus: end any prior live session first so an
    /// out-of-order focus cannot leak composition or auto-space arms across fields.
    pub(crate) fn begin_session(&mut self) -> String {
        let mut emits = end_session(&self.runtime, CONTEXT, &mut self.state);
        self.clear_host_cursor();
        self.shift_tap.clear();
        self.shifts_down = [false; 2];
        emits.extend(begin_session(&self.runtime, &mut self.state));
        self.reply(true, &emits, None)
    }

    /// A click on a cap of the TPS key panel, naming the glyph it types.
    pub(crate) fn tps_key_press(&mut self, glyph: &str) -> String {
        let emits = tps_keyboard_press(&self.runtime, CONTEXT, &mut self.state, glyph);
        self.reply(true, &emits, None)
    }

    /// A click on a `⇧` cap of the TPS key panel: converts the glyph before the
    /// caret as a Shift tap does, and nothing else. It never switches to
    /// English, where the panel's own caps type nothing.
    pub(crate) fn tps_shift_press(&mut self) -> String {
        let emits = tps_shift_tap(&self.runtime, CONTEXT, &mut self.state).unwrap_or_default();
        self.reply(true, &emits, None)
    }

    fn clear_host_cursor(&mut self) {
        self.state.surrounding = SurroundingCursor::Unavailable;
    }

    /// Updates the host cursor snapshot immediately before dispatching a key event.
    pub(crate) fn set_host_cursor(
        &mut self,
        available: bool,
        has_selection: bool,
        char_before: &str,
        char_after: &str,
        can_delete_surrounding: bool,
    ) {
        if has_selection {
            taigi_desktop_core::session::disarm_auto_space(&self.runtime, CONTEXT, &mut self.state);
            self.state.can_delete_surrounding = can_delete_surrounding;
            self.state.surrounding = SurroundingCursor::Selection;
            return;
        }
        self.state.can_delete_surrounding = can_delete_surrounding;
        self.state.surrounding = if available {
            SurroundingCursor::from_cursor(char_before, char_after)
        } else {
            SurroundingCursor::Unavailable
        };
    }

    /// Clears armed auto-space state and cached cursor context without clearing
    /// Shift-tap tracking (for caret jumps, field resets, or focus switches).
    pub(crate) fn disarm_auto_space(&mut self) {
        taigi_desktop_core::session::disarm_auto_space(&self.runtime, CONTEXT, &mut self.state);
        self.clear_host_cursor();
    }
    /// The caret or the text moved by anything but this page's own write, or
    /// a pointer went down. The auto-space swap deletes the character before
    /// the caret unseen, so the arm cannot outlive the caret it was set at. A
    /// Shift-click is a click, not a tap.
    pub(crate) fn caret_moved(&mut self) {
        self.disarm_auto_space();
        self.shift_tap.clear();
    }

    /// Clears a pending Shift-tap without disturbing auto-space arms (for
    /// pointers that land inside the IME's own panels).
    pub(crate) fn cancel_shift_tap(&mut self) {
        self.shift_tap.clear();
    }

    /// The window lost the keyboard: a key held across that is released
    /// somewhere else.
    pub(crate) fn focus_lost(&mut self) {
        self.state.latched_chord = None;
        self.shift_tap.clear();
        self.shifts_down = [false; 2];
    }

    /// The TPS key panel's rows under the current settings.
    pub(crate) fn tps_keyboard_rows(&self) -> String {
        let rules = self.runtime.settings.current().tps_swap_bopomofo_rules();
        tps_rows_json(rules)
    }

    /// The Telex guide's card in the display language.
    pub(crate) fn telex_guide(&self) -> String {
        telex_guide_json(&self.runtime.strings())
    }

    /// The mode chip under the editor, in the display language.
    pub(crate) fn mode_line(&self) -> String {
        let settings = self.runtime.settings.current();
        mode_line_json(
            &self.runtime.strings(),
            self.state.language_mode,
            settings.engine_settings().input_mode,
        )
    }

    /// The sidebar's Shortcuts section under the current document.
    pub(crate) fn shortcuts(&self, has_page_windows: bool) -> String {
        let wire = shortcuts(
            &self.settings.current(),
            &self.runtime.strings(),
            self.runtime.platform(),
            has_page_windows,
        );
        serde_json::to_string(&wire).expect("plain strings")
    }

    pub(crate) fn set_settings(&self, json: &str) -> Result<(), serde_json::Error> {
        self.settings.replace_from_json(json)
    }

    /// The selection over the list in view.
    fn selection(&self) -> &ListSelection {
        match &self.state.symbol_picker {
            Some(picker) => &picker.selection,
            None => &self.state.selection,
        }
    }

    fn selection_mut(&mut self) -> &mut ListSelection {
        match &mut self.state.symbol_picker {
            Some(picker) => &mut picker.selection,
            None => &mut self.state.selection,
        }
    }

    /// The indicator as things stand.
    pub(crate) fn mode_symbol(&self) -> &'static str {
        let settings = self.runtime.settings.current();
        ModeIndicator::of(&settings.engine_settings(), self.state.language_mode).symbol()
    }

    /// Every press reaches the tracker, before anything can give up on the
    /// key: the tap is made of a key the classifier never sees.
    fn observe_press(&mut self, key: &BrowserKey) {
        let shift = shift_index(&key.code);
        // Any other key is `(0, 0)`, which only has to differ from Shift.
        let (virtual_key, scan_code) =
            shift.map_or((0, 0), |index| (VK_SHIFT_CODE, SHIFT_SCAN_CODES[index]));
        let is_other_shift_down = shift.is_some_and(|index| self.shifts_down[1 - index]);
        let is_other_modifier_held = key.ctrl || key.alt || key.meta || is_other_shift_down;
        if let Some(index) = shift {
            self.shifts_down[index] = true;
        }
        let now = self.now();
        self.shift_tap.observe_key_down(
            virtual_key,
            scan_code,
            key.repeat,
            is_other_modifier_held,
            now,
        );
    }

    fn now(&self) -> u64 {
        u64::try_from(self.clock.now_ms()).unwrap_or(0)
    }

    /// `announced` is what the flash says, for a reply that announces.
    fn reply(&self, handled: bool, emits: &[Emit], announced: Option<String>) -> String {
        let mode = ModeText {
            symbol: self.mode_symbol(),
            label: announced.unwrap_or_default(),
        };
        // One reply can carry two tables (a picker going down, then the list),
        // and the model belongs to the one left on screen. The Telex guide
        // has no highlight and no model.
        let laid_out = emits
            .iter()
            .rposition(|emit| matches!(emit, Emit::LookupTable(table) if table.cursor_visible));
        let lengths = WireLengths::from(&page_lengths(&self.runtime.settings.current()));
        let reply = Reply {
            handled,
            emits: emits
                .iter()
                .enumerate()
                .map(|(index, emit)| {
                    let list = (laid_out == Some(index)).then(|| wire_list(self.selection()));
                    wire_emit(emit, &mode, list, lengths)
                })
                .collect(),
            settings: self.settings.take_unsent(),
        };
        // Strings and numbers only: this cannot fail.
        serde_json::to_string(&reply).unwrap_or_else(|_| String::from("{}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::ops::{Deref, DerefMut};
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::{Mutex, MutexGuard};
    use taigi_desktop_core::session::end_session;
    use taigi_desktop_core::settings::keys;
    use taigi_desktop_core::settings::presentation::output_script_label;
    use taigi_desktop_core::settings::{InputMode, SettingsProvider};

    use crate::layout::Measured;

    /// A clock the test moves: the tap window is what is under test.
    #[derive(Default)]
    struct TestClock(AtomicI64);

    impl Clock for TestClock {
        fn now_ms(&self) -> i64 {
            self.0.load(Ordering::Relaxed)
        }
    }

    /// The default layout never measures.
    #[derive(Debug)]
    struct NoRuler;

    impl TextRuler for NoRuler {
        fn measure(&self, _runs: &[(&str, f32)]) -> Option<Measured> {
            None
        }
    }

    /// The engine is one per process, whichever session drives it: tests take
    /// turns, and each leaves it idle for the next.
    static ENGINE: Mutex<()> = Mutex::new(());

    struct Fixture {
        session: WebSession,
        _turn: MutexGuard<'static, ()>,
    }

    impl Deref for Fixture {
        type Target = WebSession;

        fn deref(&self) -> &WebSession {
            &self.session
        }
    }

    impl DerefMut for Fixture {
        fn deref_mut(&mut self) -> &mut WebSession {
            &mut self.session
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let session = &mut self.session;
            end_session(&session.runtime, CONTEXT, &mut session.state);
        }
    }

    fn session_on(clock: Arc<TestClock>) -> Fixture {
        session_for(DesktopPlatform::Linux, clock)
    }

    fn session_for(platform: DesktopPlatform, clock: Arc<TestClock>) -> Fixture {
        let turn = ENGINE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let session =
            WebSession::new("{}", platform, "en".to_owned(), clock, Arc::new(NoRuler)).unwrap();
        Fixture {
            session,
            _turn: turn,
        }
    }

    fn session() -> Fixture {
        session_on(Arc::default())
    }

    fn press(key: &str, code: &str) -> BrowserKey {
        BrowserKey {
            key: key.to_owned(),
            code: code.to_owned(),
            ..BrowserKey::default()
        }
    }

    fn chord(key: &str, code: &str) -> BrowserKey {
        BrowserKey {
            ctrl: true,
            alt: true,
            ..press(key, code)
        }
    }

    fn parsed(reply: String) -> Value {
        serde_json::from_str(&reply).unwrap()
    }

    fn emit_types(reply: &Value) -> Vec<&str> {
        reply["emits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|emit| emit["type"].as_str().unwrap())
            .collect()
    }

    fn shift_tap(session: &mut WebSession) -> Value {
        let shift = BrowserKey {
            shift: true,
            ..press("Shift", "ShiftLeft")
        };
        session.key_down(&shift);
        parsed(session.key_up(&press("Shift", "ShiftLeft")))
    }

    #[test]
    fn a_letter_composes_and_a_modifier_is_nothing() {
        let mut session = session();
        let reply = parsed(session.key_down(&press("a", "KeyA")));
        assert_eq!(reply["handled"], true);
        assert_eq!(reply["emits"][0]["type"], "preedit");
        assert_eq!(reply["emits"][0]["text"], "a");
        let reply = parsed(session.key_down(&press("Control", "ControlLeft")));
        assert_eq!(reply["handled"], false);
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
    }

    #[test]
    fn a_shift_tap_switches_to_english_and_says_so() {
        // trace: `flash_label_key` → SettingsEnglishMode, en "English";
        // `ModeIndicator::English` symbol 英.
        let mut session = session();
        session.key_down(&press("a", "KeyA"));
        let reply = shift_tap(&mut session);
        let types = emit_types(&reply);
        assert!(types.contains(&"commit"), "{types:?}");
        let emits = reply["emits"].as_array().unwrap();
        let mode = &emits[emits.len() - 2];
        assert_eq!(mode["symbol"], "英");
        let announced = &emits[emits.len() - 1];
        assert_eq!(announced["type"], "announceMode");
        assert!(!announced["label"].as_str().unwrap().contains(" · "));
        assert_eq!(
            parsed(session.key_down(&press("b", "KeyB")))["handled"],
            false
        );
    }

    #[test]
    fn a_key_released_during_the_tap_leaves_it_a_tap() {
        // trace: a↓ Shift↓ a↑ Shift↑, typing rollover. Only a press
        // disqualifies (`shift_tap.rs`), and Windows never delivers the `a↑`.
        let mut session = session();
        session.key_down(&press("a", "KeyA"));
        session.key_down(&press("Shift", "ShiftLeft"));
        session.key_up(&press("a", "KeyA"));
        session.key_up(&press("Shift", "ShiftLeft"));
        assert!(session.state.language_mode.is_english());
    }

    #[test]
    fn the_symbol_follows_the_settings_and_the_language() {
        // trace: `ModeIndicator::symbol`: Tps 方, English 英.
        let mut session = typing_tps();
        assert_eq!(session.mode_symbol(), "方");
        shift_tap(&mut session);
        assert_eq!(session.mode_symbol(), "英");
    }

    #[test]
    fn the_mode_line_names_the_script_and_the_way_back() {
        // trace: en values — taigiMode "Taigi", tpsMode "Phonetic Symbols",
        // englishMode "English" (`i18n/settings.json`).
        let mut session = typing_tps();
        assert_eq!(
            parsed(session.mode_line()),
            json!({ "isEnglish": false, "mode": "Taigi", "script": "Phonetic Symbols", "other": "English" })
        );
        shift_tap(&mut session);
        assert_eq!(
            parsed(session.mode_line()),
            json!({ "isEnglish": true, "mode": "English", "script": "Phonetic Symbols", "other": "Taigi" })
        );
    }

    #[test]
    fn toggle_language_mode_flips_between_taigi_and_english() {
        let mut session = session();
        let to_english = parsed(session.toggle_language_mode());
        assert_eq!(to_english["handled"], true);
        assert_eq!(parsed(session.mode_line())["isEnglish"], true);
        assert_eq!(
            parsed(session.key_down(&press("a", "KeyA")))["handled"],
            false
        );

        let to_taigi = parsed(session.toggle_language_mode());
        assert_eq!(to_taigi["handled"], true);
        assert_eq!(parsed(session.mode_line())["isEnglish"], false);
        assert_eq!(
            parsed(session.key_down(&press("a", "KeyA")))["handled"],
            true
        );
    }

    #[test]
    fn shift_held_past_the_window_is_no_tap() {
        let clock = Arc::new(TestClock::default());
        let mut session = session_on(Arc::clone(&clock));
        session.key_down(&press("Shift", "ShiftLeft"));
        clock.0.store(500, Ordering::Relaxed);
        let reply = parsed(session.key_up(&press("Shift", "ShiftLeft")));
        assert_eq!(reply["handled"], false);
        assert!(!session.state.language_mode.is_english());
    }

    #[test]
    fn a_shift_under_a_chord_or_a_held_shift_is_no_tap() {
        let mut session = session();
        session.key_down(&press("Control", "ControlLeft"));
        session.key_down(&BrowserKey {
            ctrl: true,
            shift: true,
            ..press("Shift", "ShiftLeft")
        });
        session.key_up(&press("Shift", "ShiftLeft"));
        assert!(!session.state.language_mode.is_english());

        // Left held, a letter clears the tracker, right tapped.
        session.key_down(&press("Shift", "ShiftLeft"));
        session.key_down(&press("A", "KeyA"));
        session.key_down(&press("Shift", "ShiftRight"));
        session.key_up(&press("Shift", "ShiftRight"));
        assert!(!session.state.language_mode.is_english());
    }

    #[test]
    fn a_shift_click_is_no_tap() {
        let mut session = session();
        session.key_down(&press("Shift", "ShiftLeft"));
        session.caret_moved();
        session.key_up(&press("Shift", "ShiftLeft"));
        assert!(!session.state.language_mode.is_english());
    }

    #[test]
    fn the_window_taking_the_keyboard_forgets_what_was_held() {
        let mut session = session();
        session.key_down(&press("Shift", "ShiftLeft"));
        session.focus_lost();
        session.key_up(&press("Shift", "ShiftLeft"));
        assert!(!session.state.language_mode.is_english());
        assert_eq!(session.shifts_down, [false; 2]);
    }

    #[test]
    fn a_chord_that_writes_hands_the_document_back_once() {
        // trace: Ctrl+Alt+C = ToggleRomanization; TL → POJ.
        let mut session = session();
        let reply = parsed(session.key_down(&chord("c", "KeyC")));
        assert_eq!(reply["handled"], true);
        let document = reply["settings"].as_str().expect("the written document");
        assert!(document.contains("poj"), "{document}");
        let types = emit_types(&reply);
        assert_eq!(types.last(), Some(&"announceMode"));
        session.key_up(&chord("c", "KeyC"));
        assert!(parsed(session.key_down(&press("a", "KeyA")))
            .get("settings")
            .is_none());
    }

    fn announced(reply: &Value) -> &str {
        let emits = reply["emits"].as_array().unwrap();
        let last = &emits[emits.len() - 1];
        assert_eq!(last["type"], "announceMode");
        last["label"].as_str().unwrap()
    }

    #[test]
    fn a_chord_announces_only_what_it_switched() {
        // trace: `label_key`, en: POJ "Pe̍h-ōe-jī"; ` under side by side,
        // stored swap true → false = SettingsOutputScriptRoman; Ctrl+Alt+H from
        // side by side = the next display mode, resolved the same way.
        let mut session = session();
        let strings = session.runtime.strings();
        let romanization = strings.resolve(InputMode::Poj.label_key()).to_owned();
        let output_script = strings.resolve(output_script_label(false)).to_owned();
        let reply = parsed(session.key_down(&chord("c", "KeyC")));
        assert_eq!(announced(&reply), romanization);
        session.key_up(&chord("c", "KeyC"));

        let reply = parsed(session.key_down(&press("`", "Backquote")));
        assert_eq!(announced(&reply), output_script);
        session.key_up(&press("`", "Backquote"));

        let reply = parsed(session.key_down(&chord("h", "KeyH")));
        let display_mode = session
            .runtime
            .settings
            .current()
            .engine_settings()
            .candidate_display_mode;
        let expected = session.runtime.strings().resolve(display_mode.label_key());
        assert_eq!(announced(&reply), expected);
    }

    #[test]
    fn the_mac_app_chord_fires_and_a_browser_chord_stays_the_browsers() {
        // trace: Ctrl+Cmd+C → ⌃⌥C in the core tier = ToggleRomanization; TL →
        // POJ. Ctrl+Cmd+F matches nothing, so it goes out as it came.
        let mut session = session_for(DesktopPlatform::MacOS, Arc::default());
        let app_chord = |key: &str, code: &str| BrowserKey {
            ctrl: true,
            meta: true,
            ..press(key, code)
        };
        let reply = parsed(session.key_down(&app_chord("c", "KeyC")));
        assert_eq!(reply["handled"], true);
        assert_eq!(emit_types(&reply).last(), Some(&"announceMode"));
        session.key_up(&app_chord("c", "KeyC"));
        let reply = parsed(session.key_down(&app_chord("f", "KeyF")));
        assert_eq!(reply["handled"], false);
    }

    #[test]
    fn a_stored_control_command_row_outranks_the_rewrite() {
        // trace: raw `dc|0063` = ⌃⌘C on the Mac (`modifier_letters` d, c), on
        // ToggleTps; the rewrite would have read ⌃⌥C = ToggleRomanization.
        let mut session = session_for(DesktopPlatform::MacOS, Arc::default());
        session
            .settings
            .replace_from_json(r#"{"values":{"globalShortcut.toggleTps":"dc|0063"}}"#)
            .unwrap();
        let press = BrowserKey {
            ctrl: true,
            meta: true,
            ..press("c", "KeyC")
        };
        session.key_down(&press);
        let document = session.runtime.settings.current();
        assert_eq!(
            document.choice::<InputMode>(&keys::INPUT_MODE),
            InputMode::Tps
        );
    }

    #[test]
    fn a_held_toggle_fires_once_and_a_new_press_fires_again() {
        // trace: Ctrl+Alt+/ = ShowTelexGuide, `fires_once_per_press`. The
        // guide is the page's card, not a table: each firing is the settings
        // write that flips `telexGuideShown`, and nothing to draw.
        let mut session = session();
        let guide = chord("/", "Slash");
        let shown = |session: &WebSession| {
            session
                .runtime
                .settings
                .current()
                .bool(&keys::TELEX_GUIDE_SHOWN)
        };
        let reply = parsed(session.key_down(&guide));
        assert!(reply["settings"].is_string());
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
        assert!(shown(&session));
        let repeat = BrowserKey {
            repeat: true,
            ..guide.clone()
        };
        let reply = parsed(session.key_down(&repeat));
        assert_eq!(reply["handled"], true);
        assert!(reply["settings"].is_null());
        assert!(shown(&session));
        // Its release went to another window: this press is still a new one.
        assert!(parsed(session.key_down(&guide))["settings"].is_string());
        assert!(!shown(&session));
    }

    #[test]
    fn the_settings_chord_asks_for_the_sidebar_once_per_press() {
        let mut session = session();
        let reply = parsed(session.key_down(&chord("s", "KeyS")));
        assert_eq!(reply["handled"], true);
        assert_eq!(emit_types(&reply), ["openSettings"]);
        let held = BrowserKey {
            repeat: true,
            ..chord("s", "KeyS")
        };
        let reply = parsed(session.key_down(&held));
        assert_eq!(reply["handled"], true);
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
    }

    #[test]
    fn the_core_tier_does_nothing_on_a_mac() {
        // trace: ⌃⌥C reports `ç`, read back as `c` = ToggleRomanization in the
        // core's table; the Mac app has only ⌃⌘C.
        let mut session = session_for(DesktopPlatform::MacOS, Arc::default());
        let reply = parsed(session.key_down(&chord("ç", "KeyC")));
        assert_eq!(reply["handled"], false);
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
        let document = session.runtime.settings.current();
        assert_eq!(
            document.choice::<InputMode>(&keys::INPUT_MODE),
            InputMode::Tl
        );
    }

    fn typing_tps() -> Fixture {
        let session = session();
        session
            .set_settings(r#"{"values":{"inputMode":"tps"}}"#)
            .unwrap();
        session
    }

    #[test]
    fn a_key_cap_click_types_its_glyph_and_lights_its_cap() {
        // trace: tps_keyboard_rows ROWS[0] "1234567890-=", '8' → ㄚ at cap 7.
        let mut session = typing_tps();
        let reply = parsed(session.tps_key_press("ㄚ"));
        let emits = reply["emits"].as_array().unwrap();
        let lit = emits
            .iter()
            .find(|emit| emit["type"] == "tpsKeyboardCapTyped")
            .expect("the cap lights");
        assert_eq!((&lit["row"], &lit["cap"]), (&json!(0), &json!(7)));
        assert!(emit_types(&reply).contains(&"preedit"), "{reply}");
    }

    #[test]
    fn a_typed_key_lights_the_same_cap_a_click_does() {
        let mut session = typing_tps();
        let reply = parsed(session.key_down(&press("8", "Digit8")));
        assert!(
            emit_types(&reply).contains(&"tpsKeyboardCapTyped"),
            "{reply}"
        );
    }

    #[test]
    fn hyphen_only_tps_commits_and_passes_arrows_like_poj() {
        let right = press("ArrowRight", "ArrowRight");

        let mut poj = session();
        poj.set_settings(r#"{"values":{"inputMode":"poj"}}"#)
            .unwrap();
        poj.key_down(&press("-", "Minus"));
        let poj_reply = parsed(poj.key_down(&right));
        assert_eq!(poj_reply["handled"], false);
        assert_eq!(emit_types(&poj_reply), ["clearPreedit", "commit"]);
        assert_eq!(poj_reply["emits"][1]["text"], "-");
        drop(poj);

        let mut tps = typing_tps();
        tps.key_down(&press("=", "Equal"));
        let tps_reply = parsed(tps.key_down(&right));
        assert_eq!(tps_reply["handled"], false);
        assert_eq!(emit_types(&tps_reply), ["clearPreedit", "commit"]);
        assert_eq!(tps_reply["emits"][1]["text"], "-");
    }

    #[test]
    fn a_key_cap_click_outside_tps_does_nothing() {
        let reply = parsed(session().tps_key_press("ㄚ"));
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
    }

    #[test]
    fn a_key_cap_click_off_the_layout_does_nothing() {
        let reply = parsed(typing_tps().tps_key_press("a"));
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
    }

    #[test]
    fn a_key_cap_click_in_english_mode_does_nothing() {
        let mut session = typing_tps();
        let typist = &mut *session;
        toggle_language_mode(&typist.runtime, CONTEXT, &mut typist.state);
        let reply = parsed(session.tps_key_press("ㄚ"));
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
    }

    #[test]
    fn a_key_cap_click_takes_the_picker_down_first() {
        let mut session = typing_tps();
        session.key_down(&chord(",", "Comma"));
        assert!(session.state.symbol_picker.is_some());
        let reply = parsed(session.tps_key_press("ㄚ"));
        assert!(session.state.symbol_picker.is_none());
        assert_eq!(emit_types(&reply).first(), Some(&"hideLookupTable"));
        assert!(emit_types(&reply).contains(&"preedit"), "{reply}");
    }

    #[test]
    fn a_click_with_no_list_up_does_nothing() {
        let reply = parsed(session().click_candidate(0));
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
    }

    #[test]
    fn a_page_arrow_with_no_list_up_does_nothing() {
        let reply = parsed(session().turn_page(true));
        assert_eq!(emit_types(&reply), Vec::<&str>::new());
    }

    #[test]
    fn the_caret_moving_spends_the_auto_space_arm() {
        let mut session = session();
        session.state.armed_auto_space = true;
        session.state.composing_auto_space = true;
        session.caret_moved();
        assert!(!session.state.armed_auto_space);
        assert!(!session.state.composing_auto_space);
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    #[test]
    fn leading_hyphen_commits_swallow_armed_space_and_preserve_on_cancel_backspace_or_caret_move() {
        let mut session = session();
        session
            .set_settings(r#"{"values":{"autoSpaceEnabled":true}}"#)
            .unwrap();
        let shift_enter = BrowserKey {
            shift: true,
            ..press("Enter", "Enter")
        };

        // Raw Shift+Enter `--ah` after an auto-spaced commit swallows and re-arms.
        session.key_down(&press("t", "KeyT"));
        session.key_down(&press("a", "KeyA"));
        session.key_down(&press("i", "KeyI"));
        let committed_first = parsed(session.key_down(&shift_enter));
        assert!(emit_types(&committed_first).contains(&"commit"));
        assert!(session.state.armed_auto_space);
        session.set_host_cursor(true, false, " ", "", true);

        for (k, code) in [("-", "Minus"), ("-", "Minus"), ("a", "KeyA"), ("h", "KeyH")] {
            session.key_down(&press(k, code));
        }
        assert!(session.state.composing_auto_space);
        assert!(!session.state.armed_auto_space);
        let raw_commit = parsed(session.key_down(&shift_enter));
        assert_eq!(
            emit_types(&raw_commit),
            ["clearPreedit", "deleteSurrounding", "commit", "commit"]
        );
        assert_eq!(raw_commit["emits"][1]["offset"], -1);
        assert_eq!(raw_commit["emits"][1]["count"], 1);
        assert!(session.state.armed_auto_space);
        assert!(!session.state.composing_auto_space);
        session.set_host_cursor(true, false, " ", "", true);

        // Mid-composition punctuation under Hanji-first (`--ah` + `.` → `--ah。`) swallows
        // preceding auto space without leaving a trailing space. Under Roman-first, `.` leaves `. `
        // and re-arms.
        for (k, code) in [("-", "Minus"), ("-", "Minus"), ("a", "KeyA"), ("h", "KeyH")] {
            session.key_down(&press(k, code));
        }
        assert!(session.state.composing_auto_space);
        let full_width_punct = parsed(session.key_down(&press(".", "Period")));
        assert_eq!(
            emit_types(&full_width_punct),
            ["clearPreedit", "deleteSurrounding", "commit"]
        );
        assert_eq!(full_width_punct["emits"][1]["offset"], -1);
        assert_eq!(full_width_punct["emits"][1]["count"], 1);
        assert_eq!(full_width_punct["emits"][2]["text"], "--ah。");
        assert!(!session.state.armed_auto_space);

        // Toggle to Roman-first (`), re-arm via commit, and verify `--ah.` leaves `--ah. ` & re-arms.
        session.key_down(&press("`", "Backquote"));
        session.key_down(&press("a", "KeyA"));
        session.key_down(&shift_enter);
        assert!(session.state.armed_auto_space);
        session.set_host_cursor(true, false, " ", "", true);
        for (k, code) in [("-", "Minus"), ("-", "Minus"), ("a", "KeyA"), ("h", "KeyH")] {
            session.key_down(&press(k, code));
        }
        let spaced_punct = parsed(session.key_down(&press(".", "Period")));
        assert_eq!(
            emit_types(&spaced_punct),
            ["clearPreedit", "deleteSurrounding", "commit"]
        );
        assert_eq!(spaced_punct["emits"][2]["text"], "--ah. ");
        assert!(session.state.armed_auto_space);

        // `caret_moved()` disarms composing_auto_space so a later `-` commit keeps the space.
        session.key_down(&press("-", "Minus"));
        assert!(session.state.composing_auto_space);
        session.caret_moved();
        assert!(!session.state.composing_auto_space);
        let moved_commit = parsed(session.key_down(&shift_enter));
        assert!(!emit_types(&moved_commit).contains(&"deleteSurrounding"));

        // Plain letter (no leading `-`) also promotes `armed_auto_space` into `composing_auto_space`.
        session.state.armed_auto_space = true;
        session.key_down(&press("a", "KeyA"));
        assert!(!session.state.armed_auto_space);
        assert!(session.state.composing_auto_space);
        session.key_down(&press("Escape", "Escape"));
        assert!(!session.state.composing_auto_space);

        // Escape and Backspace-to-empty preserve preceding space and stay disarmed.
        session.state.armed_auto_space = true;
        session.key_down(&press("-", "Minus"));
        assert!(session.state.composing_auto_space);
        let cancelled = parsed(session.key_down(&press("Escape", "Escape")));
        assert!(!emit_types(&cancelled).contains(&"deleteSurrounding"));
        assert!(!session.state.composing_auto_space);
        assert!(!session.state.armed_auto_space);

        session.state.armed_auto_space = true;
        session.key_down(&press("-", "Minus"));
        assert!(session.state.composing_auto_space);
        let deleted = parsed(session.key_down(&press("Backspace", "Backspace")));
        assert!(!emit_types(&deleted).contains(&"deleteSurrounding"));
        assert!(!session.state.composing_auto_space);
        assert!(!session.state.armed_auto_space);
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
    #[test]
    fn the_first_idle_space_after_auto_space_is_swallowed_and_the_second_passes_through() {
        let mut session = session();
        session
            .set_settings(r#"{"values":{"autoSpaceEnabled":true}}"#)
            .unwrap();
        let shift_enter = BrowserKey {
            shift: true,
            ..press("Enter", "Enter")
        };
        let arm_roman_space = |session: &mut WebSession| {
            session.key_down(&press("t", "KeyT"));
            session.key_down(&press("a", "KeyA"));
            session.key_down(&press("i", "KeyI"));
            let _ = session.key_down(&shift_enter);
            assert!(session.state.armed_auto_space);
            session.set_host_cursor(true, false, " ", "", true);
        };

        arm_roman_space(&mut session);
        let first = parsed(session.key_down(&press(" ", "Space")));
        assert_eq!(first["handled"], true);
        assert_eq!(emit_types(&first), Vec::<&str>::new());
        assert!(!session.state.armed_auto_space);

        let second = parsed(session.key_down(&press(" ", "Space")));
        assert_eq!(second["handled"], false);
        assert_eq!(emit_types(&second), Vec::<&str>::new());

        // Caret moving disarms before idle Space arrives.
        arm_roman_space(&mut session);
        session.caret_moved();
        let after_move = parsed(session.key_down(&press(" ", "Space")));
        assert_eq!(after_move["handled"], false);

        // Shift+Space is never swallowed and spends the arm.
        arm_roman_space(&mut session);
        let shift_space = parsed(session.key_down(&BrowserKey {
            shift: true,
            ..press(" ", "Space")
        }));
        assert_eq!(shift_space["handled"], false);
        assert!(!session.state.armed_auto_space);
    }

    #[test]
    fn commit_composition_answers_the_commit() {
        let mut session = session();
        session.key_down(&press("a", "KeyA"));
        let reply = parsed(session.commit_composition());
        assert_eq!(emit_types(&reply), ["clearPreedit", "commit"]);
        assert_eq!(
            emit_types(&parsed(session.commit_composition())),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn end_session_drops_the_composition_without_a_commit() {
        let mut session = session();
        session.key_down(&press("a", "KeyA"));
        let ended = parsed(session.end_session());
        assert!(!emit_types(&ended).contains(&"commit"));
        let reply = parsed(session.key_down(&press("b", "KeyB")));
        let preedit = reply["emits"]
            .as_array()
            .unwrap()
            .iter()
            .find(|emit| emit["type"] == "preedit")
            .unwrap();
        // trace: "a" cancelled by end_session, so "b" opens a new composition.
        assert_eq!(preedit["text"], "b");
    }

    #[test]
    fn explain_names_the_buffer_being_composed() {
        let mut session = session();
        assert_eq!(session.explain(), "null");
        session.key_down(&press("a", "KeyA"));
        let view: Value = serde_json::from_str(&session.explain()).unwrap();
        assert_eq!(view["raw"], "a");
        assert!(view["cutBy"].is_string());
        let rows = view["candidates"].as_array().unwrap();
        for row in rows {
            assert!(row["sources"].is_array());
            assert!(row["rankingSource"].is_string());
            assert!(row["tier"].is_string());
            assert!(row["score"].is_number());
            assert!(row["frequency"].is_number());
            assert!(row["coverageBytes"].is_number());
            assert!(row["sourceRank"].is_number());
            assert!(row["walkerCost"].is_null() || row["walkerCost"].is_number());
            assert!(row["syllables"].is_number());
        }
    }

    #[test]
    fn begin_session_answers_with_no_commit() {
        let mut session = session();
        let reply = parsed(session.begin_session());
        assert!(!emit_types(&reply).contains(&"commit"));
    }

    #[test]
    fn the_pages_settings_are_read_at_the_next_key() {
        let session = session();
        session
            .set_settings(r#"{"values":{"inputMode":"poj"}}"#)
            .unwrap();
        let settings = session.runtime.settings.current();
        assert_eq!(settings.choice(&keys::INPUT_MODE), InputMode::Poj);
        assert!(session.set_settings("{").is_err());
    }

    #[test]
    fn a_malformed_document_is_refused_at_the_start() {
        let clock: Arc<TestClock> = Arc::default();
        let ruler = Arc::new(NoRuler);
        assert!(
            WebSession::new("{", DesktopPlatform::Linux, "en".to_owned(), clock, ruler).is_err()
        );
    }

    #[test]
    fn tps_auto_correct_off_keeps_typed_glyphs_and_rule_four() {
        let preedit_text = |reply: Value| -> String {
            reply["emits"]
                .as_array()
                .unwrap()
                .iter()
                .rfind(|emit| emit["type"] == "preedit")
                .unwrap()["text"]
                .as_str()
                .unwrap()
                .to_owned()
        };

        {
            let mut on = typing_tps();
            on.key_down(&press("8", "Digit8"));
            let on_reply = parsed(on.key_down(&press("2", "Digit2")));
            assert_eq!(preedit_text(on_reply), "ㄚㆵ");
        }

        {
            let mut off_rule2 = session();
            off_rule2
                .set_settings(r#"{"values":{"inputMode":"tps","tpsAutoCorrectEnabled":false}}"#)
                .unwrap();
            off_rule2.key_down(&press("8", "Digit8"));
            off_rule2.key_down(&press("2", "Digit2"));
            let rule2_reply = parsed(off_rule2.key_down(&press("u", "KeyU")));
            assert_eq!(preedit_text(rule2_reply), "ㄚㄉㄧ");
        }

        {
            let mut off_rule1 = session();
            off_rule1
                .set_settings(r#"{"values":{"inputMode":"tps","tpsAutoCorrectEnabled":false}}"#)
                .unwrap();
            off_rule1.key_down(&press("y", "KeyY"));
            let rule1_reply = parsed(off_rule1.key_down(&press("u", "KeyU")));
            assert_eq!(preedit_text(rule1_reply), "ㄗㄧ");
        }

        {
            let mut rule6_off = session();
            rule6_off
                .set_settings(r#"{"values":{"inputMode":"tps","tpsAutoCorrectEnabled":false}}"#)
                .unwrap();
            rule6_off.key_down(&press("e", "KeyE"));
            rule6_off.key_down(&press("8", "Digit8"));
            rule6_off.key_down(&press("g", "KeyG"));
            let rule6_reply = parsed(rule6_off.key_down(&press("7", "Digit7")));
            assert_eq!(preedit_text(rule6_reply), "ㄍㄚㆵ\u{02d9}");
        }

        {
            let mut per_rule = session();
            per_rule
                .set_settings(
                    r#"{"values":{"inputMode":"tps","tpsAutoCorrectStopTEnabled":false}}"#,
                )
                .unwrap();
            per_rule.key_down(&press("y", "KeyY"));
            per_rule.key_down(&press("u", "KeyU"));
            per_rule.key_down(&press("8", "Digit8"));
            let per_rule_reply = parsed(per_rule.key_down(&press("2", "Digit2")));
            assert_eq!(preedit_text(per_rule_reply), "ㄐㄧㄚㄉ");
        }
    }

    #[test]
    fn tps_slash_types_ng_and_shifted_slash_types_ing() {
        let preedit_text = |reply: Value| -> String {
            reply["emits"]
                .as_array()
                .unwrap()
                .iter()
                .rfind(|emit| emit["type"] == "preedit")
                .unwrap()["text"]
                .as_str()
                .unwrap()
                .to_owned()
        };

        {
            let mut bare = typing_tps();
            let reply = parsed(bare.key_down(&press("/", "Slash")));
            assert_eq!(preedit_text(reply), "ㆭ");
        }

        {
            let mut shifted = typing_tps();
            let reply = parsed(shifted.key_down(&BrowserKey {
                shift: true,
                ..press("?", "Slash")
            }));
            assert_eq!(preedit_text(reply), "ㄥ");
        }
    }

    #[test]
    fn tps_punctuation_chords_type_full_width_marks_on_web() {
        let committed_text = |reply: &Value| -> Option<String> {
            reply["emits"]
                .as_array()?
                .iter()
                .find(|emit| emit["type"] == "commit")?["text"]
                .as_str()
                .map(str::to_owned)
        };

        // Non-Mac TPS: Ctrl on bare keys types their Shift mark; `;` stays `；`.
        {
            let mut session = typing_tps();
            let cases = [
                ("1", "Digit1", "！"),
                ("2", "Digit2", "＠"),
                ("3", "Digit3", "＃"),
                ("4", "Digit4", "＄"),
                ("5", "Digit5", "％"),
                ("6", "Digit6", "……"),
                ("7", "Digit7", "＆"),
                ("8", "Digit8", "＊"),
                ("9", "Digit9", "（"),
                ("0", "Digit0", "）"),
                ("/", "Slash", "？"),
                ("-", "Minus", "——"),
                ("=", "Equal", "＋"),
                (";", "Semicolon", "；"),
            ];
            for (raw, code, expected) in cases {
                let reply = parsed(session.key_down(&BrowserKey {
                    ctrl: true,
                    ..press(raw, code)
                }));
                assert_eq!(reply["handled"], true, "{raw}");
                assert_eq!(committed_text(&reply).as_deref(), Some(expected), "{raw}");
            }
        }

        // Mac TPS: Option replaces Control; Control on a mapped key passes through.
        {
            let session = session_for(DesktopPlatform::MacOS, Arc::default());
            session
                .set_settings(r#"{"values":{"inputMode":"tps"}}"#)
                .unwrap();
            let mut session = session;

            let opt_one = parsed(session.key_down(&BrowserKey {
                alt: true,
                ..press("¡", "Digit1")
            }));
            assert_eq!(opt_one["handled"], true);
            assert_eq!(committed_text(&opt_one).as_deref(), Some("！"));

            let opt_comma = parsed(session.key_down(&BrowserKey {
                alt: true,
                ..press("≤", "Comma")
            }));
            assert_eq!(opt_comma["handled"], true);
            assert_eq!(committed_text(&opt_comma).as_deref(), Some("，"));

            let ctrl_comma = parsed(session.key_down(&BrowserKey {
                ctrl: true,
                ..press(",", "Comma")
            }));
            assert_eq!(ctrl_comma["handled"], false);
            assert_eq!(committed_text(&ctrl_comma), None);
        }

        // TL mode: Ctrl+1 stays the host's.
        {
            let mut session = session();
            let reply = parsed(session.key_down(&BrowserKey {
                ctrl: true,
                ..press("1", "Digit1")
            }));
            assert_eq!(reply["handled"], false);
            assert_eq!(committed_text(&reply), None);
        }
    }

    #[test]
    fn a_recorded_composing_chord_is_not_rewritten_into_the_tps_mark() {
        use taigi_desktop_core::keys::{
            ChordField, ComposingAction, ComposingKeyChord, KeyModifiers,
        };
        let record = |platform: DesktopPlatform, key: &str| {
            let stored = ComposingKeyChord {
                key: key.into(),
                modifiers: KeyModifiers::CONTROL,
            }
            .raw_value(platform);
            let field = ComposingAction::CommitLiteral.settings_key_name(ChordField::First);
            json!({"values": {"inputMode": "tps", field: stored}}).to_string()
        };

        {
            // Off a Mac, Ctrl+1 recorded: with nothing composing the binding has
            // nothing to do, and the press stays the host's instead of typing `！`.
            let session = session();
            session
                .set_settings(&record(DesktopPlatform::Linux, "1"))
                .unwrap();
            let mut session = session;
            let reply = parsed(session.key_down(&BrowserKey {
                ctrl: true,
                ..press("1", "Digit1")
            }));
            assert_eq!(reply["handled"], false);
        }
        {
            // On a Mac, ⌃, recorded is not handed to the browser as ⌥,: the core
            // reads it as the user's chord (here, idle, its own TPS mark).
            let session = session_for(DesktopPlatform::MacOS, Arc::default());
            session
                .set_settings(&record(DesktopPlatform::MacOS, ","))
                .unwrap();
            let mut session = session;
            let reply = parsed(session.key_down(&BrowserKey {
                ctrl: true,
                ..press(",", "Comma")
            }));
            assert_eq!(reply["handled"], true);
        }
    }
    fn shift_tap_side(session: &mut WebSession, code: &str) -> Value {
        let shift = BrowserKey {
            shift: true,
            ..press("Shift", code)
        };
        session.key_down(&shift);
        parsed(session.key_up(&press("Shift", code)))
    }

    fn last_preedit(reply: &Value) -> String {
        reply["emits"]
            .as_array()
            .unwrap()
            .iter()
            .rfind(|emit| emit["type"] == "preedit")
            .unwrap()["text"]
            .as_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn tps_shift_tap_converts_preedit_when_enabled_and_toggles_english_otherwise() {
        // Default ON under TPS: both ShiftLeft and ShiftRight convert in buffer
        // without toggling English.
        {
            let mut on = typing_tps();
            let first = parsed(on.key_down(&press("1", "Digit1")));
            assert_eq!(last_preedit(&first), "ㄅ");

            let left = shift_tap_side(&mut on, "ShiftLeft");
            assert_eq!(left["handled"], true);
            assert_eq!(last_preedit(&left), "ㆠ");
            assert!(!on.state.language_mode.is_english());

            let right = shift_tap_side(&mut on, "ShiftRight");
            assert_eq!(right["handled"], true);
            assert_eq!(last_preedit(&right), "ㆴ");
            assert!(!on.state.language_mode.is_english());

            let cycle_back = shift_tap_side(&mut on, "ShiftLeft");
            assert_eq!(cycle_back["handled"], true);
            assert_eq!(last_preedit(&cycle_back), "ㄅ");
            assert!(!on.state.language_mode.is_english());

            // Literal stop-coda cycling: ㄚㄅ -> ㄚㆴ -> ㄚㄅ -> ㄚㆠ -> ㄚㆴ.
            on.key_down(&press("Backspace", "Backspace"));
            on.key_down(&press("8", "Digit8"));
            let coda = parsed(on.key_down(&press("1", "Digit1")));
            assert_eq!(last_preedit(&coda), "ㄚㆴ");
            assert_eq!(last_preedit(&shift_tap_side(&mut on, "ShiftLeft")), "ㄚㄅ");
            assert_eq!(last_preedit(&shift_tap_side(&mut on, "ShiftRight")), "ㄚㆠ");
            assert_eq!(last_preedit(&shift_tap_side(&mut on, "ShiftLeft")), "ㄚㆴ");

            // Unmapped glyph in buffer (ㄤ) is an in-buffer no-op without toggling English.
            on.key_down(&press(";", "Semicolon"));
            let unmapped = shift_tap_side(&mut on, "ShiftLeft");
            assert_eq!(unmapped["handled"], true);
            assert!(!emit_types(&unmapped).contains(&"commit"));
            assert!(!on.state.language_mode.is_english());

            // Shift+e chord types ㆣ and release does not convert to ㆻ.
            on.key_down(&BrowserKey {
                shift: true,
                ..press("Shift", "ShiftLeft")
            });
            let typed = parsed(on.key_down(&BrowserKey {
                shift: true,
                ..press("E", "KeyE")
            }));
            assert_eq!(last_preedit(&typed), "ㄚㆴㄤㆣ");
            let released = parsed(on.key_up(&press("Shift", "ShiftLeft")));
            assert_eq!(released["handled"], false);
            assert!(!on.state.language_mode.is_english());

            // `ㄛ`, `ㄜ`, and `ㄇ` are unmapped in-buffer no-ops without toggling English.
            on.key_down(&press("i", "KeyI"));
            let o_noop = shift_tap_side(&mut on, "ShiftLeft");
            assert_eq!(o_noop["handled"], true);
            assert!(!emit_types(&o_noop).contains(&"commit"));
            assert!(!on.state.language_mode.is_english());
            on.key_down(&press("k", "KeyK"));
            let er_noop = shift_tap_side(&mut on, "ShiftRight");
            assert_eq!(er_noop["handled"], true);
            assert!(!emit_types(&er_noop).contains(&"commit"));
            assert!(!on.state.language_mode.is_english());
            on.key_down(&press("a", "KeyA"));
            let m_noop = shift_tap_side(&mut on, "ShiftLeft");
            assert_eq!(m_noop["handled"], true);
            assert!(!emit_types(&m_noop).contains(&"commit"));
            assert!(!on.state.language_mode.is_english());
        }

        // `ㄣ ↔ ㆬ` 2-cycle (without cycling into `ㄇ`).
        {
            let mut nasal = typing_tps();
            nasal.key_down(&press("p", "KeyP"));
            assert_eq!(last_preedit(&shift_tap_side(&mut nasal, "ShiftLeft")), "ㆬ");
            assert_eq!(
                last_preedit(&shift_tap_side(&mut nasal, "ShiftRight")),
                "ㄣ"
            );
        }

        // `ㄧ` cycle: default OFF is `ㄧ ↔ ㆪ`; ON is `ㄧ → ㆪ → ㆳ → ㄧ` (Shift tap and ⇧ cap).
        {
            let mut inn_off = typing_tps();
            inn_off.key_down(&press("u", "KeyU"));
            assert_eq!(
                last_preedit(&shift_tap_side(&mut inn_off, "ShiftLeft")),
                "ㆪ"
            );
            assert_eq!(
                last_preedit(&shift_tap_side(&mut inn_off, "ShiftLeft")),
                "ㄧ"
            );
            assert_eq!(last_preedit(&parsed(inn_off.tps_shift_press())), "ㆪ");
            assert_eq!(last_preedit(&parsed(inn_off.tps_shift_press())), "ㄧ");

            inn_off
                .set_settings(
                    r#"{"values":{"inputMode":"tps","tpsManualConversionInnVariantEnabled":true}}"#,
                )
                .unwrap();
            assert_eq!(
                last_preedit(&shift_tap_side(&mut inn_off, "ShiftLeft")),
                "ㆪ"
            );
            assert_eq!(
                last_preedit(&shift_tap_side(&mut inn_off, "ShiftRight")),
                "ㆳ"
            );
            assert_eq!(
                last_preedit(&shift_tap_side(&mut inn_off, "ShiftLeft")),
                "ㄧ"
            );
            assert_eq!(last_preedit(&parsed(inn_off.tps_shift_press())), "ㆪ");
            assert_eq!(last_preedit(&parsed(inn_off.tps_shift_press())), "ㆳ");
            assert_eq!(last_preedit(&parsed(inn_off.tps_shift_press())), "ㄧ");
        }

        // Idle TPS Shift tap still toggles English.
        {
            let mut idle = typing_tps();
            shift_tap_side(&mut idle, "ShiftLeft");
            assert!(idle.state.language_mode.is_english());
        }

        // A ⇧ cap converts, and does nothing when idle or turned OFF.
        {
            let mut cap = typing_tps();
            assert!(emit_types(&parsed(cap.tps_shift_press())).is_empty());
            assert!(!cap.state.language_mode.is_english());
            cap.key_down(&press("1", "Digit1"));
            assert_eq!(last_preedit(&parsed(cap.tps_shift_press())), "ㆠ");
            cap.set_settings(
                r#"{"values":{"inputMode":"tps","tpsManualConversionEnabled":false}}"#,
            )
            .unwrap();
            assert!(emit_types(&parsed(cap.tps_shift_press())).is_empty());
            assert!(!cap.state.language_mode.is_english());
        }

        // Turned OFF: Shift tap while composing TPS commits and toggles English.
        {
            let mut off = typing_tps();
            off.set_settings(
                r#"{"values":{"inputMode":"tps","tpsManualConversionEnabled":false}}"#,
            )
            .unwrap();
            off.key_down(&press("1", "Digit1"));
            let reply = shift_tap_side(&mut off, "ShiftLeft");
            assert!(emit_types(&reply).contains(&"commit"));
            assert!(off.state.language_mode.is_english());
        }
    }

    #[test]
    fn host_cursor_guards_destructive_swallows_and_disarm() {
        let mut session = session();
        session
            .set_settings(r#"{"values":{"autoSpaceEnabled":true}}"#)
            .unwrap();
        let shift_enter = BrowserKey {
            shift: true,
            ..press("Enter", "Enter")
        };
        let arm = |session: &mut WebSession| {
            session.key_down(&press("t", "KeyT"));
            session.key_down(&press("a", "KeyA"));
            session.key_down(&press("i", "KeyI"));
            let _ = session.key_down(&shift_enter);
            assert!(session.state.armed_auto_space);
        };

        // Unavailable cursor refuses idle `.` swap and idle Space swallow.
        arm(&mut session);
        let punct_unavail = parsed(session.key_down(&press(".", "Period")));
        assert!(!emit_types(&punct_unavail).contains(&"deleteSurrounding"));

        arm(&mut session);
        session.set_host_cursor(false, false, "", "", true);
        let space_unavail = parsed(session.key_down(&press(" ", "Space")));
        assert_eq!(space_unavail["handled"], false);

        // NBSP and non-space characters refuse destructive swaps and swallows.
        for before in ["\u{00A0}", "a", " \u{0304}"] {
            arm(&mut session);
            session.set_host_cursor(true, false, before, "", true);
            let punct = parsed(session.key_down(&press(".", "Period")));
            assert!(
                !emit_types(&punct).contains(&"deleteSurrounding"),
                "period must not swallow {before:?}"
            );

            arm(&mut session);
            session.set_host_cursor(true, false, before, "", true);
            let space = parsed(session.key_down(&press(" ", "Space")));
            assert_eq!(space["handled"], false, "space must not swallow {before:?}");

            arm(&mut session);
            session.set_host_cursor(true, false, before, "", true);
            session.key_down(&press("-", "Minus"));
            session.key_down(&press("a", "KeyA"));
            let hyphen = parsed(session.key_down(&shift_enter));
            assert!(
                !emit_types(&hyphen).contains(&"deleteSurrounding"),
                "leading hyphen must not swallow {before:?}"
            );
        }

        // Strict ASCII space with available cursor allows the swap.
        arm(&mut session);
        session.set_host_cursor(true, false, " ", "", true);
        let punct_ok = parsed(session.key_down(&press(".", "Period")));
        assert!(emit_types(&punct_ok).contains(&"deleteSurrounding"));

        // `disarm_auto_space` clears armed state and invalidates cached cursor.
        arm(&mut session);
        session.set_host_cursor(true, false, " ", "", true);
        session.disarm_auto_space();
        assert!(!session.state.armed_auto_space);
        assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
        let after_disarm = parsed(session.key_down(&press(".", "Period")));
        assert!(!emit_types(&after_disarm).contains(&"deleteSurrounding"));

        // `begin_session` / `end_session` never leak prior field's cursor context.
        session.set_host_cursor(true, false, " ", "", true);
        session.begin_session();
        assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
        session.set_host_cursor(true, false, " ", "", true);
        session.end_session();
        assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
    }

    #[test]
    fn han_lo_look_behind_and_look_ahead_respect_combining_marks_nbsp_and_newlines() {
        let mut session = session();
        session
            .set_settings(r#"{"values":{"autoSpaceEnabled":true,"hanLoAutoSpaceEnabled":true}}"#)
            .unwrap();
        let shift_enter = BrowserKey {
            shift: true,
            ..press("Enter", "Enter")
        };
        let committed = |reply: &Value| -> String {
            reply["emits"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|emit| emit["type"] == "commit")
                .map(|emit| emit["text"].as_str().unwrap())
                .collect()
        };

        // Hanji (including supplementary plane) before raw Latin prepends a leading space.
        for before in ["我", "𣍐"] {
            session.set_host_cursor(true, false, before, "", true);
            session.key_down(&press("a", "KeyA"));
            let reply = parsed(session.key_down(&shift_enter));
            assert_eq!(committed(&reply), " a ", "before={before:?}");
        }

        // Latin (including decomposed combining marks) before raw Latin never prepends.
        for before in ["a", "guá", "m\u{0304}", "bô\u{0358}"] {
            session.set_host_cursor(true, false, before, "", true);
            session.key_down(&press("a", "KeyA"));
            let reply = parsed(session.key_down(&shift_enter));
            assert_eq!(committed(&reply), "a ", "before={before:?}");
        }

        // Horizontal whitespace (including NBSP) and attaching punctuation suppress trailing space.
        for after in [" ", "\u{00A0}", ",", "，", "。"] {
            session.set_host_cursor(true, false, "", after, true);
            session.key_down(&press("a", "KeyA"));
            let reply = parsed(session.key_down(&shift_enter));
            assert_eq!(committed(&reply), "a", "after={after:?}");
        }

        // Line breaks and opening brackets keep trailing space.
        for after in ["\n", "\r", "("] {
            session.set_host_cursor(true, false, "", after, true);
            session.key_down(&press("a", "KeyA"));
            let reply = parsed(session.key_down(&shift_enter));
            assert_eq!(committed(&reply), "a ", "after={after:?}");
        }
    }

    #[test]
    fn commit_then_pass_through_swallows_leading_hyphen_and_disarms() {
        let mut session = session();
        session
            .set_settings(r#"{"values":{"autoSpaceEnabled":true}}"#)
            .unwrap();
        let shift_enter = BrowserKey {
            shift: true,
            ..press("Enter", "Enter")
        };
        let arm = |session: &mut WebSession| {
            session.key_down(&press("t", "KeyT"));
            session.key_down(&press("a", "KeyA"));
            session.key_down(&press("i", "KeyI"));
            let _ = session.key_down(&shift_enter);
            assert!(session.state.armed_auto_space);
        };
        let committed = |reply: &Value| -> String {
            reply["emits"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|emit| emit["type"] == "commit")
                .map(|emit| emit["text"].as_str().unwrap())
                .collect()
        };

        for buffer in ["-", "--", "-xyz"] {
            arm(&mut session);
            session.set_host_cursor(true, false, " ", "", true);
            for ch in buffer.chars() {
                let code = match ch {
                    '-' => "Minus".to_owned(),
                    c => format!("Key{}", c.to_ascii_uppercase()),
                };
                session.key_down(&press(&ch.to_string(), &code));
            }
            let reply = parsed(session.key_down(&press("Enter", "Enter")));
            assert_eq!(reply["handled"], false, "buffer={buffer:?}");
            assert!(
                emit_types(&reply).contains(&"deleteSurrounding"),
                "buffer={buffer:?} must swallow preceding space"
            );
            assert_eq!(committed(&reply), buffer, "buffer={buffer:?}");
            assert!(
                !session.state.armed_auto_space,
                "buffer={buffer:?} must disarm"
            );

            // Follow-up `.` and `Space` must neither swap nor swallow.
            session.set_host_cursor(true, false, " ", "", true);
            let dot = parsed(session.key_down(&press(".", "Period")));
            assert!(
                !emit_types(&dot).contains(&"deleteSurrounding"),
                "buffer={buffer:?} dot must not swap"
            );
            session.set_host_cursor(true, false, " ", "", true);
            let space = parsed(session.key_down(&press(" ", "Space")));
            assert_eq!(
                space["handled"], false,
                "buffer={buffer:?} space must not swallow"
            );
        }

        // Strict ASCII space guard: NBSP before the caret must not be swallowed.
        arm(&mut session);
        session.set_host_cursor(true, false, "\u{00A0}", "", true);
        session.key_down(&press("-", "Minus"));
        let nbsp_reply = parsed(session.key_down(&press("Enter", "Enter")));
        assert_eq!(nbsp_reply["handled"], false);
        assert!(!emit_types(&nbsp_reply).contains(&"deleteSurrounding"));
        assert_eq!(committed(&nbsp_reply), "-");
    }

    #[test]
    fn tps_mode_ignores_all_three_auto_space_switches() {
        let mut session = session();
        session
            .set_settings(
                r#"{"values":{"inputMode":"tps","autoSpaceEnabled":true,"hanLoAutoSpaceEnabled":true,"hanLoInWordHyphenEnabled":true}}"#,
            )
            .unwrap();
        let shift_enter = BrowserKey {
            shift: true,
            ..press("Enter", "Enter")
        };
        session.set_host_cursor(true, false, "我", "", true);
        session.key_down(&press("8", "Digit8"));
        let reply = parsed(session.key_down(&shift_enter));
        let text: String = reply["emits"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|emit| emit["type"] == "commit")
            .map(|emit| emit["text"].as_str().unwrap())
            .collect();
        assert!(
            !text.starts_with(' '),
            "TPS must not prepend space: {text:?}"
        );
        assert!(!text.ends_with(' '), "TPS must not append space: {text:?}");
        assert!(!session.state.armed_auto_space);
    }

    #[test]
    fn begin_session_isolates_prior_session_and_selection_disarms_auto_space() {
        let mut session = session();
        session
            .set_settings(r#"{"values":{"autoSpaceEnabled":true,"hanLoAutoSpaceEnabled":true}}"#)
            .unwrap();
        let shift_enter = BrowserKey {
            shift: true,
            ..press("Enter", "Enter")
        };

        // Start composing, hold composing_auto_space + Shift down in Field A,
        // then switch via begin_session().
        session.key_down(&press("t", "KeyT"));
        session.key_down(&press("a", "KeyA"));
        session.key_down(&press("i", "KeyI"));
        let _ = session.key_down(&shift_enter);
        assert!(session.state.armed_auto_space);
        session.key_down(&press("a", "KeyA"));
        assert!(taigi_desktop_core::session::is_composing(
            &session.runtime,
            CONTEXT
        ));
        assert!(session.state.composing_auto_space);
        session.key_down(&press("Shift", "ShiftLeft"));
        assert_eq!(session.shifts_down, [true, false]);
        session.set_host_cursor(true, false, " ", "", true);

        let _ = session.begin_session();
        assert!(!taigi_desktop_core::session::is_composing(
            &session.runtime,
            CONTEXT
        ));
        assert!(!session.state.armed_auto_space);
        assert!(!session.state.composing_auto_space);
        assert_eq!(session.shifts_down, [false, false]);
        assert_eq!(session.state.surrounding, SurroundingCursor::Unavailable);
        // Next field's first idle Space must not be swallowed.
        let space = parsed(session.key_down(&press(" ", "Space")));
        assert_eq!(space["handled"], false);

        // Active selection disarms RomanSpace and preserves SurroundingCursor::Selection.
        session.key_down(&press("t", "KeyT"));
        session.key_down(&press("a", "KeyA"));
        session.key_down(&press("i", "KeyI"));
        let _ = session.key_down(&shift_enter);
        assert!(session.state.armed_auto_space);
        session.set_host_cursor(false, true, "", "", true);
        assert_eq!(session.state.surrounding, SurroundingCursor::Selection);
        assert!(!session.state.armed_auto_space);
        let punct = parsed(session.key_down(&press(".", "Period")));
        assert!(!emit_types(&punct).contains(&"deleteSurrounding"));
        let after_sel_space = parsed(session.key_down(&press(" ", "Space")));
        assert_eq!(after_sel_space["handled"], false);
    }

    #[test]
    fn idle_alphanumeric_keys_prepend_han_lo_space_without_trailing_arm() {
        let mut session = session();
        session
            .set_settings(
                r#"{"values":{"toneInputScheme":"telex","autoSpaceEnabled":true,"hanLoAutoSpaceEnabled":true}}"#,
            )
            .unwrap();
        let shift_enter = BrowserKey {
            shift: true,
            ..press("Enter", "Enter")
        };
        let committed = |reply: &Value| -> String {
            reply["emits"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|emit| emit["type"] == "commit")
                .map(|emit| emit["text"].as_str().unwrap())
                .collect()
        };

        // Telex: 我 + q + w -> "我 qw", and subsequent Latin raw commit does not prepend.
        session.set_host_cursor(true, false, "我", "", true);
        let q = parsed(session.key_down(&press("q", "KeyQ")));
        assert_eq!(q["handled"], true);
        assert_eq!(committed(&q), " q");
        assert!(!session.state.armed_auto_space);
        session.set_host_cursor(true, false, "q", "", true);
        let w = parsed(session.key_down(&press("w", "KeyW")));
        assert_eq!(w["handled"], false);
        session.set_host_cursor(true, false, "w", "", true);
        session.key_down(&press("l", "KeyL"));
        session.key_down(&press("a", "KeyA"));
        session.key_down(&press("n", "KeyN"));
        session.key_down(&press("g", "KeyG"));
        session.key_down(&press("d", "KeyD"));
        let latin = parsed(session.key_down(&shift_enter));
        assert_eq!(committed(&latin), "lâng ", "{latin:?}");

        // Standard: 我 + 1 + 0 -> "我 10".
        session
            .set_settings(
                r#"{"values":{"toneInputScheme":"standard","autoSpaceEnabled":true,"hanLoAutoSpaceEnabled":true}}"#,
            )
            .unwrap();
        session.set_host_cursor(true, false, "我", "", true);
        let one = parsed(session.key_down(&press("1", "Digit1")));
        assert_eq!(one["handled"], true);
        assert_eq!(committed(&one), " 1");
        session.set_host_cursor(true, false, "1", "", true);
        let zero = parsed(session.key_down(&press("0", "Digit0")));
        assert_eq!(zero["handled"], false);

        // Digit before idle Hanji prepends space; digit before raw Latin prepends under Switch 1.
        session.set_host_cursor(true, false, "0", "", true);
        let hanji = parsed(session.key_down(&press("箍", "Unidentified")));
        assert_eq!(hanji["handled"], true);
        assert_eq!(committed(&hanji), " 箍");
        session.set_host_cursor(true, false, "0", "", true);
        session.key_down(&press("g", "KeyG"));
        session.key_down(&press("u", "KeyU"));
        session.key_down(&press("a", "KeyA"));
        session.key_down(&press("2", "Digit2"));
        let latin_after_digit = parsed(session.key_down(&shift_enter));
        assert_eq!(
            committed(&latin_after_digit),
            " guá ",
            "{latin_after_digit:?}"
        );

        // Telex idle `d` after ASCII digit stays unspaced (`3d`).
        session
            .set_settings(
                r#"{"values":{"toneInputScheme":"telex","autoSpaceEnabled":true,"hanLoAutoSpaceEnabled":true}}"#,
            )
            .unwrap();
        session.set_host_cursor(true, false, "3", "", true);
        assert_eq!(
            parsed(session.key_down(&press("d", "KeyD")))["handled"],
            false
        );

        // (ON, OFF): digit before idle Hanji does not prepend; digit before raw Latin still prepends.
        session
            .set_settings(
                r#"{"values":{"toneInputScheme":"standard","autoSpaceEnabled":true,"hanLoAutoSpaceEnabled":false}}"#,
            )
            .unwrap();
        session.set_host_cursor(true, false, "我", "", true);
        assert_eq!(
            parsed(session.key_down(&press("1", "Digit1")))["handled"],
            false
        );
        session.set_host_cursor(true, false, "0", "", true);
        assert_eq!(
            parsed(session.key_down(&press("箍", "Unidentified")))["handled"],
            false
        );
        session.set_host_cursor(true, false, "0", "", true);
        session.key_down(&press("g", "KeyG"));
        session.key_down(&press("u", "KeyU"));
        session.key_down(&press("a", "KeyA"));
        session.key_down(&press("2", "Digit2"));
        let on_off_latin_after_digit = parsed(session.key_down(&shift_enter));
        assert_eq!(
            committed(&on_off_latin_after_digit),
            " guá ",
            "{on_off_latin_after_digit:?}"
        );

        // (OFF, *, *) and TPS do not prepend before raw Latin after digit.
        session
            .set_settings(r#"{"values":{"autoSpaceEnabled":false,"hanLoAutoSpaceEnabled":false}}"#)
            .unwrap();
        session.set_host_cursor(true, false, "0", "", true);
        session.key_down(&press("g", "KeyG"));
        session.key_down(&press("u", "KeyU"));
        session.key_down(&press("a", "KeyA"));
        session.key_down(&press("2", "Digit2"));
        let off_latin_after_digit = parsed(session.key_down(&shift_enter));
        assert_eq!(
            committed(&off_latin_after_digit),
            "guá",
            "{off_latin_after_digit:?}"
        );

        session
            .set_settings(
                r#"{"values":{"inputMode":"tps","autoSpaceEnabled":true,"hanLoAutoSpaceEnabled":true}}"#,
            )
            .unwrap();
        session.set_host_cursor(true, false, "我", "", true);
        // Use a non-TPS-layout alphanumeric key (`é`); ASCII `1` types `ㄅ` under TPS.
        assert_eq!(
            parsed(session.key_down(&press("é", "Unidentified")))["handled"],
            false
        );
    }

    #[test]
    fn tps_direct_candidate_window_shows_on_typing_and_respects_master_toggle() {
        let mut session = session();
        // Direct mode ON with candidateWindowEnabled default (true): typing opens lookup table
        // with ⇧A..⇧W labels.
        session
            .set_settings(
                r#"{"values":{"inputMode":"tps","tpsDirectCandidateWindowEnabled":true}}"#,
            )
            .unwrap();
        let first = parsed(session.key_down(&press("1", "Digit1")));
        assert_eq!(first["handled"], true);
        let types = emit_types(&first);
        assert!(types.contains(&"preedit"), "{types:?}");
        // Escape cancels composition directly (clearPreedit, no longer composing).
        let esc = parsed(session.key_down(&press("Escape", "Escape")));
        assert_eq!(esc["handled"], true);
        assert!(emit_types(&esc).contains(&"clearPreedit"));

        // Shift + A while composing does not trigger Shift-tap English switch on release.
        session.key_down(&press("1", "Digit1"));
        session.key_down(&BrowserKey {
            shift: true,
            ..press("Shift", "ShiftLeft")
        });
        session.key_down(&BrowserKey {
            shift: true,
            ..press("A", "KeyA")
        });
        session.key_up(&press("Shift", "ShiftLeft"));
        assert!(!session.state.language_mode.is_english());
        session.key_down(&press("Escape", "Escape"));

        // Master candidateWindowEnabled OFF suppresses direct candidate window.
        session
            .set_settings(
                r#"{"values":{"inputMode":"tps","candidateWindowEnabled":false,"tpsDirectCandidateWindowEnabled":true}}"#,
            )
            .unwrap();
        let suppressed = parsed(session.key_down(&press("1", "Digit1")));
        assert_eq!(suppressed["handled"], true);
        assert!(!emit_types(&suppressed).contains(&"lookupTable"));
    }

    #[test]
    fn tps_swap_bopomofo_keys_remaps_typing_shift_manual_convert_panel_and_punctuation() {
        let mut session = session();
        session
            .set_settings(
                r#"{"values":{"inputMode":"tps","tpsSwapBopomofoKeysEnabled":true,"tpsAutoCorrectEnabled":false}}"#,
            )
            .unwrap();

        // 1. Base keys `t g b z p ' /` type standalone `ㆢㆣㆡㆠㆰㆱ` and `ㄫ`.
        for (raw, code, expected) in [
            ("t", "KeyT", "ㆢ"),
            ("g", "KeyG", "ㆣ"),
            ("b", "KeyB", "ㆡ"),
            ("z", "KeyZ", "ㆠ"),
            ("p", "KeyP", "ㆰ"),
            ("'", "Quote", "ㆱ"),
            ("/", "Slash", "ㄫ"),
        ] {
            let reply = parsed(session.key_down(&press(raw, code)));
            assert_eq!(reply["handled"], true, "{raw}");
            let preedit = reply["emits"]
                .as_array()
                .unwrap()
                .iter()
                .find(|emit| emit["type"] == "preedit")
                .expect("preedit");
            assert_eq!(preedit["text"], expected, "{raw}");
            if raw == "'" {
                // Flashing the 11th cap on row 2 (`'` → `ㆱ`).
                let cap = reply["emits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|emit| emit["type"] == "tpsKeyboardCapTyped")
                    .expect("cap flash");
                assert_eq!(cap["row"], 2);
                assert_eq!(cap["cap"], 10);
            }
            session.key_down(&press("Escape", "Escape"));
        }

        // 2. Shift layer: `ㄅㆴ`, `ㄉㆵ`, `ㄍㆻ`, `ㄏㆷ`, `ㄇㆬ`, `ㄋㄣ`, `ㄫㆭ`.
        for (raw, code, expected) in [
            ("!", "Digit1", "ㆴ"),
            ("@", "Digit2", "ㆵ"),
            ("E", "KeyE", "ㆻ"),
            ("C", "KeyC", "ㆷ"),
            ("A", "KeyA", "ㆬ"),
            ("S", "KeyS", "ㄣ"),
            ("?", "Slash", "ㆭ"),
        ] {
            let reply = parsed(session.key_down(&BrowserKey {
                shift: true,
                ..press(raw, code)
            }));
            assert_eq!(reply["handled"], true, "{raw}");
            let preedit = reply["emits"]
                .as_array()
                .unwrap()
                .iter()
                .find(|emit| emit["type"] == "preedit")
                .expect("preedit");
            assert_eq!(preedit["text"], expected, "{raw}");
            session.key_down(&press("Escape", "Escape"));
        }

        // 3. Manual conversion via Shift tap under swapped layout:
        //    `ㄅ ↔ ㆴ`, `ㄍ ↔ ㆻ`, `ㄇ ↔ ㆬ`, `ㄋ ↔ ㄣ`, `ㄫ → ㆭ → ㄥ → ㄫ`;
        //    `ㄎ`, `ㆠ`, `ㆣ`, `ㄐ`, `ㆢ`, `ㄗ`, `ㆡ`, `ㄢ`, `ㆰ`, `ㆲ`, `ㆱ` do not convert.
        for (raw, code, expected_first, expected_second) in [
            ("1", "Digit1", "ㆴ", "ㄅ"),
            ("e", "KeyE", "ㆻ", "ㄍ"),
            ("a", "KeyA", "ㆬ", "ㄇ"),
            ("s", "KeyS", "ㄣ", "ㄋ"),
        ] {
            session.key_down(&press(raw, code));
            let first = shift_tap(&mut session);
            assert_eq!(first["emits"][0]["text"], expected_first, "{raw} first");
            let second = shift_tap(&mut session);
            assert_eq!(second["emits"][0]["text"], expected_second, "{raw} second");
            session.key_down(&press("Escape", "Escape"));
        }
        session.key_down(&press("/", "Slash"));
        for expected in ["ㆭ", "ㄥ", "ㄫ"] {
            let step = shift_tap(&mut session);
            assert_eq!(step["emits"][0]["text"], expected, "ng cycle");
        }
        session.key_down(&press("Escape", "Escape"));
        for (raw, code) in [
            ("d", "KeyD"),
            ("t", "KeyT"),
            ("b", "KeyB"),
            ("r", "KeyR"),
            ("z", "KeyZ"),
            ("y", "KeyY"),
            ("g", "KeyG"),
            ("0", "Digit0"),
            ("p", "KeyP"),
            ("-", "Minus"),
            ("'", "Quote"),
        ] {
            session.key_down(&press(raw, code));
            let noop = shift_tap(&mut session);
            assert!(
                emit_types(&noop).is_empty(),
                "expected no conversion for {raw}, got {noop:?}"
            );
            session.key_down(&press("Escape", "Escape"));
        }

        // 4. Mini keyboard rows reflect the swapped layout live, and revert when OFF.
        let swapped_rows: Value = serde_json::from_str(&session.tps_keyboard_rows()).unwrap();
        assert_eq!(swapped_rows[0]["caps"][0]["shiftGlyph"], "ㆴ");
        assert_eq!(swapped_rows[1]["caps"][4]["glyph"], "ㆢ");
        assert_eq!(swapped_rows[2]["caps"].as_array().unwrap().len(), 11);
        assert_eq!(swapped_rows[2]["caps"][0]["shiftGlyph"], "ㆬ");
        assert_eq!(swapped_rows[2]["caps"][1]["shiftGlyph"], "ㄣ");
        assert_eq!(swapped_rows[2]["caps"][4]["glyph"], "ㆣ");
        assert_eq!(swapped_rows[2]["caps"][10]["label"], "'");
        assert_eq!(swapped_rows[2]["caps"][10]["glyph"], "ㆱ");
        assert_eq!(swapped_rows[3]["caps"][0]["glyph"], "ㆠ");
        assert_eq!(swapped_rows[3]["caps"][4]["glyph"], "ㆡ");

        // 5. Ctrl + `'` on Linux/Windows inserts `、` both idle and composing.
        let ctrl_quote_idle = parsed(session.key_down(&BrowserKey {
            ctrl: true,
            ..press("'", "Quote")
        }));
        assert_eq!(ctrl_quote_idle["handled"], true);
        assert_eq!(ctrl_quote_idle["emits"][0]["type"], "commit");
        assert_eq!(ctrl_quote_idle["emits"][0]["text"], "、");

        // Custom shortcut bound to Ctrl + `'` takes precedence over `、`.
        session
            .set_settings(
                r#"{"values":{"inputMode":"tps","tpsSwapBopomofoKeysEnabled":true,"composingShortcut.commitLiteral":"c|0027"}}"#,
            )
            .unwrap();
        session.key_down(&press("t", "KeyT"));
        let custom_ctrl = parsed(session.key_down(&BrowserKey {
            ctrl: true,
            ..press("'", "Quote")
        }));
        assert_eq!(custom_ctrl["handled"], true);
        let committed: Vec<&str> = custom_ctrl["emits"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|emit| emit["type"] == "commit")
            .map(|emit| emit["text"].as_str().unwrap())
            .collect();
        assert_eq!(committed, vec!["ㆢ"]);

        // Turning the switch OFF restores default layout and 10-cap home row.
        session
            .set_settings(r#"{"values":{"inputMode":"tps","tpsSwapBopomofoKeysEnabled":false}}"#)
            .unwrap();
        let default_rows: Value = serde_json::from_str(&session.tps_keyboard_rows()).unwrap();
        assert_eq!(default_rows[0]["caps"][0]["shiftGlyph"], "ㆠ");
        assert_eq!(default_rows[1]["caps"][4]["glyph"], "ㆴ");
        assert_eq!(default_rows[2]["caps"].as_array().unwrap().len(), 10);
    }

    #[test]
    fn tps_swap_bopomofo_keys_option_quote_inserts_ideographic_comma_unless_custom_bound_on_mac() {
        let mut session = session_for(DesktopPlatform::MacOS, Arc::default());
        session
            .set_settings(r#"{"values":{"inputMode":"tps","tpsSwapBopomofoKeysEnabled":true}}"#)
            .unwrap();

        // Bare `'` types `ㆱ`; Option + `'` (macOS reports `æ`) inserts `、`.
        let bare = parsed(session.key_down(&press("'", "Quote")));
        assert_eq!(bare["emits"][0]["text"], "ㆱ");
        session.key_down(&press("Escape", "Escape"));

        let opt_quote = parsed(session.key_down(&BrowserKey {
            alt: true,
            ..press("æ", "Quote")
        }));
        assert_eq!(opt_quote["handled"], true);
        assert_eq!(opt_quote["emits"][0]["type"], "commit");
        assert_eq!(opt_quote["emits"][0]["text"], "、");

        // Custom composing shortcut bound to Option + `'` wins over `、`.
        session
            .set_settings(
                r#"{"values":{"inputMode":"tps","tpsSwapBopomofoKeysEnabled":true,"composingShortcut.commitLiteral":"o|0027"}}"#,
            )
            .unwrap();
        session.key_down(&press("t", "KeyT"));
        let custom_opt = parsed(session.key_down(&BrowserKey {
            alt: true,
            ..press("æ", "Quote")
        }));
        assert_eq!(custom_opt["handled"], true);
        let committed: Vec<&str> = custom_opt["emits"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|emit| emit["type"] == "commit")
            .map(|emit| emit["text"].as_str().unwrap())
            .collect();
        assert_eq!(committed, vec!["ㆢ"]);
    }
}
