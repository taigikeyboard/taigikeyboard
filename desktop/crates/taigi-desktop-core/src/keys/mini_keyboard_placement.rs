//! Where the on-screen mini keyboard sits and how large it is, once the user
//! has dragged or resized it (desktop TPS roadmap D6). The Windows and Linux
//! windows ask here; macOS, whose y runs up, keeps a Swift twin
//! (`MiniKeyboardPlacement.swift`).
//!
//! The place is stored as a share of the room the panel leaves in the work
//! area, not in pixels: it lands on screen on whichever monitor is typed on,
//! at any DPI and any panel size.

use crate::settings::{keys, SettingsDocument};

/// The sizes the grip reaches, as multiples of the shipped size.
const MIN_SCALE: f64 = 0.75;
const MAX_SCALE: f64 = 2.0;

/// The stored shares count in ten-thousandths, the stored scale in percent.
const SHARE_UNITS: f64 = 10_000.0;
const SCALE_UNITS: f64 = 100.0;

/// A rectangle in screen pixels, y running down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenRect {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

/// The user's placement. `Default` is the shipped one: the bottom centre, at
/// the shipped size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiniKeyboardPlacement {
    /// How far across the free room the panel sits, left to right and top to
    /// bottom, each `0.0..=1.0`. `None` until the user has moved it.
    pub shares: Option<(f64, f64)>,
    pub scale: f64,
}

impl Default for MiniKeyboardPlacement {
    fn default() -> Self {
        Self {
            shares: None,
            scale: 1.0,
        }
    }
}

impl MiniKeyboardPlacement {
    pub fn from_document(document: &SettingsDocument) -> Self {
        let share = |key| {
            let stored = document.i64(key);
            (stored >= 0).then(|| (stored as f64 / SHARE_UNITS).min(1.0))
        };
        Self {
            shares: share(&keys::MINI_KEYBOARD_X).zip(share(&keys::MINI_KEYBOARD_Y)),
            scale: (document.i64(&keys::MINI_KEYBOARD_SCALE) as f64 / SCALE_UNITS)
                .clamp(MIN_SCALE, MAX_SCALE),
        }
    }

    pub fn store(&self, document: &mut SettingsDocument) {
        if let Some((x, y)) = self.shares {
            document.set_i64(&keys::MINI_KEYBOARD_X, (x * SHARE_UNITS).round() as i64);
            document.set_i64(&keys::MINI_KEYBOARD_Y, (y * SHARE_UNITS).round() as i64);
        }
        document.set_i64(
            &keys::MINI_KEYBOARD_SCALE,
            (self.scale * SCALE_UNITS).round() as i64,
        );
    }

    /// The panel's frame in `work`: `base` is its size at scale 1 and
    /// `bottom_margin` the room under it before the user has moved it.
    pub fn frame(&self, work: ScreenRect, base: (f64, f64), bottom_margin: f64) -> ScreenRect {
        let scale = self.scale.min(largest_scale(work, base));
        let (width, height) = (base.0 * scale, base.1 * scale);
        let (free_x, free_y) = (work.width - width, work.height - height);
        let (x, y) = match self.shares {
            Some((x, y)) => (free_x * x, free_y * y),
            None => (free_x / 2.0, (free_y - bottom_margin).max(0.0)),
        };
        ScreenRect {
            left: work.left + x,
            top: work.top + y,
            width,
            height,
        }
    }

    /// The placement that puts the panel at `frame` in `work`.
    pub fn of_frame(frame: ScreenRect, work: ScreenRect, base: (f64, f64)) -> Self {
        let share = |offset: f64, free: f64| {
            if free > 0.0 {
                (offset / free).clamp(0.0, 1.0)
            } else {
                0.0
            }
        };
        Self {
            shares: Some((
                share(frame.left - work.left, work.width - frame.width),
                share(frame.top - work.top, work.height - frame.height),
            )),
            scale: (frame.width / base.0).clamp(MIN_SCALE, MAX_SCALE),
        }
    }
}

/// The largest scale at which the panel fits `work`.
fn largest_scale(work: ScreenRect, base: (f64, f64)) -> f64 {
    (work.width / base.0).min(work.height / base.1)
}

/// `start` dragged by `delta`, kept inside `work`.
pub fn moved_frame(start: ScreenRect, delta: (f64, f64), work: ScreenRect) -> ScreenRect {
    let within = |value: f64, low: f64, room: f64| value.clamp(low, low + room.max(0.0));
    ScreenRect {
        left: within(start.left + delta.0, work.left, work.width - start.width),
        top: within(start.top + delta.1, work.top, work.height - start.height),
        ..start
    }
}

/// `start` resized by dragging its bottom-right corner by `delta`, its shape
/// kept. The top left stays until the panel reaches an edge of `work`; from
/// there it grows away from that edge, so the size is not capped by where the
/// panel happens to sit (it ships near the bottom).
pub fn resized_frame(
    start: ScreenRect,
    delta: (f64, f64),
    work: ScreenRect,
    base: (f64, f64),
) -> ScreenRect {
    // The corner follows whichever axis the pointer pulled further.
    let across = (start.width + delta.0) / base.0;
    let down = (start.height + delta.1) / base.1;
    let started = start.width / base.0;
    let asked = if (across - started).abs() >= (down - started).abs() {
        across
    } else {
        down
    };
    let scale = asked
        .clamp(MIN_SCALE, MAX_SCALE)
        .min(largest_scale(work, base));
    let resized = ScreenRect {
        width: base.0 * scale,
        height: base.1 * scale,
        ..start
    };
    moved_frame(resized, (0.0, 0.0), work)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: ScreenRect = ScreenRect {
        left: 100.0,
        top: 50.0,
        width: 1000.0,
        height: 800.0,
    };
    const BASE: (f64, f64) = (400.0, 200.0);

    fn rect(left: f64, top: f64, width: f64, height: f64) -> ScreenRect {
        ScreenRect {
            left,
            top,
            width,
            height,
        }
    }

    #[test]
    fn an_untouched_panel_sits_at_the_bottom_centre() {
        // trace: free room 600 × 600; left 100 + 300, top 50 + 600 − 24.
        let placement = MiniKeyboardPlacement::from_document(&SettingsDocument::default());
        assert_eq!(placement, MiniKeyboardPlacement::default());
        assert_eq!(
            placement.frame(WORK, BASE, 24.0),
            rect(400.0, 626.0, 400.0, 200.0)
        );
    }

    #[test]
    fn a_dragged_panel_comes_back_where_it_was_left() {
        let start = MiniKeyboardPlacement::default().frame(WORK, BASE, 24.0);
        let moved = moved_frame(start, (-150.0, -326.0), WORK);
        assert_eq!(moved, rect(250.0, 300.0, 400.0, 200.0));
        let mut document = SettingsDocument::default();
        MiniKeyboardPlacement::of_frame(moved, WORK, BASE).store(&mut document);
        // trace: shares 150/600 = 0.25 and 250/600 = 0.41667 → 4167.
        let back = MiniKeyboardPlacement::from_document(&document).frame(WORK, BASE, 24.0);
        assert!((back.left - 250.0).abs() < 0.1 && (back.top - 300.0).abs() < 0.1);
    }

    #[test]
    fn a_drag_past_the_edge_stops_at_it() {
        let start = rect(400.0, 300.0, 400.0, 200.0);
        // trace: right edge 1100 − 400 = 700, bottom 850 − 200 = 650.
        assert_eq!(
            moved_frame(start, (9999.0, 9999.0), WORK),
            rect(700.0, 650.0, 400.0, 200.0)
        );
        assert_eq!(
            moved_frame(start, (-9999.0, -9999.0), WORK),
            rect(100.0, 50.0, 400.0, 200.0)
        );
    }

    #[test]
    fn the_grip_scales_the_panel_with_its_shape_kept() {
        let start = rect(100.0, 50.0, 400.0, 200.0);
        // trace: 200 further across = scale 1.5; the small y pull loses.
        assert_eq!(
            resized_frame(start, (200.0, 10.0), WORK, BASE),
            rect(100.0, 50.0, 600.0, 300.0)
        );
        assert_eq!(
            resized_frame(start, (-9999.0, 0.0), WORK, BASE).width,
            400.0 * MIN_SCALE
        );
        assert_eq!(
            resized_frame(start, (9999.0, 0.0), WORK, BASE).width,
            400.0 * MAX_SCALE
        );
    }

    #[test]
    fn a_resize_grows_away_from_the_edge_it_reaches() {
        // trace: from the shipped place (400, 626) to scale 2 = 800 × 400;
        // right edge 1100 − 800 = 300, bottom 850 − 400 = 450.
        let start = MiniKeyboardPlacement::default().frame(WORK, BASE, 24.0);
        assert_eq!(
            resized_frame(start, (400.0, 0.0), WORK, BASE),
            rect(300.0, 450.0, 800.0, 400.0)
        );
    }

    #[test]
    fn a_resize_never_outgrows_the_work_area() {
        // trace: 500 / 400 = 1.25 is the largest scale that fits.
        let small = rect(0.0, 0.0, 500.0, 300.0);
        let start = rect(50.0, 60.0, 400.0, 200.0);
        assert_eq!(
            resized_frame(start, (9999.0, 0.0), small, BASE),
            rect(0.0, 50.0, 500.0, 250.0)
        );
    }

    #[test]
    fn a_placement_fits_a_smaller_screen() {
        // trace: scale 2 is 800 × 400; a 500 × 300 work area allows 1.25.
        let placement = MiniKeyboardPlacement {
            shares: Some((1.0, 1.0)),
            scale: 2.0,
        };
        let small = rect(0.0, 0.0, 500.0, 300.0);
        assert_eq!(
            placement.frame(small, BASE, 24.0),
            rect(0.0, 50.0, 500.0, 250.0)
        );
    }

    #[test]
    fn unreadable_stored_values_stay_in_range() {
        let mut document = SettingsDocument::default();
        document.set_i64(&keys::MINI_KEYBOARD_X, 99_999);
        document.set_i64(&keys::MINI_KEYBOARD_Y, 0);
        document.set_i64(&keys::MINI_KEYBOARD_SCALE, 5);
        let placement = MiniKeyboardPlacement::from_document(&document);
        assert_eq!(placement.shares, Some((1.0, 0.0)));
        assert_eq!(placement.scale, MIN_SCALE);
    }

    #[test]
    fn the_general_reset_puts_the_panel_back() {
        let mut document = SettingsDocument::default();
        MiniKeyboardPlacement {
            shares: Some((0.1, 0.2)),
            scale: 1.5,
        }
        .store(&mut document);
        document.reset_general();
        assert_eq!(
            MiniKeyboardPlacement::from_document(&document),
            MiniKeyboardPlacement::default()
        );
    }
}
