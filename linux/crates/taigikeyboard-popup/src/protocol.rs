//! One JSON object per line, both directions. The parent writes commands
//! on the child's stdin; the child writes events on stdout.

use serde::{Deserialize, Serialize};

/// Where the caret is, in screen pixels. An empty rect (`w` or `h` ≤ 0)
/// still places the window: the top-left of the screen plus a gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caret {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// One cell. `annotation` is the other script; absent for a one-script cell
/// (a literal, a symbol, a Telex-guide row).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub text: String,
    pub annotation: Option<String>,
}

/// Colors and typefaces for one page. Colors are `0xRRGGBB`. An empty
/// family is the system sans. Missing fields on the wire keep [`Default`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chrome {
    /// Window pad in px, before scale. Cell pad, gap, line gap and the
    /// stacked-script gap follow it.
    #[serde(default = "default_padding")]
    pub padding: u32,
    /// Corner radius in px, before scale. Zero is square.
    #[serde(default)]
    pub radius: u32,
    #[serde(default)]
    pub hanji_family: String,
    #[serde(default)]
    pub roman_family: String,
    #[serde(default = "default_text")]
    pub text_color: u32,
    #[serde(default = "default_selected_text")]
    pub selected_text_color: u32,
    #[serde(default = "default_background")]
    pub background_color: u32,
    #[serde(default = "default_selected_background")]
    pub selected_background_color: u32,
    /// How full the highlight is, 0–100. `0` is the cell. `100` meets the
    /// window's outer edge.
    #[serde(default)]
    pub highlight_fill: u32,
    /// The four colors above are the fallback. The window replaces them
    /// with the desktop's color scheme and accent when it can read them.
    /// A named theme or custom colors leave this false.
    #[serde(default)]
    pub follow_system: bool,
}

fn default_padding() -> u32 {
    4
}

fn default_text() -> u32 {
    0x1A_1A_1A
}

fn default_selected_text() -> u32 {
    0x00FF_FFFF
}

fn default_background() -> u32 {
    0x00F6_F5F4
}

fn default_selected_background() -> u32 {
    0x001A_5FB4
}

impl Default for Chrome {
    fn default() -> Self {
        Self {
            padding: default_padding(),
            radius: 8,
            hanji_family: String::new(),
            roman_family: String::new(),
            text_color: default_text(),
            selected_text_color: default_selected_text(),
            background_color: default_background(),
            selected_background_color: default_selected_background(),
            highlight_fill: 25,
            follow_system: false,
        }
    }
}

/// Extra geometry for horizontal / vertical expandable modes. The parent
/// still sends one `Show`; the window lays it out from these hints.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ExpandableView {
    /// Absolute candidate index per `Show::cells` entry — what clicks report.
    pub absolute_indices: Vec<u32>,
    /// `0` = collapsed, `1` = expanded.
    pub mode: u8,
    /// `0` = horizontal expandable, `1` = vertical expandable.
    pub axis: u8,
    /// Expanded grid: one column's width in px before scale.
    #[serde(default)]
    pub column_width: u32,
    /// Expanded grid: how many columns across.
    #[serde(default)]
    pub grid_columns: u32,
    /// Expanded viewport scroll offset in px before scale.
    #[serde(default)]
    pub scroll_y: u32,
    /// One entry per cell: which visual row it sits on.
    #[serde(default)]
    pub row_indexes: Vec<u32>,
    /// One entry per cell: the column it starts at.
    #[serde(default)]
    pub column_starts: Vec<u32>,
    /// One entry per cell: how many columns it spans.
    #[serde(default)]
    pub column_spans: Vec<u32>,
    /// How many rows the expanded window shows at once.
    #[serde(default)]
    pub visible_rows: u32,
    /// One grid row's pitch in the model's units, for turning `scroll_y`
    /// into a whole number of rows.
    #[serde(default)]
    pub row_height: u32,
}

/// One page, already sliced by the parent. `cursor` is the index on this
/// page, or absent when nothing is highlighted (the Telex guide).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Show {
    pub cells: Vec<Cell>,
    pub labels: Vec<String>,
    pub cursor: Option<u32>,
    pub vertical: bool,
    /// A page exists before this one.
    pub has_prev: bool,
    /// A page exists after this one.
    pub has_next: bool,
    /// Primary size in px, before the window's own scale. The leading line
    /// of a paired cell, and a one-script cell in the mode's leading script.
    /// The settings key is still `hanjiFontSize`.
    pub hanji_px: u32,
    /// Secondary size in px, before the window's own scale. The settings key
    /// is still `romanFontSize`.
    pub roman_px: u32,
    /// The leading script of a two-script cell is Hanji.
    pub hanji_leads: bool,
    /// Collapsed expandable row: pad the cells to this width (px, before
    /// scale) so the window does not jump list to list (PR #894).
    #[serde(default)]
    pub min_content_width: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expandable: Option<ExpandableView>,
    #[serde(flatten)]
    pub chrome: Chrome,
    #[serde(flatten)]
    pub caret: Caret,
}

/// The on-screen mini keyboard as the settings want it (desktop TPS roadmap
/// D6): its own window, up beside the candidate window or without it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyboardPanel {
    /// `InputMode`'s persisted spelling: which characters the caps carry.
    pub mode: String,
    /// `MiniKeyboardPlacement::shares`; absent until the user has moved it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<(f64, f64)>,
    /// `MiniKeyboardPlacement::scale`.
    pub scale: f64,
    pub chrome: Chrome,
}

/// What the parent asks. A `show` replaces the page and moves the window;
/// a `move` only moves it; `hide` takes it off screen. The `keyboard` commands
/// are the mini keyboard's window: up as it says, down, or a typed key's cap
/// lit for a moment.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "lowercase")]
pub enum Command {
    Show {
        #[serde(flatten)]
        body: Box<Show>,
    },
    Hide,
    Move {
        #[serde(flatten)]
        caret: Caret,
    },
    Keyboard {
        #[serde(flatten)]
        panel: KeyboardPanel,
    },
    HideKeyboard,
    FlashKeyboard {
        row: u32,
        cap: u32,
    },
}

/// What the window reports. A click selects and never commits; a page
/// turn is the panel's page up / page down. `press` is a click on a cap of the
/// mini keyboard, counted as the core's rows are; `placed` is where the user
/// dragged that window to, and how large.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Event {
    Click {
        position: u32,
    },
    Page {
        forward: bool,
    },
    Press {
        row: u32,
        cap: u32,
        is_top_half: bool,
    },
    Placed {
        x: f64,
        y: f64,
        scale: f64,
    },
}

/// What the window tells its parent about itself, on the same stdout as
/// [`Event`] but never handed to a shell: the width of the screen under the
/// caret, in px before scale, so the session packs a row no wider than it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Notice {
    Screen { width: u32 },
}

/// Room the window leaves at each screen edge, px before scale. The popup
/// places inside it; the session subtracts it when it packs a row.
pub const SCREEN_MARGIN_PX: f32 = 4.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_show_round_trips_as_one_line() {
        let command = Command::Show {
            body: Box::new(Show {
                cells: vec![Cell {
                    text: "好".into(),
                    annotation: Some("hó".into()),
                }],
                labels: vec!["1".into()],
                cursor: Some(0),
                vertical: false,
                has_prev: false,
                has_next: true,
                hanji_px: 18,
                roman_px: 14,
                hanji_leads: true,
                chrome: Chrome::default(),
                caret: Caret {
                    x: 10,
                    y: 20,
                    w: 4,
                    h: 16,
                },
                min_content_width: 0,
                expandable: None,
            }),
        };
        let line = serde_json::to_string(&command).expect("serialize");
        assert!(!line.contains('\n'));
        let back: Command = serde_json::from_str(&line).expect("parse");
        assert_eq!(back, command);
    }

    #[test]
    fn the_mini_keyboard_commands_round_trip() {
        for command in [
            Command::Keyboard {
                panel: KeyboardPanel {
                    mode: "poj".into(),
                    place: Some((0.25, 1.0)),
                    scale: 1.5,
                    chrome: Chrome::default(),
                },
            },
            Command::HideKeyboard,
            Command::FlashKeyboard { row: 1, cap: 9 },
        ] {
            let line = serde_json::to_string(&command).expect("serialize");
            let back: Command = serde_json::from_str(&line).expect("parse");
            assert_eq!(back, command, "{line}");
        }
    }

    #[test]
    fn a_screen_notice_is_not_an_event() {
        let line = serde_json::to_string(&Notice::Screen { width: 640 }).expect("serialize");
        assert_eq!(line, r#"{"event":"screen","width":640}"#);
        assert!(serde_json::from_str::<Event>(&line).is_err());
        assert!(serde_json::from_str::<Notice>(r#"{"event":"page","forward":true}"#).is_err());
    }
}
