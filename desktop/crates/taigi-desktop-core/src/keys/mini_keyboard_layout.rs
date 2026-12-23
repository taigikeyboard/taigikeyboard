//! Where everything sits on the on-screen mini keyboard (desktop TPS roadmap
//! D6), in px before the display's and the user's scale: the Windows and Linux
//! windows draw and hit-test by it, so a click finds the same cap on both.
//! macOS lays its caps out as views (`TpsKeyboardPanel.swift`), with the same
//! sizes.

use super::{moved_frame, resized_frame, tps_keyboard_rows, ScreenRect};
use super::{TpsKeyCap, TpsKeyCapIndex, TpsKeyboardRow};
use crate::settings::InputMode;

/// A key cap's side and the gap between caps.
pub const CAP_SIZE: f32 = 48.0;
const CAP_GAP: f32 = 6.0;
const CAP_PITCH: f32 = CAP_SIZE + CAP_GAP;
pub const CAP_CORNER_RADIUS: f32 = 6.0;
/// The inset of the cap's corner labels from its edges.
pub const CAP_INSET: f32 = 4.0;
const PADDING: f32 = 12.0;
/// The corner a drag resizes the panel by, and the three diagonals drawn in it.
const GRIP_SIZE: f32 = 24.0;
const GRIP_INSET: f32 = 6.0;
pub const GRIP_STROKE: f32 = 1.5;
/// How far the panel sits above the bottom of the work area until it is moved.
pub const BOTTOM_MARGIN: f32 = 24.0;
/// The sizes of the glyph, the Shift glyph and the key's label on a cap.
pub const GLYPH_SIZE: f32 = 22.0;
pub const SHIFT_GLYPH_SIZE: f32 = 13.0;
pub const LABEL_SIZE: f32 = 11.0;

/// What a drag on the panel's ground does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiniKeyboardDrag {
    Move,
    Resize,
}

impl MiniKeyboardDrag {
    /// The drag a press at `point`, off every cap, begins: of the size from the
    /// corner grip, of the panel anywhere else.
    pub fn at(point: (f32, f32)) -> Self {
        let (width, height) = panel_size();
        if point.0 >= width - GRIP_SIZE && point.1 >= height - GRIP_SIZE {
            Self::Resize
        } else {
            Self::Move
        }
    }

    /// The panel's frame once the pointer has gone `delta` from where the drag
    /// began, the panel then at `start`. `scale` is the display's.
    pub fn frame(
        self,
        start: ScreenRect,
        delta: (f64, f64),
        work: ScreenRect,
        scale: f32,
    ) -> ScreenRect {
        match self {
            Self::Move => moved_frame(start, delta, work),
            Self::Resize => resized_frame(start, delta, work, base_size(scale)),
        }
    }
}

/// The panel's size: the widest row (its indent and caps) and the rows of
/// caps, padded. The same under every mode, whose rows are the same keys.
pub fn panel_size() -> (f32, f32) {
    let rows = tps_keyboard_rows(InputMode::Tps);
    let width = rows
        .iter()
        .map(|row| (row.indent + row.caps.len() as f32) * CAP_PITCH - CAP_GAP)
        .fold(0.0_f32, f32::max);
    let height = rows.len() as f32 * CAP_PITCH - CAP_GAP;
    (width + 2.0 * PADDING, height + 2.0 * PADDING)
}

/// The panel's size in screen pixels at the user's scale 1, on a display of
/// `scale`.
pub fn base_size(scale: f32) -> (f64, f64) {
    let (width, height) = panel_size();
    let scale = f64::from(scale);
    (f64::from(width) * scale, f64::from(height) * scale)
}

/// The top left of a cap — where it is drawn and where a press finds it.
pub fn cap_origin(row_index: usize, row: &TpsKeyboardRow, cap_index: usize) -> (f32, f32) {
    (
        PADDING + (row.indent + cap_index as f32) * CAP_PITCH,
        PADDING + row_index as f32 * CAP_PITCH,
    )
}

/// The cap under `point` — where it sits and what it is — and whether the
/// point is in its top half, the Shift glyph's.
pub fn cap_at(
    rows: &[TpsKeyboardRow],
    point: (f32, f32),
) -> Option<(TpsKeyCapIndex, &TpsKeyCap, bool)> {
    rows.iter().enumerate().find_map(|(row_index, row)| {
        row.caps.iter().enumerate().find_map(|(cap_index, cap)| {
            let (x, y) = cap_origin(row_index, row, cap_index);
            let is_inside =
                (x..x + CAP_SIZE).contains(&point.0) && (y..y + CAP_SIZE).contains(&point.1);
            let index = TpsKeyCapIndex {
                row: row_index,
                cap: cap_index,
            };
            is_inside.then_some((index, cap, point.1 < y + CAP_SIZE / 2.0))
        })
    })
}

/// The grip's three short diagonals, each from its bottom left end to its top
/// right one, as a window's size grip is drawn.
pub fn grip_lines() -> [((f32, f32), (f32, f32)); 3] {
    let (width, height) = panel_size();
    let (right, bottom) = (width - GRIP_INSET, height - GRIP_INSET);
    [1.0, 2.0, 3.0].map(|step| {
        let length = (GRIP_SIZE - GRIP_INSET) * step / 4.0;
        ((right - length, bottom), (right, bottom - length))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_is_as_wide_as_its_widest_staggered_row() {
        // trace: rows 12 @0, 10 @0.5, 10 @0.75, 10 @1.25 key widths; pitch
        // 54 → widths 642, 561, 574.5, 601.5; the number row is widest.
        // Height: 4 × 54 − 6 = 210. Plus 12 padding each side.
        assert_eq!(panel_size(), (642.0 + 24.0, 210.0 + 24.0));
        assert_eq!(base_size(1.5), (999.0, 351.0));
    }

    #[test]
    fn a_point_on_a_cap_names_it_and_its_half() {
        // trace: pitch 54, padding 12. Row 0 (indent 0): `1` at x 12..60,
        // y 12..60 — top half above y 36. Row 1 (indent 0.5): `Q` at
        // x 12 + 27 = 39..87, y 66..114.
        let rows = tps_keyboard_rows(InputMode::Tps);
        let label = |point| cap_at(rows, point).map(|(_, cap, top)| (cap.label, top));
        assert_eq!(label((13.0, 13.0)), Some((Some('1'), true)));
        assert_eq!(label((59.0, 59.0)), Some((Some('1'), false)));
        assert_eq!(label((66.0, 20.0)), Some((Some('2'), true)));
        assert_eq!(label((40.0, 70.0)), Some((Some('Q'), true)));
        assert_eq!(label((40.0, 100.0)), Some((Some('Q'), false)));
    }

    #[test]
    fn a_point_in_a_gap_or_the_padding_names_no_cap() {
        // trace: x 61 is the gap after `1`; y 62 the gap under row 0; row 1
        // starts half a key in, so x 20 on it is before `Q`; x 700 is past
        // the widest row; y 400 is below the last.
        let rows = tps_keyboard_rows(InputMode::Tps);
        for point in [
            (5.0, 20.0),
            (61.0, 20.0),
            (20.0, 62.0),
            (20.0, 70.0),
            (700.0, 20.0),
            (20.0, 400.0),
        ] {
            assert!(cap_at(rows, point).is_none(), "{point:?}");
        }
    }

    #[test]
    fn every_mode_has_caps_at_the_same_places() {
        let places = |mode| -> Vec<(f32, f32)> {
            tps_keyboard_rows(mode)
                .iter()
                .enumerate()
                .flat_map(|(row_index, row)| {
                    (0..row.caps.len()).map(move |cap| cap_origin(row_index, row, cap))
                })
                .collect()
        };
        for mode in [InputMode::Tl, InputMode::Poj] {
            assert_eq!(places(mode), places(InputMode::Tps));
        }
    }

    #[test]
    fn the_grip_is_the_bottom_right_corner_and_no_cap_reaches_it() {
        let (width, height) = panel_size();
        assert_eq!(
            MiniKeyboardDrag::at((width - 1.0, height - 1.0)),
            MiniKeyboardDrag::Resize
        );
        for point in [(width - 30.0, height - 1.0), (1.0, 1.0)] {
            assert_eq!(MiniKeyboardDrag::at(point), MiniKeyboardDrag::Move);
        }
        let rows = tps_keyboard_rows(InputMode::Tps);
        assert!(cap_at(rows, (width - GRIP_SIZE, height - GRIP_SIZE)).is_none());
    }
}
