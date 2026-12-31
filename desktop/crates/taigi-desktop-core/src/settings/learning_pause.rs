//! Temporary and manual adaptive-learning pause state over
//! `learningPaused` and `learningPausedUntilMs` (#1357). The timed deadline
//! uses wall-clock Unix epoch milliseconds so expiry progresses across
//! restarts and system sleep.
//!
//! Mutation and countdown-formatting helpers will be added here when
//! Windows, Linux, and Web wire pause UIs over `SettingsDocument`.

use super::{keys, SettingsDocument};

/// Default duration of a temporary learning pause, in minutes.
pub const PAUSE_DURATION_MINUTES: i64 = 30;

/// Default duration of a temporary learning pause, in milliseconds.
pub const PAUSE_DURATION_MS: i64 = PAUSE_DURATION_MINUTES * 60 * 1000;

/// Whether adaptive learning writes are manually paused indefinitely.
pub fn is_manually_paused(document: &SettingsDocument) -> bool {
    document.bool(&keys::LEARNING_PAUSED)
}

/// Milliseconds left in the current timed pause at `now_ms`, or `0` when
/// active, expired, or farther ahead than [`PAUSE_DURATION_MS`] (for example
/// after the system clock stepped backward).
pub fn remaining_ms(document: &SettingsDocument, now_ms: i64) -> i64 {
    let until_ms = document.i64(&keys::LEARNING_PAUSED_UNTIL_MS);
    match until_ms.checked_sub(now_ms) {
        Some(diff) if diff > 0 && diff <= PAUSE_DURATION_MS => diff,
        _ => 0,
    }
}

/// Whether adaptive learning writes are paused at `now_ms` (manually or via
/// an active timed pause).
pub fn is_paused(document: &SettingsDocument, now_ms: i64) -> bool {
    is_manually_paused(document) || remaining_ms(document, now_ms) > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paused_at(start: i64) -> SettingsDocument {
        let mut doc = SettingsDocument::default();
        doc.set_i64(
            &keys::LEARNING_PAUSED_UNTIL_MS,
            start.saturating_add(PAUSE_DURATION_MS),
        );
        doc
    }

    #[test]
    fn default_document_is_active() {
        let doc = SettingsDocument::default();
        assert!(!is_manually_paused(&doc));
        assert!(!is_paused(&doc, 0));
        assert!(!is_paused(&doc, 1_700_000_000_000));
        assert_eq!(remaining_ms(&doc, 1_700_000_000_000), 0);
    }

    #[test]
    fn expiry_boundary_tracks_exact_deadline() {
        let start = 1_700_000_000_000;
        let doc = paused_at(start);
        let until = start + PAUSE_DURATION_MS;

        assert!(is_paused(&doc, start));
        assert_eq!(remaining_ms(&doc, start), PAUSE_DURATION_MS);
        assert!(is_paused(&doc, until - 1));
        assert_eq!(remaining_ms(&doc, until - 1), 1);

        assert!(!is_paused(&doc, until));
        assert_eq!(remaining_ms(&doc, until), 0);
        assert!(!is_paused(&doc, until + 10_000));
    }

    #[test]
    fn deadlines_beyond_pause_duration_are_treated_as_expired() {
        let start = 1_700_000_000_000;
        let doc = paused_at(start);

        assert!(!is_paused(&doc, start - 1));
        assert_eq!(remaining_ms(&doc, start - 1), 0);
        assert!(!is_paused(&doc, start - 86_400_000));
        assert_eq!(remaining_ms(&doc, start - 86_400_000), 0);

        let mut extreme = SettingsDocument::default();
        extreme.set_i64(&keys::LEARNING_PAUSED_UNTIL_MS, i64::MAX);
        assert!(!is_paused(&extreme, i64::MIN));
        assert_eq!(remaining_ms(&extreme, i64::MIN), 0);
    }

    #[test]
    fn manual_pause_stays_active_regardless_of_clock_and_survives_general_reset() {
        let now = 1_700_000_000_000;
        let mut doc = SettingsDocument::default();
        doc.set_bool(&keys::LEARNING_PAUSED, true);

        assert!(is_manually_paused(&doc));
        assert!(is_paused(&doc, 0));
        assert!(is_paused(&doc, now));
        assert!(is_paused(&doc, now + 100 * PAUSE_DURATION_MS));
        assert!(is_paused(&doc, i64::MIN));
        assert!(is_paused(&doc, i64::MAX));
        assert_eq!(remaining_ms(&doc, now), 0);

        doc.reset_general();
        assert!(is_manually_paused(&doc));
        assert!(is_paused(&doc, now));

        doc.set_bool(&keys::LEARNING_PAUSED, false);
        assert!(!is_manually_paused(&doc));
        assert!(!is_paused(&doc, now));

        // When manual pause turns off, an active timed deadline still applies.
        doc.set_i64(&keys::LEARNING_PAUSED_UNTIL_MS, now + PAUSE_DURATION_MS);
        assert!(is_paused(&doc, now));
        assert!(!is_paused(&doc, now + PAUSE_DURATION_MS));
    }

    #[test]
    fn reset_general_preserves_learning_pause() {
        let start = 1_700_000_000_000;
        let mut doc = paused_at(start);
        doc.reset_general();
        assert!(is_paused(&doc, start));
        assert_eq!(
            doc.i64(&keys::LEARNING_PAUSED_UNTIL_MS),
            start + PAUSE_DURATION_MS
        );
    }
}
