//! Turns a user intent into an engine round-trip, mirrors what came back, and
//! hands the engine's effects to the executor for the client that asked.
//!
//! The engine owns the composition (phase, raw buffer, candidate index); this
//! owns only a mirror of the last answer, which the controller reads to
//! decide whether a key belongs to the composition or to the host.

use std::sync::Arc;

use protos::engine::{CommitOutcome, CommitResolution};

use super::cell_content::CandidateScript;
use super::clock::Clock;
use super::next_word::NextWordPort;
use super::outcomes::{
    CandidateCommitOutcome, CandidateFetchOutcome, ConfirmCompositionThenInsertOutcome,
};
use super::presentation::{leads_with_literal_roman, presentation, PresentedCandidate};
use crate::engine::{
    self, CommitContinuousArgs, ComposingTransition, ContinuousCandidate, Effect, RequestStamp,
};
use crate::keys::{CaretDirection, ComposingState};
use crate::settings::{keys, EngineSettings, InputMode, SettingsDocument, SettingsProvider};

/// Writes the engine's document effects into the client that is currently
/// focused. Next-word handshakes never reach it: the engine applies them in the
/// composing call, and the desktop has no prediction UI for their decisions.
pub trait ComposingEffectExecutor {
    fn execute(&mut self, effect: &Effect);

    /// Executes `Effect::CommitTextReplacingPreedit(text)` while swallowing a
    /// preceding auto-inserted space (§23 leading-hyphen commit). Surfaces that
    /// support pre-commit space deletion implement this directly; the default
    /// delegates to `execute(CommitTextReplacingPreedit)`.
    fn commit_swallowing_preceding_space(&mut self, text: &str) {
        self.execute(&Effect::CommitTextReplacingPreedit(text.to_owned()));
    }

    /// Reads the host cursor snapshot immediately before a committing
    /// (`is_composing = true`) or idle (`is_composing = false`) engine call.
    fn host_cursor(&self, _is_composing: bool) -> Option<engine::HostCursorContext> {
        None
    }
}

/// What became of one TPS key (`ComposingManager::tps_key`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TpsKeyOutcome {
    /// The engine typed it.
    Taken,
    /// The engine refused it — only a Space does: the syllable before the
    /// caret is already closed, or a tone mark or separator sits beside the
    /// caret, or nothing precedes it. `is_caret_at_end` tells a closed last
    /// syllable from a refusal inside the composition.
    Refused { is_caret_at_end: bool },
    /// The round trip failed; nothing changed.
    Failed,
}

pub struct ComposingManager {
    is_composing: bool,
    /// What the user typed, with numeric tones. Once a candidate has been
    /// nailed this is only the pending tail (`engine/composing/src/transition.rs::nail_segment`).
    raw_input: String,
    /// The composition as the preedit renders it — the whole thing, nailed
    /// prefix included. Mirrored because only the engine knows how segments
    /// join, and because the candidate window anchors to what is on screen.
    display_text: String,
    /// Where the caret sits in `display_text`, as a UTF-16 offset — the last
    /// engine answer's, which a list re-mirrors before it is shown. Under TPS
    /// the candidate window lists the word before it, so the macOS window
    /// anchors there (`taigi-macos-ffi` `RecordingSurface::finish`).
    display_caret_utf16: u32,
    /// The `(input_mode, is_sokphah_enabled)` the composition in flight began
    /// under; `None` while idle. A switch across buffer-alphabet families
    /// (full romanization, Sok-phah, TPS) leaves the composition behind
    /// (`is_left_by_mode_change`).
    composition_mode: Option<(InputMode, bool)>,
    /// The settings the preedit on screen was last written under; `None`
    /// while idle. A TPS composition — and any composition left behind by a
    /// cross-family mode switch (`is_left_by_mode_change`) — is listed,
    /// picked from and committed under them (`composition_settings`): the
    /// text on screen is the conversion or shorthand buffer those settings
    /// produced.
    preedit_settings: Option<EngineSettings>,
    settings: Arc<dyn SettingsProvider>,
    /// Host-capability opt-in for inserting ASCII spaces at Sok-phah syllable
    /// boundaries in preedit display (`RuntimeParts::sh_preedit_syllable_spaces`).
    sh_preedit_syllable_spaces: bool,
    /// Where the reports no composition carries go (a character typed outside
    /// one, a forgotten context), stamped with `clock` — as is every engine
    /// request (`stamp`).
    next_word: Box<dyn NextWordPort>,
    clock: Arc<dyn Clock>,
    /// Unique across everything that talks to the engine in this process:
    /// the engine keeps one composition per process and drops it whenever the
    /// generation it is handed changes.
    current_generation: u64,
}

impl ComposingManager {
    /// `starting_generation` defaults to 1 in production because 0 is the
    /// generation an unset proto field carries.
    pub fn new(
        settings: Arc<dyn SettingsProvider>,
        next_word: Box<dyn NextWordPort>,
        clock: Arc<dyn Clock>,
        starting_generation: u64,
    ) -> Self {
        Self {
            is_composing: false,
            raw_input: String::new(),
            display_text: String::new(),
            display_caret_utf16: 0,
            composition_mode: None,
            preedit_settings: None,
            settings,
            sh_preedit_syllable_spaces: false,
            next_word,
            clock,
            current_generation: starting_generation,
        }
    }

    pub fn with_sh_preedit_syllable_spaces(mut self, enabled: bool) -> Self {
        self.sh_preedit_syllable_spaces = enabled;
        self
    }

    pub fn is_composing(&self) -> bool {
        self.is_composing
    }

    pub fn raw_input(&self) -> &str {
        &self.raw_input
    }

    pub fn display_text(&self) -> &str {
        &self.display_text
    }

    pub fn display_caret_utf16(&self) -> u32 {
        self.display_caret_utf16
    }

    /// Whether the active composition consists exclusively of typed ASCII
    /// hyphens (`"-"`, `"--"`, …) with nothing nailed before them (§21).
    pub fn is_hyphen_only(&self) -> bool {
        self.is_composing
            && !self.raw_input.is_empty()
            && self.raw_input == self.display_text
            && self.raw_input.bytes().all(|b| b == b'-')
    }

    /// The composition state the key classifier reads.
    pub fn composing_state(&self) -> ComposingState {
        if !self.is_composing {
            ComposingState::Idle
        } else if self.is_hyphen_only() {
            ComposingState::HyphenOnly
        } else {
            ComposingState::Composing
        }
    }

    pub fn generation(&self) -> u64 {
        self.current_generation
    }

    /// The envelope of an engine request sent now: the generation and the one
    /// clock read the engine's next-word decisions run on.
    fn stamp(&self) -> RequestStamp {
        RequestStamp {
            generation: self.current_generation,
            now_ms: self.clock.now_ms(),
        }
    }

    fn settings_from(&self, doc: &SettingsDocument, now_ms: i64) -> EngineSettings {
        let mut settings = doc.engine_settings_at(now_ms);
        settings.sh_preedit_syllable_spaces = self.sh_preedit_syllable_spaces;
        settings
    }

    fn current_settings(&self) -> EngineSettings {
        self.settings_from(&self.settings.current(), self.clock.now_ms())
    }

    /// Whether the composition in flight was typed in a different
    /// buffer-alphabet family than `settings` (full romanization, Sok-phah,
    /// or TPS) after a switch that did not end it. The next key commits it
    /// first (`commit_composition_left_by_mode_change`). TL ↔ POJ stays in
    /// the same family both with and without Sok-phah.
    pub fn is_left_by_mode_change(&self, settings: &SettingsDocument) -> bool {
        let family = |mode: InputMode, is_sokphah: bool| match (mode, is_sokphah) {
            (InputMode::Tps, _) => 1,
            (_, true) => 2,
            (_, false) => 0,
        };
        let target = family(
            settings.choice(&keys::INPUT_MODE),
            settings.is_typing_sokphah(),
        );
        self.composition_mode
            .is_some_and(|(typed_in, was_sokphah)| family(typed_in, was_sokphah) != target)
    }

    // Session lifecycle

    /// Abandons any composition without touching a document, so the next
    /// session starts from an idle engine. Sends no `Reset`: the engine drops
    /// its state as soon as it sees the new generation (`handle.rs:61-66`).
    /// Does NOT clear the preedit on screen — that is the outgoing session's
    /// job while it still has its context.
    pub fn start_new_session(&mut self) {
        self.current_generation = self.current_generation.wrapping_add(1);
        self.clear_mirror();
        // The next-word context goes with the composition: a session change is
        // usually a change of application, and carrying the context across
        // would learn the last word typed in a chat window as the predecessor
        // of the first word typed in a terminal.
        self.next_word
            .forget_context(&self.current_settings(), self.stamp());
    }

    /// A character reached the host without going through a composition.
    /// Forwarded so the engine can end the context on sentence-end
    /// punctuation; letters (they start compositions) and whitespace (never
    /// punctuation, and a round-trip per space bar) are excluded.
    pub fn note_character_typed_outside_composition(&self, character: &str) {
        if character.is_empty()
            || character
                .chars()
                .any(|c| c.is_alphabetic() || c.is_whitespace())
        {
            return;
        }
        self.next_word
            .character_typed(character, &self.current_settings(), self.stamp());
    }

    /// Appends one typed character. The engine starts a composition when idle,
    /// so there is no separate "begin" call — one engine request per key.
    pub fn append(&mut self, character: &str, executor: &mut dyn ComposingEffectExecutor) {
        log::debug!("append");
        let settings = self.current_settings();
        let transition = engine::append(character, &settings, self.stamp());
        self.apply(transition, &settings, executor);
    }

    /// Applies one Telex tone letter to the pending syllable. Shaped like
    /// `append` because it is the same step with the engine deciding what the
    /// key writes (`engine/composing/src/telex.rs`).
    pub fn telex_key(&mut self, key: &str, executor: &mut dyn ComposingEffectExecutor) {
        log::debug!("telexKey");
        let settings = self.current_settings();
        let transition = engine::telex_key(key, &settings, self.stamp());
        self.apply(transition, &settings, executor);
    }

    /// Types one TPS key — a glyph, a tone mark, the hyphen, or `" "` for the
    /// Space separator — and answers what became of it, so the caller can
    /// give a refused Space its own meaning (`desktop-tps-roadmap.md` § D3).
    pub fn tps_key(
        &mut self,
        key: &str,
        executor: &mut dyn ComposingEffectExecutor,
    ) -> TpsKeyOutcome {
        log::debug!("tpsKey");
        let settings = self.current_settings();
        let Some(transition) = engine::tps_key(key, &settings, self.stamp()) else {
            return TpsKeyOutcome::Failed;
        };
        let outcome = if !transition.effects.is_empty() {
            TpsKeyOutcome::Taken
        } else {
            let display_length = transition.display_text.encode_utf16().count();
            TpsKeyOutcome::Refused {
                is_caret_at_end: transition.caret_utf16 as usize == display_length,
            }
        };
        self.apply(Some(transition), &settings, executor);
        outcome
    }

    /// Converts the TPS glyph before the caret using the desktop manual
    /// conversion table, returning `true` when the displayed preedit changed.
    pub fn tps_manual_convert(
        &mut self,
        include_inn_variant: bool,
        executor: &mut dyn ComposingEffectExecutor,
    ) -> bool {
        if !self.is_composing || !self.is_tps_composition() {
            return false;
        }
        log::debug!("tpsManualConvert");
        let settings = self.current_settings();
        let before = self.display_text.clone();
        let transition = engine::tps_manual_convert(include_inn_variant, &settings, self.stamp());
        self.apply(transition, &settings, executor);
        self.display_text != before
    }

    /// Drops the last character of the raw buffer. Ends the composition when
    /// that empties it.
    pub fn delete_backward(&mut self, executor: &mut dyn ComposingEffectExecutor) {
        log::debug!("deleteBackward");
        let settings = self.current_settings();
        let transition = engine::delete_backward(&settings, self.stamp());
        self.apply(transition, &settings, executor);
    }

    /// Steps the caret inside the pending tail. Not a buffer change: the
    /// engine asks for no fetch — the candidates on
    /// screen still describe the same text.
    pub fn move_caret(
        &mut self,
        direction: CaretDirection,
        executor: &mut dyn ComposingEffectExecutor,
    ) {
        log::debug!("moveCaret");
        let settings = self.current_settings();
        let transition = engine::move_caret(direction, &settings, self.stamp());
        self.apply(transition, &settings, executor);
    }

    /// Commits the composition as rendered: `CommitRaw` for TL and POJ, and
    /// for a TPS composition `CommitAsShown` — the Hanji conversion on screen
    /// (`desktop-tps-hanji-conversion-roadmap.md` B2). Answers the engine's
    /// resolution — the text written and whether it earns the auto space —
    /// or `None` for a commit that never reached the engine or wrote nothing.
    pub fn commit_composition(
        &mut self,
        executor: &mut dyn ComposingEffectExecutor,
    ) -> Option<CommitResolution> {
        log::debug!("commitComposition");
        let settings = self.composition_settings();
        let commit = if self.is_tps_composition() {
            engine::commit_as_shown
        } else {
            engine::commit_raw
        };
        let committed = commit(&settings, self.stamp(), executor.host_cursor(true))?;
        let teaches_nothing = Self::finalized_teaching_nothing(&committed.commit);
        let swallows = committed.commit.swallows_preceding_auto_space;
        let prepends = committed.commit.prepends_leading_space;
        self.finish_commit(
            committed.transition,
            teaches_nothing,
            swallows,
            prepends,
            &settings,
            executor,
        );
        (committed.commit.outcome() == CommitOutcome::Finalized).then_some(committed.commit)
    }

    /// Commits a composition for lifecycle reasons (focus loss, handover,
    /// or mode-change leftover): disarms engine auto-space first, sends
    /// `host_cursor: None`, and ignores any swallow, prepend, or
    /// trailing-space verdict.
    pub fn commit_composition_lifecycle(
        &mut self,
        executor: &mut dyn ComposingEffectExecutor,
    ) -> Option<CommitResolution> {
        log::debug!("commitCompositionLifecycle");
        self.disarm_auto_space();
        let settings = self.composition_settings();
        let commit = if self.is_tps_composition() {
            engine::commit_as_shown
        } else {
            engine::commit_raw
        };
        let committed = commit(&settings, self.stamp(), None)?;
        // `commit_raw` / `commit_as_shown` may re-arm `RomanSpace` or
        // `BareHanji` when finalizing; clear again so focus loss / click-away
        // never leaves a stale engine arm behind.
        self.disarm_auto_space();
        let teaches_nothing = Self::finalized_teaching_nothing(&committed.commit);
        self.finish_commit(
            committed.transition,
            teaches_nothing,
            false,
            false,
            &settings,
            executor,
        );
        (committed.commit.outcome() == CommitOutcome::Finalized).then_some(committed.commit)
    }

    /// Commits a TPS composition as typed (`CommitAsTyped`): the glyphs of
    /// the whole composition, picks included. Teaches nothing.
    pub fn commit_composition_as_typed(
        &mut self,
        executor: &mut dyn ComposingEffectExecutor,
    ) -> Option<String> {
        log::debug!("commitCompositionAsTyped");
        let settings = self.composition_settings();
        let transition = engine::commit_as_typed(&settings, self.stamp())?;
        let committed = Self::committed_text(&transition);
        // As typed never teaches: whatever it wrote leaves the context behind.
        let teaches_nothing = committed.is_some();
        self.finish_commit(
            transition,
            teaches_nothing,
            false,
            false,
            &settings,
            executor,
        );
        committed
    }

    /// Accepts the resolved highlighted cell, when present, and appends the
    /// mapped literal in one engine transition. The engine handles a partial
    /// pick's tail and auto-space placement; the caller only updates the list
    /// and arms the host swap after a successful write.
    pub fn confirm_composition_then_insert(
        &mut self,
        candidate: Option<(&ContinuousCandidate, CandidateScript)>,
        text: &str,
        executor: &mut dyn ComposingEffectExecutor,
    ) -> ConfirmCompositionThenInsertOutcome {
        let settings = self.composition_settings();
        let args = candidate.map(|(candidate, script)| Self::candidate_args(candidate, script));
        let Some(committed) = engine::confirm_composition_then_insert(
            args.as_ref(),
            text,
            &settings,
            self.stamp(),
            executor.host_cursor(true),
        ) else {
            return ConfirmCompositionThenInsertOutcome::Unavailable;
        };
        let finalized = committed.commit.outcome() == CommitOutcome::Finalized;
        let leaves_trailing_auto_space = committed.commit.leaves_trailing_auto_space;
        let teaches_nothing = Self::finalized_teaching_nothing(&committed.commit);
        let swallows = committed.commit.swallows_preceding_auto_space;
        let prepends = committed.commit.prepends_leading_space;
        self.finish_commit(
            committed.transition,
            teaches_nothing,
            swallows,
            prepends,
            &settings,
            executor,
        );
        if finalized {
            self.note_character_typed_outside_composition(text);
            ConfirmCompositionThenInsertOutcome::Finalized {
                leaves_trailing_auto_space,
            }
        } else {
            ConfirmCompositionThenInsertOutcome::Ignored
        }
    }

    /// Resolves an idle key (bare Space, attaching punctuation, or external
    /// text) against the engine's `idle_arm` and `executor.host_cursor(false)`.
    pub fn resolve_idle_key(
        &mut self,
        text: &str,
        is_bare_space: bool,
        is_external_text: bool,
        executor: &dyn ComposingEffectExecutor,
    ) -> Option<engine::IdleAutoSpaceResolution> {
        let settings = self.current_settings();
        engine::resolve_idle_key(
            text,
            is_bare_space,
            is_external_text,
            &settings,
            self.stamp(),
            executor.host_cursor(false),
        )
    }

    /// Clears both `idle_arm` and `composing_arm` in the engine.
    pub fn disarm_auto_space(&mut self) {
        engine::disarm_auto_space(self.stamp());
    }

    /// Updates the engine's `idle_arm` after text is written outside a composition.
    pub fn record_external_commit(&mut self, text: &str) {
        let settings = self.current_settings();
        engine::record_external_commit(text, &settings, self.stamp());
    }

    /// Whether a commit's answer wrote the composition and taught next word
    /// nothing (`CommitResolution.taught_next_word`).
    fn finalized_teaching_nothing(commit: &CommitResolution) -> bool {
        commit.outcome() == CommitOutcome::Finalized && !commit.taught_next_word
    }

    /// Applies a commit's answer. A commit that `teaches_nothing` — an
    /// external insert without a final pick, a TPS composition holding a word
    /// the user did not pick (H7), commit as typed — leaves the context of
    /// the commit BEFORE it, which the next commit would pair itself with; the
    /// context is forgotten, under-learning one pair rather than learning a
    /// wrong one. TL and POJ's `CommitRaw` always teaches.
    fn finish_commit(
        &mut self,
        transition: ComposingTransition,
        teaches_nothing: bool,
        swallow_preceding_space: bool,
        prepend_leading_space: bool,
        settings: &EngineSettings,
        executor: &mut dyn ComposingEffectExecutor,
    ) {
        self.apply_with_resolution(
            Some(transition),
            swallow_preceding_space,
            prepend_leading_space,
            settings,
            executor,
        );
        if teaches_nothing {
            self.next_word.forget_context(settings, self.stamp());
        }
    }

    /// Whether the composition in flight was begun under TPS — the one
    /// answer to "is this a TPS composition", whatever mode is in force now.
    pub fn is_tps_composition(&self) -> bool {
        matches!(self.composition_mode, Some((InputMode::Tps, _)))
    }

    /// Whether the composition in flight was begun under Sok-phah (`InputMode::Sh`).
    pub fn is_sokphah_composition(&self) -> bool {
        matches!(self.composition_mode, Some((mode, true)) if mode != InputMode::Tps)
    }

    /// The settings a request that reads or ends the composition on screen
    /// goes out under — a fetch, a pick, a commit. A TPS composition — or any
    /// composition left behind by a cross-family mode switch
    /// (`is_left_by_mode_change`: full romanization, Sok-phah, TPS) — takes
    /// the settings its preedit was last written under, so the list, pick and
    /// commit still match the buffer on screen (a Sok-phah buffer still decodes
    /// instead of committing raw shorthand keystrokes after a switch to TPS or
    /// TL, and a TL buffer does not decode as Sok-phah). Same-family TL ↔ POJ
    /// switches keep the settings in force so the output script updates
    /// mid-composition; if a cross-family switch follows without an intervening
    /// preedit write (e.g. Sok-phah TL → POJ → TPS), the commit falls back to
    /// `preedit_settings` (the settings that last wrote the preedit).
    fn composition_settings(&self) -> EngineSettings {
        let current_doc = self.settings.current();
        let now_ms = self.clock.now_ms();
        match &self.preedit_settings {
            Some(drawn)
                if self.is_tps_composition() || self.is_left_by_mode_change(&current_doc) =>
            {
                let mut settings = drawn.clone();
                settings.is_learning_paused = current_doc.is_learning_paused(now_ms);
                settings
            }
            _ => self.settings_from(&current_doc, now_ms),
        }
    }

    /// Abandons the composition. Nothing reaches the document.
    pub fn cancel_composition(&mut self, executor: &mut dyn ComposingEffectExecutor) {
        log::debug!("cancelComposition");
        let transition = engine::reset(self.stamp());
        self.apply(transition, &self.current_settings(), executor);
    }

    // Candidates

    /// Reads the candidates for the composition as it stands, ranked against
    /// what the user has committed before. One fetch: the engine reads the
    /// user's own data — frequency, custom dictionary, learned phrases —
    /// and ranks with it itself (user-data-engine-roadmap P3b / P5).
    pub fn fetch_candidates(&mut self) -> CandidateFetchOutcome {
        let settings = self.composition_settings();
        let Some(fetched) = engine::fetch_at_pos(&settings, self.stamp()) else {
            return CandidateFetchOutcome::Unavailable;
        };
        self.mirror(&fetched.transition, &settings);
        match fetched.candidates {
            Some(candidates) => CandidateFetchOutcome::Found(candidates),
            None => CandidateFetchOutcome::NotComposing,
        }
    }

    /// The cells the window shows for `candidates`, under one snapshot of the
    /// settings in force right now — one cell per engine row (under Combined the
    /// engine lists a candidate as two rows), so the window's indices are row indices (`CandidateSource::resolve`) — plus
    /// whether the first cell is the §34 literal, which takes no slot key.
    ///
    /// ONE snapshot for BOTH answers, so the cells and the key row can never
    /// be resolved against two different instants.
    pub fn presentation(
        &self,
        candidates: &[ContinuousCandidate],
    ) -> (Vec<PresentedCandidate>, bool) {
        let settings = self.current_settings();
        (
            presentation(candidates, &settings),
            leads_with_literal_roman(candidates, &settings),
        )
    }

    /// Commits `candidate`, which must come from the `fetch_candidates` call
    /// that produced the list the user is looking at. `script` picks WHICH of
    /// the candidate's two renderings the document gets; the engine resolves
    /// the text under the same settings snapshot (a one-script candidate
    /// writes its one script whichever is asked for), and —
    /// with the user data open — counts the pick under its `(display text,
    /// canonical TL)` identity (Core Principle #6), never the rendering.
    pub fn commit_candidate(
        &mut self,
        candidate: &ContinuousCandidate,
        script: CandidateScript,
        executor: &mut dyn ComposingEffectExecutor,
    ) -> CandidateCommitOutcome {
        let settings = self.composition_settings();
        log::debug!(
            "commitCandidate consumedBytes={}",
            candidate.consumed_span_end
        );
        let Some(committed) = engine::commit_continuous(
            &Self::candidate_args(candidate, script),
            &settings,
            self.stamp(),
            executor.host_cursor(true),
        ) else {
            return CandidateCommitOutcome::Unavailable;
        };
        let asks_refetch = committed
            .transition
            .effects
            .contains(&Effect::RefreshCandidates);
        let outcome = CandidateCommitOutcome::from_resolution(&committed.commit, asks_refetch);
        let swallows = committed.commit.swallows_preceding_auto_space;
        let prepends = committed.commit.prepends_leading_space;
        self.apply_with_resolution(
            Some(committed.transition),
            swallows,
            prepends,
            &settings,
            executor,
        );
        outcome
    }

    fn candidate_args(
        candidate: &ContinuousCandidate,
        script: CandidateScript,
    ) -> CommitContinuousArgs<'_> {
        CommitContinuousArgs {
            script: match script {
                CandidateScript::Primary => engine::CommitScript::Lead,
                CandidateScript::Alternate => engine::CommitScript::Other,
            },
            roman: &candidate.roman,
            canonical_text: &candidate.display_text,
            association_tl: &candidate.canonical_tl,
            hanji: candidate.hanji.as_deref(),
            consumed_bytes: candidate.consumed_span_end,
            syllable_count: candidate.syllable_count,
        }
    }

    /// The text `transition` wrote to the document, read off the effects —
    /// the mirror carries the display rendering, which the output settings
    /// can make differ from the document string.
    fn committed_text(transition: &ComposingTransition) -> Option<String> {
        transition
            .effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::CommitTextReplacingPreedit(text) => Some(text.clone()),
                _ => None,
            })
            .next_back()
    }

    /// Mirror first, then run the effects in the order the engine listed
    /// them. `None` is a round-trip that never reached the engine: nothing to
    /// mirror and nothing to perform. `settings` is the snapshot the request
    /// ran under, so the mode a composition is recorded as begun in is the
    /// one its first key was typed in.
    fn apply(
        &mut self,
        transition: Option<ComposingTransition>,
        settings: &EngineSettings,
        executor: &mut dyn ComposingEffectExecutor,
    ) {
        self.apply_with_resolution(transition, false, false, settings, executor);
    }

    fn apply_with_resolution(
        &mut self,
        transition: Option<ComposingTransition>,
        swallow_preceding_space: bool,
        prepend_leading_space: bool,
        settings: &EngineSettings,
        executor: &mut dyn ComposingEffectExecutor,
    ) {
        let Some(transition) = transition else { return };
        self.mirror(&transition, settings);
        let writes_preedit = transition
            .effects
            .iter()
            .any(|effect| matches!(effect, Effect::UpdatePreedit { .. }));
        if transition.is_composing && writes_preedit {
            self.preedit_settings = Some(settings.clone());
        }
        for effect in &transition.effects {
            match effect {
                // The engine already applied the handshake (learning included);
                // its decision is about predictions, which the desktop does not
                // show.
                Effect::NextWordDecided => {}
                Effect::CommitTextReplacingPreedit(text) if swallow_preceding_space => {
                    executor.commit_swallowing_preceding_space(text);
                }
                Effect::CommitTextReplacingPreedit(text) if prepend_leading_space => {
                    executor.execute(&Effect::CommitTextReplacingPreedit(format!(" {text}")));
                }
                Effect::UpdatePreedit { .. }
                | Effect::ClearPreeditWithoutCommit
                | Effect::CommitTextReplacingPreedit(_)
                | Effect::ClearCandidates
                | Effect::RefreshCandidates
                | Effect::ResetCandidateContext => executor.execute(effect),
            }
        }
    }

    /// Updates the mirror from an engine answer, without performing anything.
    /// The read paths use this directly: a fetch response still carries the
    /// authoritative composition state.
    /// `settings` is the snapshot the caller already holds; its mode pair is
    /// recorded only when a composition begins.
    fn mirror(&mut self, transition: &ComposingTransition, settings: &EngineSettings) {
        self.is_composing = transition.is_composing;
        self.raw_input = transition.raw_input.clone();
        self.display_text = transition.display_text.clone();
        self.display_caret_utf16 = transition.caret_utf16;
        if transition.is_composing {
            self.composition_mode = self
                .composition_mode
                .or(Some((settings.input_mode, settings.is_sokphah_enabled)));
        } else {
            self.composition_mode = None;
            self.preedit_settings = None;
        }
    }

    fn clear_mirror(&mut self) {
        self.is_composing = false;
        self.raw_input.clear();
        self.display_text.clear();
        self.display_caret_utf16 = 0;
        self.composition_mode = None;
        self.preedit_settings = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composing::EngineNextWord;
    use crate::settings::{SettingsDocument, StaticSettingsProvider};

    struct FixedClock(i64);

    impl Clock for FixedClock {
        fn now_ms(&self) -> i64 {
            self.0
        }
    }

    /// The engine's association window reads the stamp's clock (roadmap E2),
    /// so every request must carry the manager's clock, not a constant.
    #[test]
    fn a_request_stamp_carries_the_generation_and_the_clock() {
        let manager = ComposingManager::new(
            Arc::new(StaticSettingsProvider::new(SettingsDocument::default())),
            Box::new(EngineNextWord),
            Arc::new(FixedClock(42_000)),
            7,
        );
        assert_eq!(
            manager.stamp(),
            RequestStamp {
                generation: 7,
                now_ms: 42_000,
            }
        );
    }

    #[test]
    fn composition_settings_refreshes_learning_pause_across_clock_and_tps_preedit() {
        use std::sync::atomic::{AtomicI64, Ordering};

        struct MovableClock(AtomicI64);
        impl Clock for MovableClock {
            fn now_ms(&self) -> i64 {
                self.0.load(Ordering::Relaxed)
            }
        }

        struct SharedSettings(std::sync::Mutex<Arc<SettingsDocument>>);
        impl SettingsProvider for SharedSettings {
            fn current(&self) -> Arc<SettingsDocument> {
                Arc::clone(&self.0.lock().unwrap())
            }
        }

        let start = 1_700_000_000_000;
        let clock = Arc::new(MovableClock(AtomicI64::new(start)));
        let mut tps_doc = SettingsDocument::default();
        tps_doc.set_choice(&crate::settings::keys::INPUT_MODE, InputMode::Tps);
        let settings = Arc::new(SharedSettings(std::sync::Mutex::new(Arc::new(tps_doc))));
        let mut manager = ComposingManager::new(
            Arc::clone(&settings) as Arc<dyn SettingsProvider>,
            Box::new(EngineNextWord),
            Arc::clone(&clock) as Arc<dyn Clock>,
            1,
        );
        // Simulate an active TPS composition whose cached preedit_settings had learning active.
        manager.composition_mode = Some((InputMode::Tps, false));
        manager.preedit_settings = Some(EngineSettings {
            input_mode: InputMode::Tps,
            is_learning_paused: false,
            ..EngineSettings::DEFAULT
        });
        assert!(!manager.composition_settings().is_learning_paused);

        // Pausing mid-TPS-composition updates composition_settings immediately.
        let mut paused_doc = (*settings.current()).clone();
        paused_doc.set_i64(
            &crate::settings::keys::LEARNING_PAUSED_UNTIL_MS,
            start + crate::settings::learning_pause::PAUSE_DURATION_MS,
        );
        *settings.0.lock().unwrap() = Arc::new(paused_doc);
        assert!(manager.current_settings().is_learning_paused);
        assert!(manager.composition_settings().is_learning_paused);
        assert_eq!(manager.composition_settings().input_mode, InputMode::Tps);

        // Advancing the clock to the exact deadline automatically resumes learning.
        clock.0.store(
            start + crate::settings::learning_pause::PAUSE_DURATION_MS,
            Ordering::Relaxed,
        );
        assert!(!manager.current_settings().is_learning_paused);
        assert!(!manager.composition_settings().is_learning_paused);

        // Manual indefinite pause keeps learning paused even past the 30-minute deadline.
        let mut manual_doc = (*settings.current()).clone();
        manual_doc.set_bool(&crate::settings::keys::LEARNING_PAUSED, true);
        *settings.0.lock().unwrap() = Arc::new(manual_doc);
        assert!(manager.current_settings().is_learning_paused);
        assert!(manager.composition_settings().is_learning_paused);
        assert_eq!(manager.composition_settings().input_mode, InputMode::Tps);
    }
}
