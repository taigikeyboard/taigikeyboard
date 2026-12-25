//! The on-screen mini keyboard (desktop TPS roadmap D6) as this process holds
//! it: the caps of the input mode, where the mouse pressed, the drag that moves
//! or resizes the panel, and its pixels. The window around it is the binary's.
//! Layout and behaviour are the Windows panel's (`ui/tps_keyboard.rs`).

use std::time::{Duration, Instant};

use taigi_desktop_core::keys::mini_keyboard_layout::{
    base_size, cap_at, cap_origin, grip_lines, panel_size, MiniKeyboardDrag, BOTTOM_MARGIN,
    CAP_CORNER_RADIUS, CAP_INSET, CAP_SIZE, GLYPH_SIZE, GRIP_STROKE, LABEL_SIZE, SHIFT_GLYPH_SIZE,
};
use taigi_desktop_core::keys::{
    tps_keyboard_rows, MiniKeyboardPlacement, ScreenRect, TpsKeyCap, TpsKeyCapIndex, TpsKeyboardRow,
};
use taigi_desktop_core::settings::{InputMode, SettingChoice};

use crate::paint;
use crate::protocol::{Chrome, Event, KeyboardPanel};
use crate::text::{Face, Fonts, TextBox};
use crate::Rect;

/// How long a typed key's cap stays lit.
const FLASH: Duration = Duration::from_millis(150);

/// A drag under way: what it does, the pointer and the panel's frame it began
/// from, and the work area it stays in.
#[derive(Clone, Copy, Debug)]
struct Drag {
    kind: MiniKeyboardDrag,
    pointer: (f64, f64),
    frame: ScreenRect,
    work: ScreenRect,
}

pub struct MiniKeyboard {
    panel: KeyboardPanel,
    rows: &'static [TpsKeyboardRow],
    /// The display's scale factor; the user's own size is `frame` over it.
    display_scale: f32,
    /// The window's frame, in screen pixels.
    frame: ScreenRect,
    work: ScreenRect,
    drag: Option<Drag>,
    /// The cap the left button went down on, lit until the button comes up.
    pressed: Option<TpsKeyCapIndex>,
    /// The cap flashing now, and when its flash ends.
    flash: Option<(TpsKeyCapIndex, Instant)>,
}

impl MiniKeyboard {
    pub fn new(panel: KeyboardPanel, work: ScreenRect, display_scale: f32) -> Self {
        let frame = placed_frame(&panel, work, display_scale);
        Self {
            rows: tps_keyboard_rows(mode_of(&panel)),
            panel,
            display_scale,
            frame,
            work,
            drag: None,
            pressed: None,
            flash: None,
        }
    }

    pub fn chrome(&self) -> &Chrome {
        &self.panel.chrome
    }

    pub fn frame(&self) -> ScreenRect {
        self.frame
    }

    /// The input method asks for `panel`. A drag under way keeps the frame the
    /// mouse gave it.
    pub fn update(&mut self, panel: KeyboardPanel) {
        if panel.mode != self.panel.mode {
            self.rows = tps_keyboard_rows(mode_of(&panel));
            self.pressed = None;
            self.flash = None;
        }
        self.panel = panel;
        self.settle();
    }

    /// The screen typed on, and its scale. Nothing moves when neither changed.
    pub fn set_screen(&mut self, work: ScreenRect, display_scale: f32) {
        if (work, display_scale) == (self.work, self.display_scale) {
            return;
        }
        self.work = work;
        self.display_scale = display_scale;
        self.settle();
    }

    fn settle(&mut self) {
        if self.drag.is_none() {
            self.frame = placed_frame(&self.panel, self.work, self.display_scale);
        }
    }

    /// The left button went down at `point` (window px), the pointer at
    /// `pointer` on the screen. A press on a cap lights it; one anywhere else
    /// begins a drag — of the size from the grip, of the panel otherwise.
    pub fn press(&mut self, point: (f32, f32), pointer: Option<(f64, f64)>) {
        let point = self.panel_point(point);
        if let Some((index, ..)) = cap_at(self.rows, point) {
            self.pressed = Some(index);
            return;
        }
        let Some(pointer) = pointer else {
            return;
        };
        self.drag = Some(Drag {
            kind: MiniKeyboardDrag::at(point),
            pointer,
            frame: self.frame,
            work: self.work,
        });
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The pointer moved to `pointer` on the screen. Whether the frame moved.
    pub fn drag_to(&mut self, pointer: (f64, f64)) -> bool {
        let Some(drag) = self.drag else {
            return false;
        };
        let delta = (pointer.0 - drag.pointer.0, pointer.1 - drag.pointer.1);
        let frame = drag
            .kind
            .frame(drag.frame, delta, drag.work, self.display_scale);
        let has_moved = frame != self.frame;
        self.frame = frame;
        has_moved
    }

    /// The left button came up at `point` (window px): a drag ends where it
    /// stands, a press types its cap when it comes up over that cap — anywhere
    /// else, nothing. The half is read where the button comes up. A click that
    /// moved nothing leaves no place to store.
    pub fn release(&mut self, point: (f32, f32)) -> Option<Event> {
        if let Some(drag) = self.drag.take() {
            if self.frame == drag.frame {
                // What a drag put off (another screen, a new size) shows now.
                self.settle();
                return None;
            }
            let base = base_size(self.display_scale);
            let placement = MiniKeyboardPlacement::of_frame(self.frame, drag.work, base);
            let (x, y) = placement.shares?;
            // The input method answers with this same place; until then a new
            // screen must not send the panel back to the old one.
            self.panel.place = Some((x, y));
            self.panel.scale = placement.scale;
            return Some(Event::Placed {
                x,
                y,
                scale: placement.scale,
            });
        }
        let pressed = self.pressed.take()?;
        let (index, _, is_top_half) = cap_at(self.rows, self.panel_point(point))?;
        (index == pressed).then_some(Event::Press {
            row: index.row as u32,
            cap: index.cap as u32,
            is_top_half,
        })
    }

    /// Lights `cap`; a new key moves the light.
    pub fn flash(&mut self, cap: TpsKeyCapIndex, now: Instant) {
        self.flash = Some((cap, now + FLASH));
    }

    /// When the flash under way ends.
    pub fn flash_ends(&self) -> Option<Instant> {
        self.flash.map(|(_, ends)| ends)
    }

    /// Whether a flash was over at `now` and is taken down.
    pub fn end_flash(&mut self, now: Instant) -> bool {
        let is_over = self.flash.is_some_and(|(_, ends)| now >= ends);
        if is_over {
            self.flash = None;
        }
        is_over
    }

    /// Screen px per px of the layout below: the display's and the user's.
    fn scale(&self) -> f32 {
        (self.frame.width / f64::from(panel_size().0)) as f32
    }

    fn panel_point(&self, point: (f32, f32)) -> (f32, f32) {
        let scale = self.scale();
        (point.0 / scale, point.1 / scale)
    }

    /// The panel into `buffer`, which the caller has cleared. `chrome` is
    /// [`Self::chrome`] in the desktop's colors; `size` the window in px.
    pub fn paint(&self, fonts: &Fonts, chrome: &Chrome, buffer: &mut [u32], size: (u32, u32)) {
        let scale = self.scale();
        let window = Rect {
            x: 0.0,
            y: 0.0,
            w: size.0 as f32,
            h: size.1 as f32,
        };
        let border = paint::pack(paint::mix(chrome.text_color, chrome.background_color, 80));
        let radius = paint::capped_radius(chrome.radius as f32 * scale, window, None);
        paint::fill_round(
            buffer,
            size.0,
            size.1,
            window,
            radius,
            paint::pack(chrome.background_color),
        );
        paint::stroke_round(buffer, size.0, size.1, window, radius, border);
        let flashed = self.flash.map(|(cap, _)| cap);
        for (row_index, row) in self.rows.iter().enumerate() {
            for (cap_index, cap) in row.caps.iter().enumerate() {
                let (x, y) = cap_origin(row_index, row, cap_index);
                let index = Some(TpsKeyCapIndex {
                    row: row_index,
                    cap: cap_index,
                });
                let frame = Rect {
                    x: x * scale,
                    y: y * scale,
                    w: CAP_SIZE * scale,
                    h: CAP_SIZE * scale,
                };
                let radius = CAP_CORNER_RADIUS * scale;
                let is_lit = flashed == index || self.pressed == index;
                if is_lit {
                    let highlight = paint::pack(chrome.selected_background_color);
                    paint::fill_round(buffer, size.0, size.1, frame, radius, highlight);
                }
                paint::stroke_round(buffer, size.0, size.1, frame, radius, border);
                draw_cap_text(fonts, chrome, cap, (frame, scale), is_lit, buffer, size);
            }
        }
        let grip = paint::pack(paint::mix(chrome.text_color, chrome.background_color, 150));
        for ((left, bottom), (right, top)) in grip_lines() {
            paint::stroke_line(
                buffer,
                size,
                (left * scale, bottom * scale),
                (right * scale, top * scale),
                GRIP_STROKE * scale,
                grip,
            );
        }
    }
}

/// The key's label top left, the Shift glyph top right, the glyph large in
/// the middle.
fn draw_cap_text(
    fonts: &Fonts,
    chrome: &Chrome,
    cap: &TpsKeyCap,
    (frame, scale): (Rect, f32),
    is_lit: bool,
    buffer: &mut [u32],
    size: (u32, u32),
) {
    let colour = |text_parts: u32| {
        if is_lit {
            chrome.selected_text_color
        } else {
            paint::mix(chrome.text_color, chrome.background_color, text_parts)
        }
    };
    // A cap without a label shows the key's own characters.
    let glyph_face = match cap.label {
        Some(_) => Face::TpsGlyph,
        None => Face::System,
    };
    let inset = CAP_INSET * scale;
    let corner_height = SHIFT_GLYPH_SIZE * 1.4 * scale;
    let mut draw = |text: &str, face: Face, px: f32, frame: Rect, rgb: u32| {
        let text_box = TextBox { frame, px, face };
        fonts.draw_text(text, text_box, rgb, buffer, size);
    };
    if let Some(label) = cap.label {
        let corner = Rect {
            x: frame.x + inset,
            y: frame.y + inset,
            w: frame.w / 2.0,
            h: corner_height,
        };
        let label = label.to_string();
        draw(
            &label,
            Face::System,
            LABEL_SIZE * scale,
            corner,
            colour(110),
        );
    }
    if let Some(shift_glyph) = cap.shift_glyph {
        let px = SHIFT_GLYPH_SIZE * scale;
        let width = fonts.text_width(shift_glyph, px, glyph_face);
        let corner = Rect {
            x: frame.x + frame.w - inset - width,
            y: frame.y + inset,
            w: width.max(1.0),
            h: corner_height,
        };
        draw(shift_glyph, glyph_face, px, corner, colour(150));
    }
    let px = GLYPH_SIZE * scale;
    let width = fonts.text_width(cap.glyph, px, glyph_face);
    let top = frame.y + inset + corner_height / 2.0;
    let middle = Rect {
        x: frame.x + (frame.w - width) / 2.0,
        y: top,
        w: width.max(1.0),
        h: frame.y + frame.h - top,
    };
    draw(cap.glyph, glyph_face, px, middle, colour(255));
}

/// The mode whose caps are drawn; an unknown spelling is the shipped mode's.
fn mode_of(panel: &KeyboardPanel) -> InputMode {
    InputMode::from_raw(&panel.mode).unwrap_or(InputMode::Tl)
}

fn placed_frame(panel: &KeyboardPanel, work: ScreenRect, display_scale: f32) -> ScreenRect {
    let placement = MiniKeyboardPlacement {
        shares: panel.place,
        scale: panel.scale,
    };
    placement.frame(
        work,
        base_size(display_scale),
        f64::from(BOTTOM_MARGIN * display_scale),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: ScreenRect = ScreenRect {
        left: 0.0,
        top: 0.0,
        width: 1920.0,
        height: 1080.0,
    };

    fn panel(mode: InputMode) -> KeyboardPanel {
        KeyboardPanel {
            mode: mode.raw().to_owned(),
            place: None,
            scale: 1.0,
            chrome: Chrome::default(),
        }
    }

    fn keyboard(mode: InputMode) -> MiniKeyboard {
        MiniKeyboard::new(panel(mode), WORK, 1.0)
    }

    /// The window point at the middle of a cap, `down` of its height from the
    /// top.
    fn cap_point(keyboard: &MiniKeyboard, row: usize, cap: usize, down: f32) -> (f32, f32) {
        let (x, y) = cap_origin(row, &keyboard.rows[row], cap);
        let scale = keyboard.scale();
        ((x + CAP_SIZE / 2.0) * scale, (y + CAP_SIZE * down) * scale)
    }

    #[test]
    fn a_click_reports_the_cap_and_its_half_at_any_size() {
        for (mode, scale) in [
            (InputMode::Tl, 1.0),
            (InputMode::Poj, 2.0),
            (InputMode::Tps, 0.75),
        ] {
            let mut keyboard = MiniKeyboard::new(
                KeyboardPanel {
                    scale,
                    ..panel(mode)
                },
                WORK,
                1.0,
            );
            for (down, is_top_half) in [(0.2, true), (0.8, false)] {
                let point = cap_point(&keyboard, 2, 9, down);
                keyboard.press(point, Some((0.0, 0.0)));
                assert!(!keyboard.is_dragging());
                assert_eq!(
                    keyboard.release(point),
                    Some(Event::Press {
                        row: 2,
                        cap: 9,
                        is_top_half,
                    })
                );
            }
        }
    }

    #[test]
    fn a_press_that_comes_up_elsewhere_types_nothing() {
        let mut keyboard = keyboard(InputMode::Tl);
        let (from, to) = (
            cap_point(&keyboard, 0, 0, 0.5),
            cap_point(&keyboard, 0, 1, 0.5),
        );
        keyboard.press(from, None);
        assert_eq!(keyboard.release(to), None);
        // The press ended there: a second release has nothing to type.
        assert_eq!(keyboard.release(from), None);
    }

    #[test]
    fn a_drag_on_the_padding_moves_the_panel_and_reports_a_place_that_holds() {
        let mut keyboard = keyboard(InputMode::Tl);
        let start = keyboard.frame();
        keyboard.press((3.0, 3.0), Some((500.0, 900.0)));
        assert!(keyboard.drag_to((400.0, 600.0)));
        let moved = keyboard.frame();
        assert_eq!(
            (moved.left, moved.top),
            (start.left - 100.0, start.top - 300.0)
        );
        assert_eq!((moved.width, moved.height), (start.width, start.height));
        let Some(Event::Placed { x, y, scale }) = keyboard.release((3.0, 3.0)) else {
            panic!("a drag reports where it ended");
        };
        assert!((scale - 1.0).abs() < 1e-6);
        // The answer from the input method puts the panel where it stands.
        keyboard.update(KeyboardPanel {
            place: Some((x, y)),
            scale,
            ..panel(InputMode::Tl)
        });
        let kept = keyboard.frame();
        assert!((kept.left - moved.left).abs() < 0.01 && (kept.top - moved.top).abs() < 0.01);
    }

    #[test]
    fn a_drag_on_the_corner_resizes_the_panel() {
        let mut keyboard = keyboard(InputMode::Tps);
        keyboard.press((3.0, 3.0), Some((0.0, 0.0)));
        keyboard.drag_to((-5000.0, -5000.0));
        keyboard.release((3.0, 3.0));
        let start = keyboard.frame();
        assert_eq!((start.left, start.top), (0.0, 0.0));
        let corner = (start.width as f32 - 4.0, start.height as f32 - 4.0);
        keyboard.press(corner, Some((600.0, 200.0)));
        assert!(keyboard.drag_to((600.0 + start.width / 2.0, 200.0)));
        let grown = keyboard.frame();
        assert_eq!((grown.left, grown.top), (0.0, 0.0));
        assert!((grown.width - start.width * 1.5).abs() < 0.01);
        assert!((grown.height - start.height * 1.5).abs() < 0.01);
        assert!(matches!(
            keyboard.release(corner),
            Some(Event::Placed { scale, .. }) if (scale - 1.5).abs() < 1e-6
        ));
    }

    #[test]
    fn a_click_on_the_padding_stores_no_place() {
        let mut keyboard = keyboard(InputMode::Tl);
        keyboard.press((3.0, 3.0), Some((10.0, 10.0)));
        assert!(!keyboard.drag_to((10.0, 10.0)));
        assert_eq!(keyboard.release((3.0, 3.0)), None);
    }

    #[test]
    fn a_page_from_the_input_method_does_not_end_a_drag() {
        let mut keyboard = keyboard(InputMode::Tl);
        keyboard.press((3.0, 3.0), Some((500.0, 900.0)));
        keyboard.drag_to((400.0, 600.0));
        let dragged = keyboard.frame();
        keyboard.update(panel(InputMode::Poj));
        assert_eq!(keyboard.frame(), dragged);
        assert!(keyboard.is_dragging());
    }

    #[test]
    fn a_flash_ends_after_its_time() {
        let mut keyboard = keyboard(InputMode::Tl);
        let now = Instant::now();
        keyboard.flash(TpsKeyCapIndex { row: 0, cap: 0 }, now);
        assert!(!keyboard.end_flash(now));
        assert!(keyboard.end_flash(now + FLASH));
        assert_eq!(keyboard.flash_ends(), None);
    }

    /// Every cap draws ink, and the lit one is filled: the pixels at two
    /// modes and a size other than the shipped one.
    #[test]
    fn the_caps_and_the_lit_one_are_drawn() {
        let fonts = Fonts::load();
        for mode in [InputMode::Tl, InputMode::Tps] {
            let mut keyboard = keyboard(mode);
            keyboard.flash(TpsKeyCapIndex { row: 1, cap: 0 }, Instant::now());
            let frame = keyboard.frame();
            let size = (frame.width.round() as u32, frame.height.round() as u32);
            let mut buffer = vec![0_u32; (size.0 * size.1) as usize];
            keyboard.paint(&fonts, &Chrome::default(), &mut buffer, size);
            let at = |x: f32, y: f32| buffer[y as usize * size.0 as usize + x as usize];
            let (x, y) = cap_origin(1, &keyboard.rows[1], 0);
            assert_eq!(
                at(x + 24.0, y + 3.0),
                paint::pack(Chrome::default().selected_background_color)
            );
            let (x, y) = cap_origin(0, &keyboard.rows[0], 0);
            assert_eq!(
                at(x + 24.0, y + 3.0),
                paint::pack(Chrome::default().background_color)
            );
            if let Some(directory) = std::env::var_os("TAIGIKEYBOARD_PANEL_DUMP") {
                let mut image = format!("P6\n{} {}\n255\n", size.0, size.1).into_bytes();
                for pixel in &buffer {
                    image.extend_from_slice(&pixel.to_be_bytes()[1..]);
                }
                let name = format!("mini-keyboard-{}.ppm", mode.raw());
                std::fs::write(std::path::Path::new(&directory).join(name), image).expect("dump");
            }
        }
    }
}
