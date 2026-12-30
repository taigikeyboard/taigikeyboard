//! `EngineHandle` — singleton process-wide owner of the nextword engine.
//!
//! Per plan §3.6: one `Mutex<Engine>` per process. Mirrors
//! `engine/composing/src/handle.rs`.
//!
//! Generation-mismatch semantics (envelope-level): the platform increments
//! `Request.generation` on `onStartInputView` (IME-session change). On
//! mismatch the engine silently drops state to default BEFORE applying the
//! request, AND bumps `current_generation` by 1 so any in-flight async
//! `FilterPredictions` tagged with the pre-reset generation lands as
//! `was_stale=true` (post-impl PR #198 r3171677157 — preserving without
//! bumping would leave a window where a future intent could collide with
//! the in-flight query's generation). NO effects emitted from the drop.
//!
//! Distinct from `PersistedState.current_generation` (engine-internal,
//! per-intent monotonic, carried by `QueryPredictions.generation` and
//! re-checked on `FilterPredictions.query_generation`). Both axes use
//! `wrapping_add(1)`; `u64::MAX + 1 = 0` is a fresh current value, NOT a
//! reset.

use crate::api::{Engine, Handled, NextWordError};
use crate::requests;
use once_cell::sync::OnceCell;
use protos::engine::{AppConfig, NextWordRequest, NextWordResponse};
use std::sync::Mutex;

/// Synchronized handle wrapping `Mutex<Engine>` and the last seen envelope generation; use [`EngineHandle::instance`] for the process-wide singleton.
pub struct EngineHandle {
    nextword: Mutex<Engine>,
    last_generation: Mutex<u64>,
}

impl EngineHandle {
    /// Creates a fresh handle initialized at generation `0`.
    pub fn new() -> Self {
        Self {
            nextword: Mutex::new(Engine::new()),
            last_generation: Mutex::new(0),
        }
    }

    /// Process-wide singleton. Constructed lazily on first access.
    pub fn instance() -> &'static EngineHandle {
        static HANDLE: OnceCell<EngineHandle> = OnceCell::new();
        HANDLE.get_or_init(EngineHandle::new)
    }

    /// The committed word a word committed at `now_ms` would follow — the
    /// 10 s association window of `decide::committed_context` — for the
    /// composing fetch's context re-rank (§56). Advisory: read as of now,
    /// without the envelope generation check, and only orders candidates;
    /// a platform that reset its next-word context sends `ResetAll` /
    /// `ContextTimeoutFired`, which clear it here too.
    pub fn context_snapshot(&self, now_ms: i64) -> Option<(String, String)> {
        let engine = self
            .nextword
            .lock()
            .expect("nextword engine mutex poisoned");
        crate::decide::committed_context(&engine.state, now_ms)
    }

    /// Top-level nextword dispatch. Performs envelope generation-mismatch
    /// reset before delegating to the pure dispatch table.
    ///
    /// LOCK ORDER: always lock `nextword` first, then `last_generation`.
    /// Never call platform / FFI / log code while either lock is held.
    /// Mirrors composing/src/handle.rs:55-60.
    pub fn handle(
        &self,
        req: &NextWordRequest,
        config: &AppConfig,
        generation: u64,
    ) -> Result<NextWordResponse, NextWordError> {
        self.handle_recording(req, config, generation)
            .map(|handled| handled.response)
    }

    /// [`handle`](Self::handle), with the bigrams a decision recorded — for
    /// the engine's own association store.
    pub fn handle_recording(
        &self,
        req: &NextWordRequest,
        config: &AppConfig,
        generation: u64,
    ) -> Result<Handled, NextWordError> {
        let mut engine = self
            .nextword
            .lock()
            .expect("nextword engine mutex poisoned");
        let mut last_gen = self
            .last_generation
            .lock()
            .expect("last_generation mutex poisoned");
        if *last_gen != generation {
            // Silent state drop — NO effects emitted from the reset itself.
            engine.reset();
            *last_gen = generation;
        }
        requests::handle(req, &mut engine, config)
    }
}

impl Default for EngineHandle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> AppConfig {
        AppConfig {
            input_mode: "tl".to_owned(),
            oo_doubletap_enabled: false,
            nn_doubletap_enabled: false,
            is_hanji_first: false,
            output_both_scripts: false,
            candidate_display_mode: 0,
            syllable_separator: 0,
            force_lowercase_nasal_marker: false,
            tps_or_maps_to_er: false,
            hanji_conversion: None,
            dictionary_sources: None,
            custom_dictionary_disabled: false,
            c_types_affricate: false,
            f_types_hyphen: false,
            khinsiann_in_hanji: false,
            han_lo_mixed: false,
            tps_auto_correct_disabled: false,
            tps_auto_correct_rules: None,
            auto_space_enabled: false,
            han_lo_auto_space_enabled: false,
            han_lo_in_word_hyphen_enabled: false,
            nasal_marker_case_mode: 0,
            learning_paused: false,
            prefer_poj_output: false,
            sh_preedit_syllable_spaces: false,
        }
    }

    /// Regression guard for PR #198 r3171677157: preserve-only would let an
    /// in-flight `FilterPredictions` tagged with the pre-reset
    /// `current_generation` collide with state's value after a same-cycle
    /// reset. Bump-on-reset closes the window — the post-reset state's
    /// `current_generation` is strictly newer than any pre-reset value.
    #[test]
    fn envelope_reset_bumps_current_generation_so_in_flight_filter_drops_as_stale() {
        let mut engine = Engine::new();
        engine.state.current_generation = 5;
        engine.state.predictions_visible = true;
        engine.state.last_selected_word = Some("早安".to_owned());

        // Pre-reset: an async predict() round was tagged at gen=5.
        let pre_reset_query_gen = engine.state.current_generation;

        // Envelope mismatch fires reset (no effects, but current_generation
        // bumps so pre-reset in-flight queries can't collide).
        engine.reset();

        assert_eq!(engine.state.current_generation, 6);
        assert!(
            !engine.state.predictions_visible,
            "predictions_visible reset"
        );
        assert_eq!(
            engine.state.last_selected_word, None,
            "last_selected_word reset"
        );

        // Filter the pre-reset query against the post-reset state.
        let result = engine
            .filter(Vec::new(), pre_reset_query_gen, 0, 30, &config())
            .expect("filter ok");
        assert!(result.was_stale, "pre-reset query must drop as stale");
    }

    /// Wrap-around at `u64::MAX` mirrors the per-intent bump behavior.
    // INVARIANT_CONTINUOUS_CONTEXT_RERANK (§56): the snapshot is the last
    // committed word inside its 10 s association window (strict `<`), and
    // nothing once the state is reset.
    #[test]
    fn context_snapshot_follows_the_association_window() {
        let handle = EngineHandle::new();
        {
            let mut engine = handle.nextword.lock().unwrap();
            engine.state.last_selected_word = Some("我".to_owned());
            engine.state.last_selected_roman = Some("guá".to_owned());
            engine.state.last_selection_time_ms = 1_000;
        }
        assert_eq!(
            handle.context_snapshot(10_999),
            Some(("我".to_owned(), "guá".to_owned()))
        );
        assert_eq!(handle.context_snapshot(11_000), None, "window is strict <");
        handle.nextword.lock().unwrap().reset();
        assert_eq!(handle.context_snapshot(1_000), None);
    }

    #[test]
    fn envelope_reset_wraps_at_u64_max() {
        let mut engine = Engine::new();
        engine.state.current_generation = u64::MAX;
        engine.reset();
        assert_eq!(engine.state.current_generation, 0, "wrapping_add expected");
    }
}
