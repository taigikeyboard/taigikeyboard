//! Temporary adaptive-learning pause state over `learningPausedUntilMs`
//! (#1357). Modeled on `update_schedule.rs` — wall-clock Unix epoch
//! milliseconds so expiry progresses across restarts and system sleep.

use super::{keys, SettingsDocument};

/// Default duration of a temporary learning pause, in minutes.
pub const PAUSE_DURATION_MINUTES: i64 = 30;

/// Default duration of a temporary learning pause, in milliseconds.
pub const PAUSE_DURATION_MS: i64 = PAUSE_DURATION_MINUTES * 60 * 1000;

/// Whether adaptive learning writes are paused at `now_ms`.
pub fn is_paused(document: &SettingsDocument, now_ms: i64) -> bool {
    document.i64(&keys::LEARNING_PAUSED_UNTIL_MS) > now_ms
}

/// Milliseconds left in the current pause at `now_ms`, or `0` when active or
/// expired.
pub fn remaining_ms(document: &SettingsDocument, now_ms: i64) -> i64 {
    let until_ms = document.i64(&keys::LEARNING_PAUSED_UNTIL_MS);
    if until_ms <= now_ms {
        0
    } else {
        until_ms.saturating_sub(now_ms)
    }
}

/// Whole minutes left, rounded up (`1..=30` for a fresh pause, never `0`), or
/// `None` when learning is active or the pause has expired.
pub fn remaining_minutes_rounded_up(document: &SettingsDocument, now_ms: i64) -> Option<i64> {
    let ms = remaining_ms(document, now_ms);
    if ms <= 0 {
        None
    } else {
        Some((ms.saturating_add(59_999) / 60_000).max(1))
    }
}

/// Starts (or restarts) a 30-minute pause beginning at `now_ms`.
pub fn pause(document: &mut SettingsDocument, now_ms: i64) {
    document.set_i64(
        &keys::LEARNING_PAUSED_UNTIL_MS,
        now_ms.saturating_add(PAUSE_DURATION_MS),
    );
}

/// Resumes adaptive learning immediately by clearing the stored deadline.
pub fn resume(document: &mut SettingsDocument) {
    document.remove(keys::LEARNING_PAUSED_UNTIL_MS.name);
}

/// Toggles pause state at `now_ms`; answers whether learning is now paused.
pub fn toggle(document: &mut SettingsDocument, now_ms: i64) -> bool {
    if is_paused(document, now_ms) {
        resume(document);
        false
    } else {
        pause(document, now_ms);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_document_is_active() {
        let doc = SettingsDocument::default();
        assert!(!is_paused(&doc, 0));
        assert!(!is_paused(&doc, 1_700_000_000_000));
        assert_eq!(remaining_ms(&doc, 1_700_000_000_000), 0);
        assert_eq!(remaining_minutes_rounded_up(&doc, 1_700_000_000_000), None);
    }

    #[test]
    fn expiry_boundary_and_minute_rounding() {
        let mut doc = SettingsDocument::default();
        let start = 1_700_000_000_000;
        pause(&mut doc, start);
        let until = start + PAUSE_DURATION_MS;

        assert!(is_paused(&doc, start));
        assert_eq!(remaining_ms(&doc, start), PAUSE_DURATION_MS);
        assert_eq!(remaining_minutes_rounded_up(&doc, start), Some(30));

        assert_eq!(remaining_minutes_rounded_up(&doc, until - 60_001), Some(2));
        assert_eq!(remaining_minutes_rounded_up(&doc, until - 60_000), Some(1));
        assert_eq!(remaining_minutes_rounded_up(&doc, until - 1), Some(1));
        assert!(is_paused(&doc, until - 1));

        assert!(!is_paused(&doc, until));
        assert_eq!(remaining_ms(&doc, until), 0);
        assert_eq!(remaining_minutes_rounded_up(&doc, until), None);
        assert!(!is_paused(&doc, until + 10_000));
    }

    #[test]
    fn toggle_pauses_resumes_and_restarts_after_expiry() {
        let mut doc = SettingsDocument::default();
        assert!(toggle(&mut doc, 10_000));
        assert!(is_paused(&doc, 10_000));
        assert_eq!(
            doc.i64(&keys::LEARNING_PAUSED_UNTIL_MS),
            10_000 + PAUSE_DURATION_MS
        );

        assert!(!toggle(&mut doc, 20_000));
        assert!(!doc.contains(keys::LEARNING_PAUSED_UNTIL_MS.name));
        assert!(!is_paused(&doc, 20_000));

        // After expiry, toggling pauses for another 30 minutes rather than resuming.
        assert!(toggle(&mut doc, 100_000));
        let expired = 100_000 + PAUSE_DURATION_MS;
        assert!(toggle(&mut doc, expired));
        assert_eq!(
            doc.i64(&keys::LEARNING_PAUSED_UNTIL_MS),
            expired + PAUSE_DURATION_MS
        );
    }

    #[test]
    fn saturates_on_extreme_timestamps() {
        let mut doc = SettingsDocument::default();
        pause(&mut doc, i64::MAX - 10);
        assert_eq!(doc.i64(&keys::LEARNING_PAUSED_UNTIL_MS), i64::MAX);
        assert_eq!(remaining_ms(&doc, i64::MIN), i64::MAX);
        assert_eq!(
            remaining_minutes_rounded_up(&doc, i64::MIN),
            Some(i64::MAX / 60_000)
        );
    }

    #[test]
    fn reset_general_preserves_learning_pause() {
        let mut doc = SettingsDocument::default();
        pause(&mut doc, 1_700_000_000_000);
        doc.reset_general();
        assert!(is_paused(&doc, 1_700_000_000_000));
        assert_eq!(
            doc.i64(&keys::LEARNING_PAUSED_UNTIL_MS),
            1_700_000_000_000 + PAUSE_DURATION_MS
        );
    }
}
