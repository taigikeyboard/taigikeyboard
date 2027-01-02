//! The composing orchestration against the REAL engine and dictionaries, with
//! in-memory ports and a recording executor. Ported from macOS's
//! `ComposingManagerTests` / `ComposingManagerCandidateTests` /
//! `ComposingManagerLearningTests` / `ComposingSessionCoordinatorTests`,
//! deleted with the Swift key path (P13); these tests now pin the rules.
//!
//! Same singleton discipline as `engine_roundtrip.rs`: one lock, one fresh
//! generation block per test.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use taigi_desktop_core::composing::{
    CandidateCommitOutcome, CandidateFetchOutcome, CandidateScript, Clock, ComposingEffectExecutor,
    ComposingManager, ComposingSessionCoordinator, ConfirmCompositionThenInsertOutcome,
    ContextToken, NextWordPort, TpsKeyOutcome,
};
use taigi_desktop_core::dictionary_artifacts::DictionaryArtifacts;
use taigi_desktop_core::engine::{self, ContinuousCandidate, Effect, RequestStamp};
use taigi_desktop_core::keys::CaretDirection;
use taigi_desktop_core::settings::{
    keys, CandidateDisplayMode, EngineSettings, InputMode, SettingsDocument, SettingsProvider,
};
use taigi_desktop_core::symbols::SymbolTable;

// Fixtures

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

/// Blocks of 100 so a manager's own `start_new_session` bumps never reach
/// the next test's block.
fn fresh_generation() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(100_000);
    NEXT.fetch_add(100, Ordering::Relaxed)
}

/// Settings a test can change mid-way; every read sees the latest document.
#[derive(Clone, Default)]
struct MutableSettings(Arc<Mutex<SettingsDocument>>);

impl MutableSettings {
    fn edit(&self, edit: impl FnOnce(&mut SettingsDocument)) {
        edit(&mut self.0.lock().unwrap());
    }
}

impl SettingsProvider for MutableSettings {
    fn current(&self) -> Arc<SettingsDocument> {
        Arc::new(self.0.lock().unwrap().clone())
    }
}

/// One next-word report the manager made itself. A composition's commits are
/// not among them: the engine applies their handshakes inside the composing
/// call (roadmap E2) — pinned by the engine's
/// `dispatch/tests/composing_next_word.rs`. What the engine learns from a
/// report — the window, noise, sentence ends — is the engine's
/// (`engine/nextword/src/decide.rs`); when the manager reports is the
/// desktop's.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Report {
    Typed { character: String, now_ms: i64 },
    Forgot,
}

/// What the manager handed on: each next-word report, and the clock. The
/// picks are the engine's to count (R5) — pinned by the engine's
/// `dispatch/tests/user_data_writes.rs` `engine_resolved_picks_are_counted_by_the_engine`.
#[derive(Default)]
struct Memory {
    reports: Mutex<Vec<Report>>,
    now_ms: Mutex<i64>,
}

impl Memory {
    /// The reported characters in order, `"∅"` for a forgotten context.
    fn reported(&self) -> Vec<String> {
        self.reports
            .lock()
            .unwrap()
            .iter()
            .map(|report| match report {
                Report::Typed { character, .. } => character.clone(),
                Report::Forgot => "∅".to_owned(),
            })
            .collect()
    }
}

#[derive(Clone)]
struct Handle(Arc<Memory>);

impl NextWordPort for Handle {
    fn character_typed(&self, character: &str, _settings: &EngineSettings, stamp: RequestStamp) {
        self.0.reports.lock().unwrap().push(Report::Typed {
            character: character.to_owned(),
            now_ms: stamp.now_ms,
        });
    }

    fn forget_context(&self, _settings: &EngineSettings, _stamp: RequestStamp) {
        self.0.reports.lock().unwrap().push(Report::Forgot);
    }
}

impl Clock for Handle {
    fn now_ms(&self) -> i64 {
        *self.0.now_ms.lock().unwrap()
    }
}

#[derive(Default)]
struct Recorder {
    effects: Vec<Effect>,
}

impl ComposingEffectExecutor for Recorder {
    fn execute(&mut self, effect: &Effect) {
        self.effects.push(effect.clone());
    }
}

impl Recorder {
    fn preedits(&self) -> Vec<&str> {
        self.effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::UpdatePreedit { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
    fn committed(&self) -> Vec<&str> {
        self.effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::CommitTextReplacingPreedit(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
    fn cleared(&self) -> bool {
        self.effects.contains(&Effect::ClearPreeditWithoutCommit)
    }
}

struct Rig {
    manager: ComposingManager,
    settings: MutableSettings,
    memory: Arc<Memory>,
    recorder: Recorder,
}

fn rig() -> Rig {
    let memory = Arc::new(Memory::default());
    *memory.now_ms.lock().unwrap() = 1_000;
    let handle = Handle(Arc::clone(&memory));
    let settings = MutableSettings::default();
    let manager = ComposingManager::new(
        Arc::new(settings.clone()),
        Box::new(handle.clone()),
        Arc::new(handle),
        fresh_generation(),
    );
    Rig {
        manager,
        settings,
        memory,
        recorder: Recorder::default(),
    }
}

impl Rig {
    /// The text `commit_composition` wrote, when it finalized.
    fn commit_composition(&mut self) -> Option<String> {
        self.manager
            .commit_composition(&mut self.recorder)
            .map(|commit| commit.document_text)
    }

    fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            self.manager
                .append(&character.to_string(), &mut self.recorder);
        }
    }

    fn candidates(&mut self) -> Vec<ContinuousCandidate> {
        match self.manager.fetch_candidates() {
            CandidateFetchOutcome::Found(candidates) => candidates,
            other => panic!("expected candidates, got {other:?}"),
        }
    }

    fn candidate(&mut self, hanji: &str) -> ContinuousCandidate {
        let candidates = self.candidates();
        candidates
            .iter()
            .find(|candidate| candidate.hanji.as_deref() == Some(hanji))
            .cloned()
            .unwrap_or_else(|| {
                panic!(
                    "{hanji} among {:?}",
                    candidates
                        .iter()
                        .map(|c| &c.display_text)
                        .collect::<Vec<_>>()
                )
            })
    }

    /// The engine's outcome, and the text this commit wrote to the document.
    fn commit(
        &mut self,
        candidate: &ContinuousCandidate,
        script: CandidateScript,
    ) -> (CandidateCommitOutcome, Option<String>) {
        let before = self.recorder.effects.len();
        let outcome = self
            .manager
            .commit_candidate(candidate, script, &mut self.recorder);
        let committed =
            self.recorder.effects[before..]
                .iter()
                .rev()
                .find_map(|effect| match effect {
                    Effect::CommitTextReplacingPreedit(text) => Some(text.clone()),
                    _ => None,
                });
        (outcome, committed)
    }

    /// The engine's auto-space verdict on a commit that must finalize.
    fn commit_verdict(&mut self, candidate: &ContinuousCandidate, script: CandidateScript) -> bool {
        match self.commit(candidate, script).0 {
            CandidateCommitOutcome::Finalized {
                earns_auto_space, ..
            } => earns_auto_space,
            other => panic!("expected a final commit, got {other:?}"),
        }
    }

    fn advance_clock(&self, ms: i64) {
        *self.memory.now_ms.lock().unwrap() += ms;
    }

    /// Switches to TPS and types `keys` through `TpsKey`.
    fn type_tps(&mut self, keys: &[&str]) {
        self.settings
            .edit(|document| document.set_choice(&keys::INPUT_MODE, InputMode::Tps));
        for key in keys {
            self.manager.tps_key(key, &mut self.recorder);
        }
    }

    /// Turns the default dictionary sources off — a change of the switches a
    /// held conversion was walked for.
    fn switch_dictionaries_off(&self) {
        self.settings.edit(|document| {
            for key in [
                &keys::IS_KAUTIAN_ENABLED,
                &keys::IS_TAIGITV_ENABLED,
                &keys::IS_ITAIGI_ENABLED,
                &keys::IS_KHIIN_ENABLED,
            ] {
                document.set_bool(key, false);
            }
        });
    }
}

/// `ㄍㄚ ㄅㄚ˫` — two closed readings; the preedit shows 家罷 (read by running).
const GA_BA: [&str; 6] = ["ㄍ", "ㄚ", " ", "ㄅ", "ㄚ", "˫"];

// ComposingManagerTests

#[test]
fn append_shows_the_preedit_and_mirrors_the_engine() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("tai5");
    assert!(rig.manager.is_composing());
    assert_eq!(rig.manager.raw_input(), "tai5");
    assert_eq!(rig.manager.display_text(), "tâi");
    assert_eq!(rig.recorder.preedits().last(), Some(&"tâi"));
}

/// `ㄍㄚ` then Space: the separator is taken and mirrored, hidden from the
/// preedit, and closes the reading, which the preedit shows converted
/// (Hanji conversion H1); a second Space is not taken and changes nothing on
/// screen. The refusal's caret reads the converted display.
#[test]
fn tps_key_reports_what_the_engine_did_with_it() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.settings
        .edit(|document| document.set_choice(&keys::INPUT_MODE, InputMode::Tps));
    let taken = TpsKeyOutcome::Taken;
    assert_eq!(rig.manager.tps_key("ㄍ", &mut rig.recorder), taken);
    assert_eq!(rig.manager.tps_key("ㄚ", &mut rig.recorder), taken);
    assert_eq!(rig.manager.tps_key(" ", &mut rig.recorder), taken);
    assert_eq!(rig.manager.raw_input(), "ㄍㄚ ");
    // trace (production dictionaries): `ㄍㄚ ` = ka, tone 1; 家 is counted more often than 加.
    assert_eq!(rig.manager.display_text(), "家");
    let effects_before = rig.recorder.effects.len();
    assert_eq!(
        rig.manager.tps_key(" ", &mut rig.recorder),
        TpsKeyOutcome::Refused {
            is_caret_at_end: true
        }
    );
    assert_eq!(rig.recorder.effects.len(), effects_before);
    assert_eq!(rig.manager.raw_input(), "ㄍㄚ ");
    // trace: one step left goes over the word 家 to the start (H3);
    // nothing precedes it, so Space is refused there, and the display caret
    // (0) is not at the end of `家` (1).
    rig.manager
        .move_caret(CaretDirection::Left, &mut rig.recorder);
    assert_eq!(
        rig.manager.tps_key(" ", &mut rig.recorder),
        TpsKeyOutcome::Refused {
            is_caret_at_end: false
        }
    );
}

/// INVARIANT_TPS_PREEDIT_HANJI_CONVERSION (§59): the manager mirrors where the
/// caret is drawn, which the macOS window anchors a TPS list at; an ended
/// composition leaves none. trace, read by running: 家罷, caret 2; ← steps
/// over 罷 to 1.
#[test]
fn the_display_caret_follows_the_engine_and_resets_with_the_composition() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_tps(&GA_BA);
    assert_eq!(rig.manager.display_text(), "家罷");
    assert_eq!(rig.manager.display_caret_utf16(), 2);
    rig.manager
        .move_caret(CaretDirection::Left, &mut rig.recorder);
    assert_eq!(rig.manager.display_caret_utf16(), 1);
    rig.manager.cancel_composition(&mut rig.recorder);
    assert_eq!(rig.manager.display_caret_utf16(), 0);
}

/// Hanji conversion B2: a TPS commit writes the Hanji its preedit shows, under
/// the settings that preedit was written with — not under dictionary switches
/// changed since, to which the engine no longer shows that conversion.
#[test]
fn a_tps_commit_writes_the_shown_hanji_after_the_dictionaries_change() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_tps(&GA_BA);
    // trace, read by running: `ㄍㄚ ㄅㄚ˫` shows 家罷.
    assert_eq!(rig.recorder.preedits().last(), Some(&"家罷"));
    rig.switch_dictionaries_off();
    // trace, read by running: committed under the switches in force the
    // engine is not shown the held conversion and writes `ㄍㄚㄅㄚ˫`.
    assert_eq!(rig.commit_composition().as_deref(), Some("家罷"));
}

/// A list opened before the dictionary switches changed — a settings reload
/// that never closed it — is picked from under the settings the preedit was
/// written with, so the engine resolves the same start: the pick replaces the
/// last word and keeps the one before it. trace (Codex post-impl P1): under
/// the new switches the held conversion is not shown, the start would read
/// `0`, and the pick of 罷 would nail the whole tail, 家 lost.
#[test]
fn a_tps_pick_after_the_dictionaries_change_keeps_the_words_before_it() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_tps(&GA_BA);
    let last_word = rig.candidate("罷");
    rig.switch_dictionaries_off();
    let (outcome, written) = rig.commit(&last_word, CandidateScript::Primary);
    assert_eq!(
        (outcome, written),
        (CandidateCommitOutcome::Nailed { refetch: false }, None)
    );
    assert_eq!(rig.manager.display_text(), "家罷");
    assert_eq!(rig.commit_composition().as_deref(), Some("家罷"));
}

/// Hanji conversion H7 / H8: a TPS commit holding a word the user did not
/// pick teaches nothing, and the context it leaves is forgotten so the next
/// commit is not paired across it; commit as typed teaches nothing either.
/// A composition of picks teaches as a final pick does.
#[test]
fn a_tps_commit_forgets_the_context_unless_every_word_was_picked() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_tps(&GA_BA);
    assert_eq!(rig.commit_composition().as_deref(), Some("家罷"));
    assert_eq!(rig.memory.reported(), ["∅"]);

    rig.type_tps(&["ㄏ", "ㄛ", "ˋ"]);
    assert_eq!(
        rig.manager
            .commit_composition_as_typed(&mut rig.recorder)
            .as_deref(),
        Some("ㄏㄛˋ")
    );
    assert_eq!(rig.memory.reported(), ["∅", "∅"]);

    // trace: the pick nails 好 and keeps composing (H4); commit as shown of
    // a composition of picks teaches (`taught_next_word`), so it forgets
    // nothing.
    rig.type_tps(&["ㄏ", "ㄛ", "ˋ"]);
    let good = rig.candidate("好");
    let (outcome, written) = rig.commit(&good, CandidateScript::Primary);
    assert_eq!(
        (outcome, written),
        (CandidateCommitOutcome::Nailed { refetch: false }, None)
    );
    assert!(rig.manager.is_composing());
    assert_eq!(rig.commit_composition().as_deref(), Some("好"));
    assert_eq!(rig.memory.reported(), ["∅", "∅"]);
}

/// USER's example (2026-09-09): `ka2`, Ctrl+← Ctrl+←, `h` → `kha2`, shown as
/// `khá` with the caret after the `h`.
#[test]
fn move_caret_then_append_inserts_where_the_caret_is() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("ka2");
    rig.recorder.effects.clear();

    rig.manager
        .move_caret(CaretDirection::Left, &mut rig.recorder);
    assert_eq!(
        rig.recorder.effects,
        [
            Effect::UpdatePreedit {
                text: "ká".into(),
                caret_utf16: 2
            },
            Effect::RefreshCandidates,
        ],
        "outside TPS conversion, a caret move updates the caret and requests a caret-scoped refetch"
    );
    rig.recorder.effects.clear();
    rig.manager
        .move_caret(CaretDirection::Left, &mut rig.recorder);
    assert_eq!(
        rig.recorder.effects,
        [
            Effect::UpdatePreedit {
                text: "ká".into(),
                caret_utf16: 1
            },
            Effect::RefreshCandidates,
        ]
    );
    rig.recorder.effects.clear();

    rig.manager.append("h", &mut rig.recorder);

    assert_eq!(rig.manager.raw_input(), "kha2");
    assert_eq!(rig.manager.display_text(), "khá");
    assert_eq!(
        rig.recorder.effects.first(),
        Some(&Effect::UpdatePreedit {
            text: "khá".into(),
            caret_utf16: 2
        })
    );
}

// INVARIANT_EVERY_COMPOSING_OP_CARRIES_THE_RENDERING_CONFIG (behavioral-invariants.md §54)
/// Under hanji-first a nailed prefix takes no separator before the pending
/// tail (`台gi`), and every op after the nail — a caret move, a keystroke —
/// renders it the same way: the caret walks the tail (after `g` = 2,
/// before it = 1), stops at the nailed segment, and the `h` typed there
/// lands in the tail without a space appearing. Before this round the
/// mutators sent the base config and the first keystroke after a nail
/// showed `台 gi`.
#[test]
fn move_caret_and_typing_after_a_nail_keep_the_hanji_first_rendering() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.settings
        .edit(|doc| doc.set_bool(&keys::IS_HANJI_FIRST, true));
    rig.type_text("taigi");
    let tai = rig
        .candidates()
        .into_iter()
        .find(|c| c.hanji.as_deref() == Some("台") && c.consumed_span_end == 3)
        .expect("台 over `tai`");
    rig.manager
        .commit_candidate(&tai, CandidateScript::Primary, &mut rig.recorder);
    assert_eq!(rig.manager.display_text(), "台gi");
    assert_eq!(rig.manager.raw_input(), "gi");
    rig.recorder.effects.clear();

    for expected_caret in [2, 1] {
        rig.manager
            .move_caret(CaretDirection::Left, &mut rig.recorder);
        assert_eq!(
            rig.recorder.effects,
            [
                Effect::UpdatePreedit {
                    text: "台gi".into(),
                    caret_utf16: expected_caret,
                },
                Effect::RefreshCandidates,
            ]
        );
        rig.recorder.effects.clear();
    }

    rig.manager
        .move_caret(CaretDirection::Start, &mut rig.recorder);
    assert!(
        rig.recorder.effects.is_empty(),
        "Start at the tail start never un-nails the nailed segment"
    );

    rig.manager.append("h", &mut rig.recorder);
    assert_eq!(rig.manager.raw_input(), "hgi");
    assert_eq!(rig.manager.display_text(), "台hgi");
    assert_eq!(
        rig.recorder.effects.first(),
        Some(&Effect::UpdatePreedit {
            text: "台hgi".into(),
            caret_utf16: 2,
        })
    );
}

#[test]
fn move_caret_left_at_tail_start_unnails_after_reopened_text() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.settings
        .edit(|doc| doc.set_bool(&keys::IS_HANJI_FIRST, true));
    rig.type_text("taigi");
    let tai = rig
        .candidates()
        .into_iter()
        .find(|c| c.hanji.as_deref() == Some("台") && c.consumed_span_end == 3)
        .expect("台 over `tai`");
    rig.manager
        .commit_candidate(&tai, CandidateScript::Primary, &mut rig.recorder);
    rig.manager
        .move_caret(CaretDirection::Start, &mut rig.recorder);
    rig.recorder.effects.clear();

    assert!(rig
        .manager
        .move_caret(CaretDirection::Left, &mut rig.recorder));
    assert_eq!(rig.manager.raw_input(), "taigi");
    assert_eq!(rig.manager.display_text(), "taigi");
    assert_eq!(rig.manager.display_caret_utf16(), 3);
    assert!(rig.recorder.effects.contains(&Effect::RefreshCandidates));
}

/// Ctrl+↑ / Ctrl+↓ jump the drawn caret to the start / end of the
/// composition in one move; a jump to where it already is tells the host
/// nothing. trace, as the step test above: 家罷, caret 2.
#[test]
fn the_caret_jumps_to_the_start_and_end() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_tps(&GA_BA);
    rig.manager
        .move_caret(CaretDirection::Start, &mut rig.recorder);
    assert_eq!(rig.manager.display_caret_utf16(), 0);
    rig.recorder.effects.clear();
    rig.manager
        .move_caret(CaretDirection::Start, &mut rig.recorder);
    assert!(rig.recorder.effects.is_empty());
    rig.manager
        .move_caret(CaretDirection::End, &mut rig.recorder);
    assert_eq!(rig.manager.display_caret_utf16(), 2);
    assert_eq!(rig.manager.display_text(), "家罷");
}

#[test]
fn move_caret_at_the_start_changes_nothing() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("k");
    rig.manager
        .move_caret(CaretDirection::Left, &mut rig.recorder);
    rig.recorder.effects.clear();

    rig.manager
        .move_caret(CaretDirection::Left, &mut rig.recorder);

    assert!(
        rig.recorder.effects.is_empty(),
        "nothing to step over, nothing to tell the host"
    );
    assert!(rig.manager.is_composing());
    assert_eq!(rig.manager.raw_input(), "k");
}

#[test]
fn commit_composition_writes_the_composition_and_ends_it() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("gua2");
    let committed = rig
        .manager
        .commit_composition(&mut rig.recorder)
        .expect("finalized");
    assert_eq!(committed.document_text, "guá");
    // trace: engine `finalized_composition_resolution` — TL romanization,
    // no trailing hyphen.
    assert!(committed.earns_auto_space);
    assert!(!rig.manager.is_composing());
    assert_eq!(rig.manager.raw_input(), "");
    assert_eq!(rig.recorder.committed(), ["guá"]);
}

#[test]
fn commit_composition_lifecycle_disarms_engine_after_finalize() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.settings
        .edit(|settings| settings.set_bool(&keys::IS_AUTO_SPACE_ENABLED, true));
    rig.type_text("gua2");
    let committed = rig
        .manager
        .commit_composition_lifecycle(&mut rig.recorder)
        .expect("finalized");
    assert_eq!(committed.document_text, "guá");

    // A subsequent idle Space with a verified preceding space must NOT swallow:
    // `commit_composition_lifecycle` must leave the engine disarmed after finalize.
    let space_surface = SpaceHostSurface;
    let res = rig
        .manager
        .resolve_idle_key(" ", true, false, &space_surface)
        .expect("idle resolution");
    assert_eq!(
        res.action(),
        taigi_desktop_core::engine::IdleAutoSpaceAction::IdleAutoSpaceNone
    );

    struct SpaceHostSurface;
    impl taigi_desktop_core::composing::ComposingEffectExecutor for SpaceHostSurface {
        fn execute(&mut self, _effect: &taigi_desktop_core::engine::Effect) {}
        fn host_cursor(
            &self,
            _is_composing: bool,
        ) -> Option<taigi_desktop_core::engine::HostCursorContext> {
            Some(taigi_desktop_core::engine::HostCursorContext {
                availability:
                    taigi_desktop_core::engine::HostContextAvailability::HostContextAvailable as i32,
                caret_matches_arm: true,
                char_before: " ".into(),
                char_after: String::new(),
                can_delete_surrounding: true,
            })
        }
    }
}

#[test]
fn commit_then_insert_reaches_the_host_as_one_write_and_drops_the_context() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("gua2");
    let outcome = rig
        .manager
        .confirm_composition_then_insert(None, " ", &mut rig.recorder);
    assert_eq!(
        outcome,
        ConfirmCompositionThenInsertOutcome::Finalized {
            leaves_trailing_auto_space: false
        }
    );
    assert_eq!(
        rig.recorder.committed(),
        ["guá "],
        "one mutation for preedit + space"
    );
    assert!(!rig.manager.is_composing());
}

#[test]
fn cancel_clears_without_writing_and_delete_to_empty_ends() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("tai");
    rig.manager.cancel_composition(&mut rig.recorder);
    assert!(rig.recorder.cleared());
    assert!(rig.recorder.committed().is_empty());
    assert!(!rig.manager.is_composing());

    rig.type_text("t");
    assert!(rig.manager.is_composing());
    rig.manager.delete_backward(&mut rig.recorder);
    assert!(!rig.manager.is_composing());
    assert_eq!(rig.manager.raw_input(), "");
}

#[test]
fn start_new_session_drops_the_composition_without_touching_the_client() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("tai");
    let before = rig.recorder.effects.len();
    rig.manager.start_new_session();
    assert!(!rig.manager.is_composing());
    assert_eq!(rig.manager.display_text(), "");
    assert_eq!(
        rig.recorder.effects.len(),
        before,
        "nothing is written into the old client"
    );
    // The engine dropped the old composition: a fresh append starts clean.
    rig.type_text("g");
    assert_eq!(rig.manager.raw_input(), "g");
}

// ComposingManagerCandidateTests

#[test]
fn fetch_candidates_finds_candidates_while_composing_and_reports_idle_otherwise() {
    let _lock = engine_lock();
    let mut rig = rig();
    assert_eq!(
        rig.manager.fetch_candidates(),
        CandidateFetchOutcome::NotComposing
    );
    rig.type_text("taigi");
    let candidates = rig.candidates();
    assert!(candidates
        .iter()
        .any(|c| c.hanji.as_deref() == Some("台語")));
    assert!(
        rig.manager.is_composing(),
        "a fetch leaves the composition intact"
    );
    rig.type_text("k");
    assert_eq!(rig.manager.raw_input(), "taigik");
}

#[test]
fn commit_candidate_consuming_the_whole_buffer_writes_the_document_and_ends() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("taigi");
    let taigi = rig.candidate("台語");
    let (outcome, committed) = rig.commit(&taigi, CandidateScript::Primary);
    assert_eq!(
        outcome,
        CandidateCommitOutcome::Finalized {
            earns_auto_space: false,
            appends_trailing_space: false,
        }
    );
    assert_eq!(
        committed.as_deref(),
        Some("台語"),
        "hanji-first out of the box (USER 2026-09-18): a commit writes the hanji"
    );
    assert!(!rig.manager.is_composing());
    assert_eq!(rig.recorder.committed(), ["台語"]);
}

#[test]
fn commit_candidate_roman_output_writes_the_romanization_and_alternate_writes_the_other() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.settings
        .edit(|doc| doc.set_bool(&keys::IS_HANJI_FIRST, false));
    rig.type_text("taigi");
    let taigi = rig.candidate("台語");
    let (outcome, committed) = rig.commit(&taigi, CandidateScript::Primary);
    assert_eq!(
        outcome,
        CandidateCommitOutcome::Finalized {
            earns_auto_space: true,
            appends_trailing_space: false,
        }
    );
    assert_eq!(committed.as_deref(), Some("tâi-gí"));

    rig.type_text("taigi");
    let taigi = rig.candidate("台語");
    let (outcome, committed) = rig.commit(&taigi, CandidateScript::Alternate);
    assert_eq!(
        outcome,
        CandidateCommitOutcome::Finalized {
            earns_auto_space: false,
            appends_trailing_space: false,
        }
    );
    assert_eq!(
        committed.as_deref(),
        Some("台語"),
        "Output the Other Script writes the other script"
    );
}

/// trace: engine `commit_text::lead` — the hanji-absent arm.
/// §34's literal is a one-script candidate, so it earns the auto space under
/// every mode; the old gate read `(script, swap)` and called it a hanji
/// commit in Hanji-first and Hanji with Romanization, the two modes that force the swap on.
#[test]
fn commit_candidate_with_no_hanji_wrote_romanization_under_every_mode() {
    let _lock = engine_lock();
    for (swapped, display_mode) in [
        (false, CandidateDisplayMode::SideBySide),
        (true, CandidateDisplayMode::SideBySide),
        (true, CandidateDisplayMode::Combined),
    ] {
        let mut rig = rig();
        rig.settings.edit(|doc| {
            doc.set_bool(&keys::IS_HANJI_FIRST, swapped);
            doc.set_choice(&keys::CANDIDATE_DISPLAY_MODE, display_mode);
            doc.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, true);
        });
        rig.type_text("taigi");
        let literal = rig
            .candidates()
            .into_iter()
            .find(|candidate| candidate.nonempty_hanji().is_none())
            .expect("§34 literal leads the desktop list");
        assert_eq!(literal.roman, "taigi");

        assert!(
            rig.commit_verdict(&literal, CandidateScript::Primary),
            "swapped={swapped} mode={display_mode:?}"
        );
    }
}

/// And the other direction is untouched: a Hanji commit earns nothing.
#[test]
fn commit_candidate_of_a_hanji_wrote_no_romanization_when_the_mode_leads_with_it() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.settings
        .edit(|doc| doc.set_bool(&keys::IS_HANJI_FIRST, true));
    rig.type_text("taigi");
    let taigi = rig.candidate("台語");

    assert!(!rig.commit_verdict(&taigi, CandidateScript::Primary));
}

#[test]
fn commit_candidate_consuming_part_of_the_buffer_nails_it_and_keeps_composing() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("taigi");
    let candidates = rig.candidates();
    let tai = candidates
        .iter()
        .find(|c| c.hanji.as_deref() == Some("台") && c.consumed_span_end == 3)
        .cloned()
        .expect("台 over `tai`");
    let (outcome, committed) = rig.commit(&tai, CandidateScript::Primary);
    assert_eq!(outcome, CandidateCommitOutcome::Nailed { refetch: true });
    assert_eq!(
        committed, None,
        "Model B writes nothing until the final commit"
    );
    assert!(rig.manager.is_composing());
    assert_eq!(
        rig.manager.raw_input(),
        "gi",
        "the mirror holds only the pending tail"
    );
    assert_eq!(
        rig.manager.display_text(),
        "台gi",
        "the nailed prefix shows in the committed script (hanji-first), the pending tail after it"
    );
}

#[test]
fn commit_candidate_after_the_composition_ended_is_ignored() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("taigi");
    let taigi = rig.candidate("台語");
    rig.manager.cancel_composition(&mut rig.recorder);
    let (outcome, committed) = rig.commit(&taigi, CandidateScript::Primary);
    assert_eq!(outcome, CandidateCommitOutcome::Ignored);
    assert_eq!(committed, None);
}

/// §34 with Show Typed Text First ON (off by default since 2026-10-02): a fresh bar has the
/// typed literal in slot 0 — one script — so the highlighted-candidate commit
/// that Enter routes to (`keys/intent.rs` `return_commits_the_candidate_and_shift_return_the_literal`;
/// the window opens on slot 0) writes exactly what was typed in either output
/// mode. The dictionary's first
/// candidate is one slot along. ⇧Enter's raw path is
/// `commit_composition_writes_the_composition_and_ends_it`.
#[test]
fn enter_on_a_fresh_bar_commits_the_typed_literal_in_either_mode() {
    let _lock = engine_lock();
    for swapped in [false, true] {
        let mut rig = rig();
        rig.settings.edit(|doc| {
            doc.set_bool(&keys::IS_HANJI_FIRST, swapped);
            doc.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, true);
        });
        rig.type_text("taigi");
        let candidates = rig.candidates();
        assert_eq!(candidates[0].display_text, "taigi", "swapped={swapped}");
        assert!(candidates[0].hanji.is_none(), "swapped={swapped}");
        assert!(
            candidates[1].hanji.is_some(),
            "the dictionary's first candidate is next — swapped={swapped}"
        );
        let (outcome, committed) = rig.commit(&candidates[0], CandidateScript::Primary);
        assert_eq!(
            outcome,
            CandidateCommitOutcome::Finalized {
                earns_auto_space: true,
                appends_trailing_space: false,
            },
            "swapped={swapped}"
        );
        assert_eq!(committed.as_deref(), Some("taigi"), "swapped={swapped}");
        assert!(!rig.manager.is_composing(), "swapped={swapped}");
        assert_eq!(rig.recorder.committed(), ["taigi"], "swapped={swapped}");
    }
}

/// Show Typed Text First OFF, read through the real settings document: the forced §34
/// row is gone, so the bar opens on a two-script dictionary candidate and Enter
/// writes that word rather than the typed letters. Asserted against the cell the
/// bar actually offered, not against a fixed dictionary word — which reading
/// ranks first is the lattice's business, not this switch's.
#[test]
fn enter_on_a_fresh_bar_commits_the_dictionary_word_when_the_literal_row_is_off() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.settings
        .edit(|doc| doc.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, false));
    rig.type_text("taigi");
    let candidates = rig.candidates();
    assert!(
        candidates[0].hanji.is_some(),
        "nothing forces a one-script row to the front: {:?}",
        candidates[0]
    );
    let (outcome, committed) = rig.commit(&candidates[0], CandidateScript::Primary);
    assert_eq!(
        outcome,
        CandidateCommitOutcome::Finalized {
            earns_auto_space: false,
            appends_trailing_space: false,
        }
    );
    assert_eq!(committed.as_deref(), candidates[0].hanji.as_deref());
    assert_ne!(
        committed.as_deref(),
        Some("taigi"),
        "the dictionary word, not the typed literal"
    );
}

#[test]
fn alternate_on_a_single_script_candidate_commits_its_one_script() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.settings
        .edit(|doc| doc.set_bool(&keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED, true));
    rig.type_text("tai");
    let candidates = rig.candidates();
    let literal = candidates[0].clone();
    assert!(literal.hanji.is_none());
    let (outcome, committed) = rig.commit(&literal, CandidateScript::Alternate);
    assert_eq!(
        outcome,
        CandidateCommitOutcome::Finalized {
            earns_auto_space: true,
            appends_trailing_space: false,
        }
    );
    assert_eq!(committed.as_deref(), Some(literal.roman.as_str()));
    assert!(!rig.manager.is_composing());
}

// ComposingManagerLearningTests
//
// Counting a pick under its `(display text, canonical TL)` pair, whichever
// script it wrote, is the engine's since R5 — `continuous_commit_resolution.rs`
// `a_nail_then_a_final_pick_report_their_outcomes` (the usage triple) and
// `user_data_writes.rs` `engine_resolved_picks_are_counted_by_the_engine`.

#[test]
fn picks_report_nothing_themselves_and_a_full_stop_is_reported_with_the_clock() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("tai5");
    let tai = rig.candidate("台");
    rig.commit(&tai, CandidateScript::Primary);
    rig.advance_clock(500);
    rig.type_text("gi2");
    let gi = rig.candidate("語");
    rig.commit(&gi, CandidateScript::Primary);
    // trace: both picks finalize with `taught_next_word` — the engine learned
    // them in the composing call, and the manager forgets nothing.
    assert!(rig.memory.reported().is_empty());

    // A full stop typed outside a composition is reported — the engine ends
    // the context on it (`decide.rs` sentence-end rule).
    rig.manager.note_character_typed_outside_composition("。");
    rig.advance_clock(500);
    rig.type_text("bun5");
    let bun = rig.candidate("文");
    rig.commit(&bun, CandidateScript::Primary);
    assert_eq!(
        *rig.memory.reports.lock().unwrap(),
        vec![Report::Typed {
            character: "。".to_owned(),
            now_ms: 1_500,
        }]
    );
}

// INVARIANT_NEXTWORD_PUNCTUATION_OUTSIDE_COMPOSITION_REACHES_ENGINE (§40)
#[test]
fn a_comma_is_reported_and_a_letter_outside_is_not() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("tai5");
    let tai = rig.candidate("台");
    rig.commit(&tai, CandidateScript::Primary);
    rig.manager.note_character_typed_outside_composition(",");
    rig.manager.note_character_typed_outside_composition("x");
    rig.advance_clock(500);
    rig.type_text("gi2");
    let gi = rig.candidate("語");
    rig.commit(&gi, CandidateScript::Primary);
    // The engine ends the context on the comma (a clause mark, `decide.rs`).
    assert_eq!(rig.memory.reported(), vec![","]);
}

#[test]
fn a_new_session_and_a_mid_composition_punctuation_both_forget_the_context() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("tai5");
    let tai = rig.candidate("台");
    rig.commit(&tai, CandidateScript::Primary);
    rig.manager.start_new_session();
    rig.type_text("gi2");
    let gi = rig.candidate("語");
    rig.commit(&gi, CandidateScript::Primary);
    assert_eq!(rig.memory.reported(), vec!["∅"]);
    rig.memory.reports.lock().unwrap().clear();

    // Punctuation committed mid-composition drops the context rather than
    // letting the next commit skip a word.
    // trace: `confirm_composition_then_insert` — no pick, so the commit is
    // finalized without `taught_next_word` and `finish_commit` forgets the
    // context (∅), then the literal is reported as typed outside the
    // composition (`note_character_typed_outside_composition`).
    rig.type_text("gua2");
    rig.manager
        .confirm_composition_then_insert(None, ".", &mut rig.recorder);
    rig.type_text("bun5");
    let bun = rig.candidate("文");
    rig.commit(&bun, CandidateScript::Primary);
    assert_eq!(rig.memory.reported(), vec!["∅", "."]);
}

// ported from the macOS suites

/// trace: another manager's
/// generation resets the engine underneath this one; the next fetch answers
/// "not composing" and the mirror follows it.
#[test]
fn mirror_follows_a_fetch_after_the_engine_was_reset_underneath_it() {
    let _lock = engine_lock();
    let mut first = rig();
    first.type_text("taigi");
    assert!(first.manager.is_composing());
    let mut other = rig();
    other.type_text("t");
    assert_eq!(
        first.manager.fetch_candidates(),
        CandidateFetchOutcome::NotComposing
    );
    assert!(!first.manager.is_composing());
}

/// trace: after a nail,
/// committing the composition writes what is shown once, nailed prefix
/// included, never the prefix twice.
#[test]
fn commits_a_nailed_composition_once() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_text("taigi");
    let tai = rig
        .candidates()
        .into_iter()
        .find(|c| c.hanji.as_deref() == Some("台") && c.consumed_span_end == 3)
        .expect("台 over `tai`");
    assert_eq!(
        rig.commit(&tai, CandidateScript::Primary).0,
        CandidateCommitOutcome::Nailed { refetch: true }
    );
    let shown = rig.manager.display_text().to_owned();
    rig.manager.commit_composition(&mut rig.recorder);
    assert_eq!(rig.recorder.committed(), [shown.as_str()]);
}

/// Roadmap E5, settled P11e: the gate asks every scalar, so a non-letter
/// base plus an Other_Alphabetic mark is skipped. macOS runs this manager
/// since the P12 cut-over; its Swift manager (deleted in P13) asked each
/// grapheme's first scalar until P11e.
#[test]
fn e5_a_mark_that_is_alphabetic_keeps_the_character_from_next_word() {
    // No engine call: the manager only hands the character to the port.
    // trace: U+0345 / U+093E / `a` / ` ` / U+3000 / `x` are Alphabetic or
    // White_Space; `。` / `,` / U+0301 / U+0600 are neither. U+0600 is a
    // Prepend scalar, so `\u{600}a` and `\u{600} ` are one grapheme each, led
    // by a non-letter.
    let rig = rig();
    for character in [
        "。\u{345}", // skipped (Swift until P11e: forwarded)
        ",\u{93E}",  // skipped (Swift until P11e: forwarded)
        "\u{600}a",  // skipped (Swift until P11e: forwarded)
        "\u{600} ",  // skipped (Swift until P11e: forwarded)
        "。\u{301}", // U+0301 is not Alphabetic: forwarded
        " \u{301}",  // whitespace-led: skipped
        "\u{3000}",  // skipped
        "x",         // skipped
    ] {
        rig.manager
            .note_character_typed_outside_composition(character);
    }
    assert_eq!(rig.memory.reported(), vec!["。\u{301}"]);
}

/// E5 on picked symbols: every symbol of the shipped table reaches the
/// next-word context under the per-scalar gate, as every one did under the
/// Mac's per-grapheme one before P11e — the change never reached the picker.
#[test]
fn e5_every_bundled_symbol_reaches_next_word() {
    let rig = rig();
    let table = SymbolTable::bundled().expect("the bundled table parses");
    let symbols: Vec<&str> = table.symbols().collect();
    for symbol in &symbols {
        rig.manager.note_character_typed_outside_composition(symbol);
    }
    assert_eq!(rig.memory.reported(), symbols);
}

/// Roadmap E4, settled P11d: a format character is document text, so the
/// pass-through path hands it to the next-word gate. An isolated one and an
/// emoji ZWJ sequence carry no letter or whitespace and are forwarded;
/// `x‍y` stops on its letter.
#[test]
fn e4_a_format_character_reaches_the_next_word_gate() {
    // No engine call: the manager only hands the character to the port.
    // trace: U+200B / U+00AD / U+FEFF / U+200D are neither Alphabetic nor
    // White_Space; neither are 👩 / 💻; `x` is Alphabetic.
    let rig = rig();
    for character in [
        "\u{200B}",
        "\u{AD}",
        "\u{FEFF}",
        "x\u{200D}y",
        "👩\u{200D}💻",
    ] {
        rig.manager
            .note_character_typed_outside_composition(character);
    }
    assert_eq!(
        rig.memory.reported(),
        vec!["\u{200B}", "\u{AD}", "\u{FEFF}", "👩\u{200D}💻"]
    );
}

/// What a commit writes is the engine's, what a cell shows is the
/// presentation's, and the two must agree: a cell's own commit writes
/// exactly the text the cell leads with, under every display, and the
/// flipped one the other script of the same candidate — its annotation, the
/// other half of a Hanji with Romanization split, or nothing at all under
/// Romanization Only, which shows no Hanji to switch to (the composition
/// then keeps running). Ported from the Swift key path's
/// `ComposingManagerCandidateTests.testCommitCandidate_writesWhatItsCellShows_andSpaceTheOtherScript`
/// when it was deleted (roadmap P13).
#[test]
fn commits_what_each_cell_shows_and_the_flip_the_other_script() {
    let _lock = engine_lock();
    for (swapped, display_mode) in [
        (false, CandidateDisplayMode::SideBySide),
        (true, CandidateDisplayMode::SideBySide),
        (true, CandidateDisplayMode::Combined),
        (false, CandidateDisplayMode::RomanOnly),
    ] {
        // Combined: the engine lists a Hanji candidate as two rows (its
        // Hanji cell, then its roman cell).
        let cell_count = if display_mode == CandidateDisplayMode::Combined {
            2
        } else {
            1
        };
        for flip in [false, true] {
            for index in 0..cell_count {
                // A fresh composition per cell: a refused flip leaves it
                // running.
                let mut rig = rig();
                rig.settings.edit(|doc| {
                    doc.set_bool(&keys::IS_HANJI_FIRST, swapped);
                    doc.set_choice(&keys::CANDIDATE_DISPLAY_MODE, display_mode);
                });
                rig.type_text("taigi");
                let listed = rig.candidates();
                let start = listed
                    .iter()
                    .position(|c| c.hanji.as_deref() == Some("台語"))
                    .expect("台語 listed");
                let rows = &listed[start..start + cell_count];
                assert!(rows.iter().all(|c| c.hanji.as_deref() == Some("台語")));
                let (cells, _) = rig.manager.presentation(rows);
                let label = format!("swapped={swapped} {display_mode:?} cell={index} flip={flip}");
                assert_eq!(cells.len(), cell_count, "{label}");
                let cell = &cells[index];
                let expected = if !flip {
                    Some(cell.cell.text.clone())
                } else if display_mode == CandidateDisplayMode::Combined {
                    Some(cells[1 - index].cell.text.clone())
                } else {
                    cell.cell.annotation.clone()
                };
                let script = if flip {
                    cell.script.flipped()
                } else {
                    cell.script
                };

                let (outcome, _) = rig.commit(&rows[index], script);

                // Every write, not only the last: one for a commit, none for
                // a refusal (typing wrote none).
                assert_eq!(
                    rig.recorder.committed(),
                    expected.as_deref().into_iter().collect::<Vec<_>>(),
                    "{label}"
                );
                if expected.is_none() {
                    assert_eq!(outcome, CandidateCommitOutcome::Ignored, "{label}");
                    assert!(rig.manager.is_composing(), "{label}");
                }
            }
        }
    }
}

// ComposingSessionCoordinatorTests

#[test]
fn only_the_claiming_context_can_drive_the_engine_and_handover_starts_idle() {
    let _lock = engine_lock();
    let rig = rig();
    let mut coordinator = ComposingSessionCoordinator::new(rig.manager);
    // The shell allocates tokens (`text_service.rs::token_for`); `0` never
    // reaches the coordinator, so the pair here starts at 1.
    let a = ContextToken(1);
    let b = ContextToken(2);
    let mut recorder = Recorder::default();

    coordinator.claim(a).append("t", &mut recorder);
    assert!(
        coordinator.manager(b).is_none(),
        "b does not own the engine"
    );
    assert!(coordinator.manager(a).is_some());

    // Re-claiming an owned context leaves the composition running.
    assert!(coordinator.claim(a).is_composing());

    // Handover: b takes over from an idle engine.
    let manager = coordinator.claim(b);
    assert!(!manager.is_composing());
    assert_eq!(manager.raw_input(), "");
    assert!(coordinator.manager(a).is_none(), "a was superseded");

    // Releasing the superseded context leaves the live one alone.
    coordinator.claim(b).append("g", &mut recorder);
    coordinator.release(a);
    assert!(coordinator.manager(b).expect("b still owns").is_composing());

    // Releasing the live one frees the engine.
    coordinator.release(b);
    assert!(coordinator.manager(b).is_none());
    assert_eq!(coordinator.current_owner(), None);
}

/// A switch across TPS leaves the composition marked as left behind, and the
/// commit writes it as shown: the TPS one as the Hanji its preedit was
/// written with (`CommitAsShown` under the settings that drew it, Hanji
/// conversion B2), the romanization one as typed (`commit_raw`,
/// `tsia̍h-pn̄g` under TPS as under TL). TL ↔ POJ does not cross TPS:
/// nothing is left behind.
#[test]
fn a_switch_across_tps_leaves_the_composition_behind() {
    let _lock = engine_lock();
    let mut rig = rig();
    rig.type_tps(&GA_BA);
    assert!(!rig.manager.is_left_by_mode_change(InputMode::Tps));
    // trace, read by running: `ㄍㄚ ㄅㄚ˫` shows 家罷.
    assert_eq!(rig.recorder.preedits().last(), Some(&"家罷"));
    rig.settings
        .edit(|document| document.set_choice(&keys::INPUT_MODE, InputMode::Tl));
    // A fetch after the switch mirrors the same composition: it keeps the
    // mode the composition began in.
    rig.manager.fetch_candidates();
    assert!(rig.manager.is_left_by_mode_change(InputMode::Tl));
    assert_eq!(rig.commit_composition().as_deref(), Some("家罷"));
    assert!(!rig.manager.is_left_by_mode_change(InputMode::Tl));

    // The other way: a romanization composition under TPS.
    rig.type_text("tsiah8-png7");
    rig.settings
        .edit(|document| document.set_choice(&keys::INPUT_MODE, InputMode::Tps));
    assert!(rig.manager.is_left_by_mode_change(InputMode::Tps));
    assert_eq!(
        rig.commit_composition().as_deref(),
        Some("tsia\u{30d}h-pn\u{304}g")
    );

    // Negative control: TL → POJ keeps the composition the new mode's.
    rig.settings
        .edit(|document| document.set_choice(&keys::INPUT_MODE, InputMode::Tl));
    rig.type_text("tai5");
    rig.settings
        .edit(|document| document.set_choice(&keys::INPUT_MODE, InputMode::Poj));
    assert!(rig.manager.is_composing());
    assert!(!rig.manager.is_left_by_mode_change(InputMode::Poj));
}
