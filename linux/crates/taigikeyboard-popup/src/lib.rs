//! What the candidate window is told, and how a page is laid out.
//! The process that draws it is this crate's binary; the shells only
//! write these commands. No windowing crate lives here, so the engine
//! can link it from a cross build.

#[cfg(feature = "text")]
mod face;
#[cfg(feature = "window")]
pub mod keyboard;
mod layout;
pub mod paint;
#[cfg(feature = "window")]
mod portal;
mod protocol;
mod system_color;
#[cfg(feature = "text")]
pub mod text;

pub use layout::{
    arrange, pads, px, row_chrome_width, row_widths, Arrangement, CellStyle, Fit, Glyph, Hit,
    Measure, Pads, Rect, Role, RowWidths, Target,
};
pub use paint::{
    capped_radius, fill_clipped, fill_round, highlight_radii, mix, pack, stroke_round,
};
#[cfg(feature = "window")]
pub use portal::watch_appearance;
pub use protocol::{
    Caret, Cell, Chrome, Command, Event, ExpandableView, KeyboardPanel, Notice, Show,
    SCREEN_MARGIN_PX,
};
pub use system_color::{paint_chrome, SystemAppearance};
