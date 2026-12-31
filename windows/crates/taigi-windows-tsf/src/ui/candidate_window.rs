//! The candidate window's content: the three layouts over the core models,
//! drawn with Direct2D. Owns no composition state — the presenter hands it
//! cells and asks it for absolute indices (the window is authoritative for
//! the selection, as macOS's `CandidatePresenter` protocol states).
//!
//! Rendering rules follow the Mac item view (`CandidateItemView.swift`):
//! index slot · candidate · annotation, inline on one baseline or stacked
//! and centred; the selected cell is painted with the accent and white
//! text; vertical rows are separated by a hairline and align their
//! annotation column; the horizontal window's paging edge is a separator
//! and two chevrons; a collapsed expandable row ends in a down chevron, a
//! collapsed vertical expandable column in a right one.
//! The unfold and fold play the core's `ModeTransition` as macOS plays its
//! own: the window eases to its new size while every cell, the chevron and
//! the keyed band move and fade along their tracks.

use super::render::{DWriteMeasurer, RenderFactory, Surface};
use super::theme::{SystemTheme, Theme};
use super::window::{monitor_at, MonitorArea, WindowRef, BASE_DPI};
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::time::Instant;
use taigi_desktop_core::candidates::{
    ease_in_out, panel_frame, CandidateCellArrangement, CandidateIndexLabel, CandidateMetrics,
    CellLayer, CollapsedLayout, ExpandableAxis, ExpandableDisplayMode, ExpandableGeometryInput,
    ExpandableListModel, ExpandableModeChange, HorizontalListModel, HorizontalPageLayout,
    ModeTransition, Point, Rect, ScrollerStyle, Size, VerticalLayoutInput, VerticalListModel,
    MAX_DISPLAY_CANDIDATES,
};
use taigi_desktop_core::composing::CandidateCellContent;
use taigi_desktop_core::keys::{CandidateNavigation, CandidateSlotKeySet};
use taigi_desktop_core::settings::{
    keys, stored_font_selection, AppearanceMode, CandidateFontSelection, CandidateLayout,
    CandidateSizeChoice, SettingsDocument, StoredFontSelection,
};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{
    ID2D1HwndRenderTarget, ID2D1Layer, ID2D1SolidColorBrush, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows_numerics::{Matrix3x2, Vector2};

/// How much of its screen a stretched window leaves unspent
/// (`CandidateBasePanel.screenEdgeMargin`).
const SCREEN_EDGE_MARGIN: f32 = 12.0;

/// A screen `width` (DIPs) less the edge margin on both sides — the width
/// budget and the placement area both read it, so a budgeted window fits.
fn usable_width(width: f32) -> f32 {
    (width - 2.0 * SCREEN_EDGE_MARGIN).max(0.0)
}

/// The work area (DIPs) inset by the edge margin left and right, so a
/// window by the screen edge keeps it (WIN7); top and bottom stay whole —
/// the flip below / above the caret line decides there.
fn placement_area(work_area: Rect) -> Rect {
    Rect::new(
        work_area.x + SCREEN_EDGE_MARGIN,
        work_area.y,
        usable_width(work_area.width),
        work_area.height,
    )
}

/// The width budget before any caret has named a screen.
const FALLBACK_MAXIMUM_WINDOW_WIDTH: f32 = 640.0;
/// Our drawn scroller (overlay style): its width and the gap to the text.
const SCROLLER_WIDTH: f32 = 12.0;
/// `ControlCornerRadius`: what Windows 11 rounds a list's selection to.
/// The Mac's own value here was 6 (`CandidateMetrics.sequoiaCornerRadius`).
const CORNER_RADIUS: f32 = 4.0;
/// `OverlayCornerRadius`: what Windows 11 rounds a flyout to, and what
/// `DWMWCP_ROUND` already clips this window to — the stroke follows that
/// curve so the two do not fight at the corners.
const OVERLAY_CORNER_RADIUS: f32 = 8.0;
/// The hairline Windows 11 draws around a flyout. One DIP, so the stroke's
/// centre line is inset half of it — a stroke laid on the surface edge puts
/// half of itself outside and is clipped to a half-width, uneven line.
const BORDER_THICKNESS: f32 = 1.0;
/// The hairline separating a symbol column (page arrows, chevron) from the
/// candidates, and the first term of that column's width.
const SEPARATOR_WIDTH: f32 = 1.0;
/// Page-arrow / chevron geometry at 16 pt (`CandidatePageArrowView`,
/// `CandidateChevronView`), scaled through `scaled_symbol_metric`.
const ARROW_SPACING: f32 = 4.0;
const ARROW_IMAGE_WIDTH: f32 = 16.0;
const ARROW_PADDING: f32 = 7.0;
const CHEVRON_SPACING: f32 = 5.0;
const CHEVRON_PADDING: f32 = 6.0;
/// Half the width of one drawn chevron: the paging pair is the smaller of
/// the two, the collapsed expandable row's single chevron the larger.
const ARROW_HALF_SIZE: f32 = 4.0;
const CHEVRON_HALF_SIZE: f32 = 5.5;
/// Where the paging pair sits relative to the column's centre line — they
/// straddle it rather than share it.
const ARROW_UP_OFFSET_Y: f32 = -3.0;
const ARROW_DOWN_OFFSET_Y: f32 = 4.0;
/// The two strokes a chevron is drawn from.
const CHEVRON_STROKE_WIDTH: f32 = 1.5;

/// Where a chevron's tip points: the page arrows up / down, the expand
/// chevron the way its list unfolds (down under a row, right of a column).
#[derive(Clone, Copy)]
enum ChevronPointing {
    Up,
    Down,
    Right,
}
/// The scroller thumb: how far it is inset from each side of its lane, and
/// the radius its ends are rounded to.
const SCROLLER_THUMB_INSET: f32 = 3.0;
const SCROLLER_THUMB_RADIUS: f32 = 3.0;
/// The unfold's timer.
const UNFOLD_TIMER_ID: usize = 1;
const UNFOLD_FRAME_MILLISECONDS: u32 = 16;
/// Wheel scrolling: rows per notch.
const ROWS_PER_WHEEL_NOTCH: f32 = 3.0;

/// The layout the window is showing, with its selection state.
enum LayoutModel {
    Horizontal(HorizontalListModel),
    Vertical(VerticalListModel),
    Expandable(ExpandableListModel),
}

/// The unfold / fold: the window's size ease and what plays inside it.
struct SizeTransition {
    started: Instant,
    from: Size,
    to: Size,
    /// The model's choreography for the change (`None` only if the model
    /// reported a change without one).
    plan: Option<ModeTransition>,
    /// The eased progress the last tick set — one clock for the size and
    /// what is drawn inside it, as the Mac's display link drives both.
    eased: f32,
}

/// What the presenter reads back after a change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowFrame {
    /// Screen pixels.
    pub frame: RECT,
}

/// Which text of a cell a cached layout is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CellPart {
    Index,
    Primary,
    Annotation,
}

/// A cached DirectWrite layout is exact for its text and its box, the list
/// generation being the cache's lifetime. `subject` names the text: the
/// candidate index for its own scripts, the key slot for an index label —
/// a candidate's label changes within one list (an unfold re-numbers the
/// grid row, a vertical list scrolls), the text a slot shows does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct LayoutKey {
    subject: usize,
    part: CellPart,
    width_centi: u32,
    height_centi: u32,
}

impl LayoutKey {
    fn of(subject: usize, part: CellPart, width: f32, height: f32) -> Self {
        Self {
            subject,
            part,
            width_centi: (width * 100.0).round() as u32,
            height_centi: (height * 100.0).round() as u32,
        }
    }
}

pub struct CandidateWindow {
    surface: Option<Surface>,
    /// What the surface was last sized / scaled to, so a paint only asks
    /// Direct2D to resize when something changed.
    surface_pixel_size: D2D_SIZE_U,
    surface_dpi: f32,
    /// The system's appearance answers, read once and dropped when Windows
    /// reports a change (`system_theme_changed`).
    system_theme: Option<SystemTheme>,
    appearance_mode: AppearanceMode,
    theme: Theme,
    metrics: Option<CandidateMetrics>,
    layout: Option<LayoutModel>,
    cells: Vec<CandidateCellContent>,
    /// Per-cell measurements taken once per list (a paint never measures).
    primary_widths: Vec<f32>,
    /// `None` for a cell with no annotation to draw.
    annotation_widths: Vec<Option<f32>>,
    /// DirectWrite layouts by cell and box, for this list; cleared with it.
    layouts: RefCell<HashMap<LayoutKey, IDWriteTextLayout>>,
    /// Declared after everything built from it, because that is the drop
    /// order: the surface and the layouts above are only valid while the
    /// factories this shares live, and this window can hold the last
    /// reference to them (`ui::render::RenderFactory`).
    factory: Rc<RenderFactory>,
    slot_key_set: CandidateSlotKeySet,
    /// Whether cell 0 — the §34 literal — takes no key, so the keys start on
    /// the cell after it. Set from the list each `show` / `update_cells`
    /// carries, like `slot_key_set`.
    lead_cell_is_unkeyed: bool,
    /// The caret the window was anchored to (screen pixels) and its
    /// monitor — pages that change the size re-place against the same caret.
    caret: RECT,
    monitor: Option<MonitorArea>,
    dpi: f32,
    /// The size the window is drawn at (DIPs), and the transition toward it.
    size: Size,
    transition: Option<SizeTransition>,
}

/// One candidate list as the window takes it: the cells in display order,
/// the keys that pick them, and whether the first cell is the §34 literal
/// that takes no key. Port of macOS `CandidateWindowContent`, and carried as
/// one value for the same reason: which keys are drawn and which cell they
/// start on are facts about THIS list, not about the window.
pub struct CandidateWindowContent {
    pub cells: Vec<CandidateCellContent>,
    pub slot_key_set: CandidateSlotKeySet,
    pub lead_cell_is_unkeyed: bool,
}

impl CandidateWindow {
    pub fn new(factory: Rc<RenderFactory>) -> Self {
        let system = SystemTheme::read();
        Self {
            factory,
            surface: None,
            surface_pixel_size: D2D_SIZE_U::default(),
            surface_dpi: BASE_DPI,
            theme: Theme::resolve(AppearanceMode::Auto, &system),
            system_theme: Some(system),
            appearance_mode: AppearanceMode::Auto,
            metrics: None,
            layout: None,
            cells: Vec::new(),
            primary_widths: Vec::new(),
            annotation_widths: Vec::new(),
            layouts: RefCell::new(HashMap::new()),
            slot_key_set: CandidateSlotKeySet::BareKeys,
            lead_cell_is_unkeyed: false,
            caret: RECT::default(),
            monitor: None,
            dpi: BASE_DPI,
            size: Size::default(),
            transition: None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// The caret the last shown list was anchored to.
    pub fn caret(&self) -> RECT {
        self.caret
    }

    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// The leading script of cell `index` — what a host drawing the list
    /// itself shows.
    pub fn cell_text(&self, index: usize) -> Option<&str> {
        self.cells.get(index).map(|cell| cell.text.as_str())
    }

    fn scale(&self) -> f32 {
        self.dpi / BASE_DPI
    }

    /// The width budget: the caret's screen less the margins, floored at
    /// one slot (`CandidateBasePanel.layout(_:forCaret:)`).
    fn maximum_window_width(&self, metrics: &CandidateMetrics) -> f32 {
        let screen = self
            .monitor
            .as_ref()
            .map(|monitor| {
                (monitor.work_area.right - monitor.work_area.left) as f32 / (monitor.dpi / BASE_DPI)
            })
            .unwrap_or(FALLBACK_MAXIMUM_WINDOW_WIDTH);
        metrics.base_width().max(usable_width(screen))
    }

    fn arrow_width(metrics: &CandidateMetrics) -> f32 {
        SEPARATOR_WIDTH
            + metrics.scaled_symbol_metric(ARROW_SPACING)
            + metrics.scaled_symbol_metric(ARROW_IMAGE_WIDTH)
            + metrics.scaled_symbol_metric(ARROW_PADDING)
    }

    fn chevron_width(metrics: &CandidateMetrics) -> f32 {
        SEPARATOR_WIDTH
            + metrics.scaled_symbol_metric(CHEVRON_SPACING)
            + metrics.scaled_symbol_metric(ARROW_IMAGE_WIDTH)
            + metrics.scaled_symbol_metric(CHEVRON_PADDING)
    }

    /// The centre line of a symbol column that starts at `column_x` and
    /// leads with `spacing` — the same separator + spacing + half-image the
    /// column's width above is built from, so the glyph cannot drift out of
    /// the space reserved for it.
    fn symbol_centre_x(metrics: &CandidateMetrics, column_x: f32, spacing: f32) -> f32 {
        column_x
            + SEPARATOR_WIDTH
            + metrics.scaled_symbol_metric(spacing)
            + metrics.scaled_symbol_metric(ARROW_IMAGE_WIDTH) / 2.0
    }

    /// The monitor a caret anchors its window to: the one holding the
    /// caret's top-left corner, or `None` when it is on no screen at all.
    fn monitor_for_caret(caret: RECT) -> Option<MonitorArea> {
        monitor_at(POINT {
            x: caret.left,
            y: caret.top,
        })
    }

    /// A fresh list under `settings`, anchored to `caret` (screen pixels).
    /// Selects the first candidate. Answers the frame to show at, or `None`
    /// when the caret is on no monitor.
    pub fn show(
        &mut self,
        content: CandidateWindowContent,
        caret: RECT,
        settings: &SettingsDocument,
    ) -> Option<WindowFrame> {
        let monitor = Self::monitor_for_caret(caret)?;
        self.dpi = monitor.dpi;
        self.monitor = Some(monitor);
        self.caret = caret;
        self.appearance_mode = settings.choice(&keys::APPEARANCE_MODE);
        let system = *self.system_theme.get_or_insert_with(SystemTheme::read);
        self.theme = Theme::resolve(self.appearance_mode, &system);
        self.slot_key_set = content.slot_key_set;
        self.lead_cell_is_unkeyed = content.lead_cell_is_unkeyed;
        self.replace_cells(content.cells);
        self.transition = None;
        let layout: CandidateLayout = settings.choice(&keys::CANDIDATE_LAYOUT);
        let metrics = self
            .resolve_metrics(settings, layout)
            .for_content(self.content_has_annotations());
        self.metrics = Some(metrics.clone());
        self.measure_cells(&metrics);
        self.layout = Some(self.build_layout(layout, &metrics));
        self.size = self.natural_size();
        Some(self.frame())
    }

    /// The metrics for `settings` under the live `slot_key_set`.
    fn resolve_metrics(
        &self,
        settings: &SettingsDocument,
        layout: CandidateLayout,
    ) -> CandidateMetrics {
        let measurer = DWriteMeasurer {
            factory: &self.factory,
        };
        CandidateMetrics::resolve(
            settings.choice::<CandidateSizeChoice>(&keys::CANDIDATE_SIZE),
            self.font_selection(settings),
            layout.cell_arrangement(),
            self.slot_key_set.has_shifted_labels(),
            &measurer,
        )
    }

    /// Which typeface this window draws in, resolved against the library.
    ///
    /// Asked per show, before anything is measured: the settings window may
    /// have added, replaced or deleted the selected file since the last one,
    /// and no host process is restarted for that. A custom selection whose
    /// file is gone — or was never a typeface — falls back to the bundled
    /// default, exactly as `SettingsDocument::choice` would have, and leaves
    /// the stored preference alone: the file may be back before the user next
    /// looks (`SettingsStore.candidateFontSelection`).
    fn font_selection(&self, settings: &SettingsDocument) -> CandidateFontSelection {
        match stored_font_selection(settings) {
            StoredFontSelection::BuiltIn(choice) => {
                // Let go of whatever custom or installed face this process had
                // resolved: it is not being drawn any more, and a host still
                // holding a custom face holds its FILE against the settings
                // window's delete.
                self.factory.forget_selected_fonts();
                CandidateFontSelection::BuiltIn(choice)
            }
            StoredFontSelection::Custom(file_name) => self
                .factory
                .custom_font_id(&file_name)
                .map_or(CandidateFontSelection::default(), |id| {
                    CandidateFontSelection::Custom(id)
                }),
            // An installed family the OS no longer has falls back the same
            // way a missing custom file does, preference kept. A weight the
            // family no longer has draws its default face, preference kept too.
            StoredFontSelection::Installed { family, face } => self
                .factory
                .installed_font_id(&family, &face)
                .map_or(CandidateFontSelection::default(), |id| {
                    CandidateFontSelection::Installed(id)
                }),
        }
    }

    /// One list for the popup AND the UI-less element: what the layout
    /// models can hold (`MAX_DISPLAY_CANDIDATES`) is what the host sees, so
    /// `GetCount` / `SetSelection` cannot name a cell no layout has.
    fn replace_cells(&mut self, mut cells: Vec<CandidateCellContent>) {
        cells.truncate(MAX_DISPLAY_CANDIDATES);
        self.cells = cells;
        self.layouts.borrow_mut().clear();
    }

    /// Whether any cell of the list carries an annotation — what decides a
    /// stacked cell's height (`CandidateMetrics::for_content`) and whether
    /// its paint centres one line or two.
    fn content_has_annotations(&self) -> bool {
        self.cells.iter().any(|cell| cell.annotation.is_some())
    }

    /// The per-cell text widths, measured once per list.
    fn measure_cells(&mut self, metrics: &CandidateMetrics) {
        let measurer = DWriteMeasurer {
            factory: &self.factory,
        };
        self.primary_widths = self
            .cells
            .iter()
            .map(|cell| metrics.measure_primary_width(&cell.text, &measurer))
            .collect();
        self.annotation_widths = self
            .cells
            .iter()
            .map(|cell| metrics.measure_annotation(cell.annotation.as_deref(), &measurer))
            .collect();
    }

    /// The frame the window currently occupies, or `None` with no list up.
    pub fn current_frame(&self) -> Option<WindowFrame> {
        self.layout.as_ref().map(|_| self.frame())
    }

    /// Windows reported a theme / accent change: the next paint reads the
    /// system again.
    pub fn system_theme_changed(&mut self) {
        let system = *self.system_theme.insert(SystemTheme::read());
        self.theme = Theme::resolve(self.appearance_mode, &system);
    }

    /// New cells in place (the Hanji/romanization flip, a display-mode change): re-packed
    /// and re-measured, the height reflowed for content that gained or lost
    /// its annotations, selection kept on its absolute index — or moved to
    /// `select`, the cell its word sits on in a list fetched again.
    pub fn update_cells(
        &mut self,
        content: CandidateWindowContent,
        settings: &SettingsDocument,
        select: Option<usize>,
    ) -> Option<WindowFrame> {
        if self.cells.is_empty() || content.cells.is_empty() {
            return None;
        }
        let kept = select.or(self.selected_index())?;
        let CandidateWindowContent {
            cells,
            slot_key_set,
            lead_cell_is_unkeyed,
        } = content;
        self.slot_key_set = slot_key_set;
        self.lead_cell_is_unkeyed = lead_cell_is_unkeyed;
        let expanded = matches!(&self.layout, Some(LayoutModel::Expandable(model)) if model.mode() == ExpandableDisplayMode::Expanded);
        self.replace_cells(cells);
        let layout: CandidateLayout = settings.choice(&keys::CANDIDATE_LAYOUT);
        // The key column's width is part of the metrics, so a set that draws
        // the other kind of label needs them resolved again.
        let shown = self.metrics.clone()?;
        let metrics = if shown.draws_shifted_slot_keys() == slot_key_set.has_shifted_labels() {
            shown
        } else {
            self.resolve_metrics(settings, layout)
        }
        .for_content(self.content_has_annotations());
        self.metrics = Some(metrics.clone());
        self.measure_cells(&metrics);
        let mut model = self.build_layout(layout, &metrics);
        match &mut model {
            LayoutModel::Horizontal(model) => model.select(kept.min(self.cells.len() - 1)),
            LayoutModel::Vertical(model) => model.select(kept.min(self.cells.len() - 1)),
            LayoutModel::Expandable(model) => {
                model.select(kept.min(self.cells.len() - 1));
                if expanded {
                    model.expand();
                }
            }
        }
        self.layout = Some(model);
        // A re-layout comes back in the same mode: nothing left to play.
        self.transition = None;
        self.size = self.natural_size();
        Some(self.frame())
    }

    /// Lays the list out from the widths `measure_cells` took — every
    /// keystroke's list is measured once, not once for the columns and again
    /// for the cells.
    fn build_layout(&self, layout: CandidateLayout, metrics: &CandidateMetrics) -> LayoutModel {
        // The vertical list sizes from the two columns apart, so it takes
        // the measurements themselves rather than these sums.
        let cell_widths = || -> Vec<f32> {
            self.primary_widths
                .iter()
                .zip(&self.annotation_widths)
                .map(|(&primary, &annotation)| metrics.cell_width(primary, annotation))
                .collect()
        };
        let maximum = self.maximum_window_width(metrics);
        // One cell per slot key: Type - with f leaves eight.
        let page_size = self.slot_key_set.page_size();
        match layout {
            CandidateLayout::Horizontal => {
                let arrow = Self::arrow_width(metrics);
                let pages = HorizontalPageLayout::pack_with_chrome(
                    &cell_widths(),
                    metrics.base_width(),
                    maximum,
                    arrow,
                    page_size,
                );
                LayoutModel::Horizontal(HorizontalListModel::new(
                    pages,
                    arrow,
                    metrics.item_height(),
                ))
            }
            CandidateLayout::Vertical => {
                LayoutModel::Vertical(VerticalListModel::new(VerticalLayoutInput {
                    metrics,
                    primary_widths: &self.primary_widths,
                    annotation_widths: &self.annotation_widths,
                    maximum_window_width: maximum,
                    scroller: ScrollerStyle::Overlay {
                        width: SCROLLER_WIDTH,
                    },
                    page_size,
                }))
            }
            CandidateLayout::Expandable | CandidateLayout::VerticalExpandable => {
                LayoutModel::Expandable(ExpandableListModel::new(
                    &cell_widths(),
                    ExpandableGeometryInput {
                        collapsed: if layout == CandidateLayout::VerticalExpandable {
                            CollapsedLayout::Column {
                                metrics,
                                primary_widths: &self.primary_widths,
                                annotation_widths: &self.annotation_widths,
                            }
                        } else {
                            CollapsedLayout::Row
                        },
                        base_width: metrics.base_width(),
                        maximum_window_width: maximum,
                        chrome_width: Self::chevron_width(metrics),
                        scroller_width: SCROLLER_WIDTH,
                        item_height: metrics.item_height(),
                        page_size,
                        row_columns: 0,
                    },
                ))
            }
        }
    }

    /// The window's size in DIPs for the layout's current state.
    fn natural_size(&self) -> Size {
        let Some(metrics) = &self.metrics else {
            return Size::default();
        };
        match &self.layout {
            None => Size::default(),
            Some(LayoutModel::Horizontal(model)) => Size {
                width: model.window_width(),
                height: metrics.item_height(),
            },
            Some(LayoutModel::Vertical(model)) => Size {
                width: model.geometry().window_width,
                height: model.geometry().window_height,
            },
            Some(LayoutModel::Expandable(model)) => match model.mode() {
                ExpandableDisplayMode::Collapsed => Size {
                    width: model.collapsed_window_width(),
                    height: model.collapsed_window_height(),
                },
                ExpandableDisplayMode::Expanded => {
                    let geometry = model.expanded_geometry();
                    Size {
                        width: geometry.window_width,
                        height: geometry.window_height,
                    }
                }
            },
        }
    }

    /// The screen frame (pixels) for the current size against the anchor.
    fn frame(&self) -> WindowFrame {
        let scale = self.scale();
        let work = self
            .monitor
            .as_ref()
            .map(|monitor| monitor.work_area)
            .unwrap_or_default();
        let to_dip = |value: i32| value as f32 / scale;
        let visible = Rect::new(
            to_dip(work.left),
            to_dip(work.top),
            to_dip(work.right - work.left),
            to_dip(work.bottom - work.top),
        );
        let caret = Rect::new(
            to_dip(self.caret.left),
            to_dip(self.caret.top),
            to_dip(self.caret.right - self.caret.left),
            to_dip(self.caret.bottom - self.caret.top),
        );
        let placed = panel_frame(caret, self.size, placement_area(visible));
        WindowFrame {
            frame: RECT {
                left: (placed.x * scale).round() as i32,
                top: (placed.y * scale).round() as i32,
                right: ((placed.x + placed.width) * scale).round() as i32,
                bottom: ((placed.y + placed.height) * scale).round() as i32,
            },
        }
    }

    pub fn clear(&mut self) {
        self.cells.clear();
        self.primary_widths.clear();
        self.annotation_widths.clear();
        self.layouts.borrow_mut().clear();
        self.layout = None;
        self.transition = None;
    }

    pub fn selected_index(&self) -> Option<usize> {
        if self.cells.is_empty() {
            return None;
        }
        Some(match self.layout.as_ref()? {
            LayoutModel::Horizontal(model) => model.selected_index(),
            LayoutModel::Vertical(model) => model.selected_index(),
            LayoutModel::Expandable(model) => model.selected_index(),
        })
    }

    pub fn candidate_index_for_slot(&self, slot: usize) -> Option<usize> {
        match self.layout.as_ref()? {
            LayoutModel::Horizontal(model) => model.candidate_index_for_slot(slot),
            LayoutModel::Vertical(model) => model.candidate_index_for_slot(slot),
            LayoutModel::Expandable(model) => model.candidate_index_for_slot(slot),
        }
    }

    /// The absolute index the `slot`-th KEY addresses — the shift past the
    /// unkeyed §34 literal, whose rule lives in
    /// `CandidateIndexLabel::candidate_index_for_key_slot` so the label column
    /// and the key handler read one seam.
    pub fn candidate_index_for_key_slot(&self, slot: usize) -> Option<usize> {
        CandidateIndexLabel::candidate_index_for_key_slot(slot, self.lead_cell_is_unkeyed, |slot| {
            self.candidate_index_for_slot(slot)
        })
    }

    /// Moves the selection; answers the frame when the window's size changed
    /// (a page turn, an unfold) so the presenter re-places it.
    pub fn navigate(&mut self, direction: CandidateNavigation) -> Option<WindowFrame> {
        // Keys wait out a mode change, as the Mac's `isAnimating` guard has them.
        if self.is_transitioning() {
            return None;
        }
        let before = self.size;
        let mut change = None;
        match self.layout.as_mut()? {
            LayoutModel::Horizontal(model) => {
                model.navigate(direction);
            }
            LayoutModel::Vertical(model) => model.navigate(direction),
            LayoutModel::Expandable(model) => change = model.navigate(direction),
        }
        self.after_change(before, change)
    }

    /// A click on `index` selects it (never commits).
    pub fn select(&mut self, index: usize) -> Option<WindowFrame> {
        if self.is_transitioning() {
            return None;
        }
        let before = self.size;
        let mut change = None;
        match self.layout.as_mut()? {
            LayoutModel::Horizontal(model) => model.select(index),
            LayoutModel::Vertical(model) => model.select(index),
            LayoutModel::Expandable(model) => change = model.select(index),
        }
        self.after_change(before, change)
    }

    fn after_change(
        &mut self,
        before: Size,
        change: Option<ExpandableModeChange>,
    ) -> Option<WindowFrame> {
        let target = self.natural_size();
        if change.is_some() {
            // The unfold / fold, over the Mac's duration and curve.
            let plan = match &self.layout {
                Some(LayoutModel::Expandable(model)) => model.mode_transition().cloned(),
                _ => None,
            };
            self.transition = Some(SizeTransition {
                started: Instant::now(),
                from: before,
                to: target,
                plan,
                eased: 0.0,
            });
            return Some(self.frame());
        }
        // A scroll mid-change moves the cells under the plan: land at once.
        if self.transition.take().is_some() || target != before {
            self.size = target;
            return Some(self.frame());
        }
        None
    }

    /// Advances the transition; `Some(frame)` while it runs, `None` when done.
    fn transition_step(&mut self) -> Option<WindowFrame> {
        let transition = self.transition.as_mut()?;
        let elapsed = transition.started.elapsed().as_secs_f32();
        let progress = (elapsed / ExpandableListModel::ANIMATION_DURATION_SECONDS).min(1.0);
        transition.eased = ease_in_out(progress);
        let (from, to, eased) = (transition.from, transition.to, transition.eased);
        self.size = Size {
            width: from.width + (to.width - from.width) * eased,
            height: from.height + (to.height - from.height) * eased,
        };
        if progress >= 1.0 {
            self.transition = None;
        }
        Some(self.frame())
    }

    pub fn is_transitioning(&self) -> bool {
        self.transition.is_some()
    }

    /// The running mode change's plan and the eased progress of its last tick.
    fn playing_transition(&self) -> Option<(&ModeTransition, f32)> {
        let transition = self.transition.as_ref()?;
        Some((transition.plan.as_ref()?, transition.eased))
    }

    // Drawing

    fn ensure_surface(&mut self, window: &WindowRef) -> bool {
        let scale = self.scale();
        let pixel_size = D2D_SIZE_U {
            width: (self.size.width * scale).ceil().max(1.0) as u32,
            height: (self.size.height * scale).ceil().max(1.0) as u32,
        };
        if let Some(surface) = &self.surface {
            let same_size = pixel_size.width == self.surface_pixel_size.width
                && pixel_size.height == self.surface_pixel_size.height;
            // SAFETY: a resize / DPI update on our own target, only when
            // the target really moved.
            let resized = same_size || unsafe { surface.target.Resize(&pixel_size) }.is_ok();
            if resized {
                if self.surface_dpi != self.dpi {
                    // SAFETY: as above.
                    unsafe { surface.target.SetDpi(self.dpi, self.dpi) };
                    self.surface_dpi = self.dpi;
                }
                self.surface_pixel_size = pixel_size;
                return true;
            }
            self.surface = None;
        }
        match Surface::create(&self.factory, window.hwnd(), pixel_size, self.dpi) {
            Ok(surface) => {
                self.surface = Some(surface);
                self.surface_pixel_size = pixel_size;
                self.surface_dpi = self.dpi;
                true
            }
            Err(error) => {
                log::error!("ui.surface_failed error={error}");
                false
            }
        }
    }

    /// The key slot that names `candidate_index` in the row (or column)
    /// the keys number now, if any.
    fn key_slot_of(&self, candidate_index: usize) -> Option<usize> {
        // Resolved once per lookup: the shift is a property of the row being
        // drawn, not of the slot scanned for it.
        let shift = CandidateIndexLabel::key_slot_shift(self.lead_cell_is_unkeyed, |slot| {
            self.candidate_index_for_slot(slot)
        });
        (0..self.slot_key_set.page_size())
            .find(|slot| self.candidate_index_for_slot(slot + shift) == Some(candidate_index))
    }

    /// The layout for `part` of `subject` (`LayoutKey`) in a `width` ×
    /// `height` box, built once per list and box (a page turn or an unfold
    /// changes the box; a repaint does not).
    fn cached_layout(
        &self,
        subject: usize,
        part: CellPart,
        text: &str,
        font: taigi_desktop_core::candidates::FontSpec,
        width: f32,
        height: f32,
    ) -> Option<IDWriteTextLayout> {
        let key = LayoutKey::of(subject, part, width, height);
        if let Some(layout) = self.layouts.borrow().get(&key) {
            return Some(layout.clone());
        }
        let built = match part {
            CellPart::Index => self.factory.layout_centered(text, font, width, height),
            CellPart::Primary | CellPart::Annotation => {
                self.factory.layout(text, font, width, height)
            }
        };
        let layout = built.ok()?;
        // A mode change sizes a moving cell anew every frame: those layouts
        // are drawn once, not kept until the next list.
        if !self.is_transitioning() {
            self.layouts.borrow_mut().insert(key, layout.clone());
        }
        Some(layout)
    }

    fn draw_all(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let Some(metrics) = &self.metrics else { return };
        let theme = self.theme;
        // SAFETY: drawing calls on our own target between Begin/EndDraw.
        unsafe {
            target.Clear(Some(&theme.background));
            if let Some(layout) = &self.layout {
                match layout {
                    LayoutModel::Horizontal(model) => {
                        self.draw_horizontal(target, brush, metrics, model)
                    }
                    LayoutModel::Vertical(model) => {
                        self.draw_vertical(target, brush, metrics, model)
                    }
                    LayoutModel::Expandable(model) => {
                        self.draw_expandable(target, brush, metrics, model)
                    }
                }
            }
            // Last, over the content's edge: a cell that reaches the surface
            // edge must not paint the hairline away.
            self.draw_border(target, brush);
        }
    }

    /// The flyout hairline around the whole surface.
    ///
    /// Measured from the TARGET, not from `self.size`: the surface is
    /// `ceil(size * scale)` pixels, so at a fractional scale it is up to one
    /// pixel wider than the logical size — a hairline drawn to `self.size`
    /// would float that far inside the right and bottom edges.
    unsafe fn draw_border(&self, target: &ID2D1HwndRenderTarget, brush: &ID2D1SolidColorBrush) {
        let inset = BORDER_THICKNESS / 2.0;
        let surface = target.GetSize();
        brush.SetColor(&self.theme.border);
        let rounded = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: inset,
                top: inset,
                right: surface.width - inset,
                bottom: surface.height - inset,
            },
            radiusX: OVERLAY_CORNER_RADIUS - inset,
            radiusY: OVERLAY_CORNER_RADIUS - inset,
        };
        target.DrawRoundedRectangle(&rounded, brush, BORDER_THICKNESS, None);
    }

    unsafe fn draw_horizontal(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        metrics: &CandidateMetrics,
        model: &HorizontalListModel,
    ) {
        for (index, rect) in model.page_cell_rects() {
            self.draw_cell(
                target,
                brush,
                metrics,
                index,
                rect,
                None,
                model.selected_index() == index,
            );
        }
        if let Some(arrow) = model.arrow_rect() {
            let (can_up, can_down) = model.page_arrows();
            self.draw_page_arrows(target, brush, metrics, arrow, can_up, can_down);
        }
    }

    unsafe fn draw_vertical(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        metrics: &CandidateMetrics,
        model: &VerticalListModel,
    ) {
        let geometry = model.geometry();
        let clip = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: geometry.window_width,
            bottom: geometry.window_height,
        };
        target.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let offset = model.scroll_y();
        for row in 0..model.count() {
            let rect = model.row_rect(row);
            let on_screen = Rect::new(rect.x, rect.y - offset, rect.width, rect.height);
            if on_screen.bottom() < 0.0 || on_screen.y > geometry.window_height {
                continue;
            }
            self.draw_cell(
                target,
                brush,
                metrics,
                row,
                on_screen,
                Some((geometry.primary_column_width, geometry.item_trailing)),
                model.selected_index() == row,
            );
            if row + 1 < model.count() {
                let y = on_screen.bottom();
                self.fill(
                    target,
                    brush,
                    Rect::new(
                        0.0,
                        y,
                        geometry.item_width,
                        VerticalListModel::SEPARATOR_HEIGHT,
                    ),
                    self.theme.separator,
                );
            }
        }
        if model.has_overflow() {
            self.draw_scroller(
                target,
                brush,
                geometry.window_width,
                geometry.window_height,
                model.container_height(),
                offset,
            );
        }
        target.PopAxisAlignedClip();
    }

    unsafe fn draw_expandable(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        metrics: &CandidateMetrics,
        model: &ExpandableListModel,
    ) {
        if let Some((plan, eased)) = self.playing_transition() {
            self.draw_mode_transition(target, brush, metrics, model, plan, eased);
            return;
        }
        match model.mode() {
            ExpandableDisplayMode::Collapsed => {
                // A column aligns its annotations like the vertical list.
                let column = aligned_column(model, ExpandableDisplayMode::Collapsed, metrics);
                for cell in model.collapsed_cells() {
                    self.draw_cell(
                        target,
                        brush,
                        metrics,
                        cell.candidate_index,
                        cell.rect,
                        column,
                        model.selected_index() == cell.candidate_index,
                    );
                }
                self.draw_expandable_separators(target, brush, model, 0.0);
                if model.has_overflow() {
                    self.draw_chevron(
                        target,
                        brush,
                        metrics,
                        model.chevron_rect(),
                        model.axis().unfold_direction(),
                    );
                }
            }
            ExpandableDisplayMode::Expanded => {
                let geometry = model.expanded_geometry();
                let clip = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: geometry.window_width,
                    bottom: geometry.window_height,
                };
                target.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                let offset = model.scroll_y();
                // An unfolded column aligns its annotations like the collapsed one.
                let column = aligned_column(model, ExpandableDisplayMode::Expanded, metrics);
                if let Some(row) = model.keyed_band_rect() {
                    // The row (or column) the slot keys address, tinted so its
                    // numbers read as a group.
                    self.fill(
                        target,
                        brush,
                        Rect::new(row.x, row.y - offset, row.width, row.height),
                        self.theme.separator,
                    );
                }
                for cell in model.grid().rows.iter().flatten() {
                    let Some(rect) = model.grid_cell_rect(cell.candidate_index) else {
                        continue;
                    };
                    let on_screen = Rect::new(rect.x, rect.y - offset, rect.width, rect.height);
                    if on_screen.bottom() < 0.0 || on_screen.y > geometry.window_height {
                        continue;
                    }
                    self.draw_cell(
                        target,
                        brush,
                        metrics,
                        cell.candidate_index,
                        on_screen,
                        column,
                        model.selected_index() == cell.candidate_index,
                    );
                }
                self.draw_expandable_separators(target, brush, model, offset);
                // The chevron shows while another page follows; its column
                // stays reserved on the last page.
                if let Some(chevron) = model
                    .has_next_page()
                    .then(|| model.expanded_chevron_rect())
                    .flatten()
                {
                    self.draw_chevron(
                        target,
                        brush,
                        metrics,
                        chevron,
                        model.axis().unfold_direction(),
                    );
                }
                if geometry.needs_scrolling {
                    self.draw_scroller(
                        target,
                        brush,
                        geometry.window_width,
                        geometry.window_height,
                        geometry.container_height,
                        offset,
                    );
                }
                target.PopAxisAlignedClip();
            }
        }
    }

    /// The hairlines of the mode the model is in: under each collapsed
    /// column row but the last (a row has none), or under each grid row but
    /// the last, scrolled by `offset`.
    unsafe fn draw_expandable_separators(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        model: &ExpandableListModel,
        offset: f32,
    ) {
        let height = ExpandableListModel::SEPARATOR_HEIGHT;
        match model.mode() {
            ExpandableDisplayMode::Collapsed if model.axis() == ExpandableAxis::Column => {
                let cells = model.collapsed_cells();
                for cell in &cells[..cells.len().saturating_sub(1)] {
                    let rect = Rect::new(0.0, cell.rect.bottom(), cell.rect.width, height);
                    self.fill(target, brush, rect, self.theme.separator);
                }
            }
            ExpandableDisplayMode::Collapsed => {}
            ExpandableDisplayMode::Expanded => {
                for row in 1..model.grid().rows.len() {
                    let y = row as f32 * model.row_height() - height - offset;
                    let rect = Rect::new(0.0, y, model.grid_width(), height);
                    self.fill(target, brush, rect, self.theme.separator);
                }
            }
        }
    }

    /// One frame of a mode change at `eased` progress, as macOS draws it:
    /// the band fading, the landing mode's hairlines, every cell track at
    /// its frame and opacity, the chevron with them — all in the window's
    /// current, easing size. Tracks are content coordinates, scrolled alike.
    unsafe fn draw_mode_transition(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        metrics: &CandidateMetrics,
        model: &ExpandableListModel,
        plan: &ModeTransition,
        eased: f32,
    ) {
        let clip = d2d_rect(Rect::new(0.0, 0.0, self.size.width, self.size.height));
        target.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        let offset = model.scroll_y();
        let scrolled = |rect: Rect| Rect::new(rect.x, rect.y - offset, rect.width, rect.height);
        // One layer, pushed once per translucent drawing.
        let layer = target.CreateLayer(None).ok();
        if let Some(band) = plan.band {
            self.with_opacity(target, layer.as_ref(), plan.band_alpha(eased), || {
                self.fill(target, brush, scrolled(band), self.theme.separator);
            });
        }
        self.draw_expandable_separators(target, brush, model, offset);
        for cell in &plan.cells {
            let (rect, alpha) = cell.track.at(eased);
            let mode = match cell.layer {
                CellLayer::Collapsed => ExpandableDisplayMode::Collapsed,
                CellLayer::Expanded => ExpandableDisplayMode::Expanded,
                CellLayer::Shared => model.mode(),
            };
            let column = aligned_column(model, mode, metrics);
            self.with_opacity(target, layer.as_ref(), alpha, || {
                self.draw_cell(
                    target,
                    brush,
                    metrics,
                    cell.candidate_index,
                    scrolled(rect),
                    column,
                    model.selected_index() == cell.candidate_index,
                );
            });
        }
        let (chevron, alpha) = plan.chevron.at(eased);
        self.with_opacity(target, layer.as_ref(), alpha, || {
            self.draw_chevron(
                target,
                brush,
                metrics,
                scrolled(chevron),
                model.axis().unfold_direction(),
            );
        });
        target.PopAxisAlignedClip();
    }

    /// Runs `draw` at `opacity`: skipped when transparent, straight when
    /// opaque (or with no layer), else inside `layer` — which fades colour
    /// font glyphs too, as a brush's own opacity would not.
    unsafe fn with_opacity(
        &self,
        target: &ID2D1HwndRenderTarget,
        layer: Option<&ID2D1Layer>,
        opacity: f32,
        draw: impl FnOnce(),
    ) {
        if opacity <= 0.0 {
            return;
        }
        let Some(layer) = layer.filter(|_| opacity < 1.0) else {
            draw();
            return;
        };
        let parameters = D2D1_LAYER_PARAMETERS {
            contentBounds: D2D_RECT_F {
                left: f32::MIN,
                top: f32::MIN,
                right: f32::MAX,
                bottom: f32::MAX,
            },
            geometricMask: ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS_NONE,
        };
        target.PushLayer(&parameters, layer);
        draw();
        target.PopLayer();
    }

    unsafe fn fill(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        rect: Rect,
        color: D2D1_COLOR_F,
    ) {
        brush.SetColor(&color);
        target.FillRectangle(&d2d_rect(rect), brush);
    }

    /// The one text-drawing sequence every cell part goes through: the
    /// layout for `text` in `area` (from the cache, built on a miss), the
    /// brush recoloured, one `DrawTextLayout` with colour fonts enabled.
    /// A layout the factory could not build draws nothing.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_text(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        subject: usize,
        part: CellPart,
        text: &str,
        font: taigi_desktop_core::candidates::FontSpec,
        area: Rect,
        color: D2D1_COLOR_F,
    ) {
        let Some(layout) = self.cached_layout(subject, part, text, font, area.width, area.height)
        else {
            return;
        };
        brush.SetColor(&color);
        target.DrawTextLayout(
            Vector2 {
                X: area.x,
                Y: area.y,
            },
            &layout,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
    }

    /// One cell: highlight, index label, candidate, annotation.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_cell(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        metrics: &CandidateMetrics,
        index: usize,
        rect: Rect,
        column: Option<(f32, f32)>,
        is_selected: bool,
    ) {
        let Some(cell) = self.cells.get(index) else {
            return;
        };
        let theme = self.theme;
        let is_literal = self.lead_cell_is_unkeyed && index == 0;
        if is_selected {
            brush.SetColor(&theme.highlight);
            let rounded = D2D1_ROUNDED_RECT {
                rect: d2d_rect(rect),
                radiusX: CandidateMetrics::corner_radius(CORNER_RADIUS, rect.width, rect.height),
                radiusY: CandidateMetrics::corner_radius(CORNER_RADIUS, rect.width, rect.height),
            };
            target.FillRoundedRectangle(&rounded, brush);
        }
        let (text_color, secondary) = if is_selected {
            (theme.highlighted_text, theme.highlighted_text)
        } else {
            (theme.text, theme.secondary_text)
        };
        let padding = metrics.horizontal_padding();
        if let Some(slot) = self.key_slot_of(index) {
            let label = CandidateIndexLabel::text_for_slot(slot, self.slot_key_set);
            if !label.is_empty() {
                // Cached by slot: the cell keeps its index, its label does not.
                self.draw_text(
                    target,
                    brush,
                    slot,
                    CellPart::Index,
                    &label,
                    metrics.index_font(),
                    Rect::new(rect.x + padding, rect.y, metrics.index_width(), rect.height),
                    secondary,
                );
            }
        }
        // The text area starts after the key column — a row's candidates line
        // up with each other — except a STACKED literal cell, which names no
        // key and centres across the WHOLE cell, the cell its fill covers
        // (USER 2026-09-09). The inline arrangement keeps the column: the
        // vertical list aligns every row's text on one x, literal or not.
        // The literal cell draws no fill of its own — a tint was tried on
        // 2026-09-09 and taken back out the same day (USER: "the background-tint highlight
        // does not work; restore the first slot's background").
        let centres_across_cell = is_literal
            && matches!(
                metrics.cell_arrangement(),
                CandidateCellArrangement::Stacked
            );
        let text_x = rect.x
            + padding
            + if centres_across_cell {
                0.0
            } else {
                metrics.index_column_width()
            };
        let trailing = column.map_or(padding, |(_, trailing)| trailing);
        let available = (rect.right() - trailing - text_x).max(metrics.candidate_font_size());
        match metrics.cell_arrangement() {
            CandidateCellArrangement::Inline => {
                let primary_width = match column {
                    Some((primary_column, _)) => primary_column
                        .max(metrics.candidate_font_size())
                        .min(available),
                    None => self.primary_widths[index].min(available),
                };
                self.draw_text(
                    target,
                    brush,
                    index,
                    CellPart::Primary,
                    &cell.text,
                    metrics.candidate_font(),
                    Rect::new(text_x, rect.y, primary_width, rect.height),
                    text_color,
                );
                if let Some(annotation) = &cell.annotation {
                    let annotation_x = text_x + primary_width + metrics.candidate_annotation_gap();
                    let annotation_width = (rect.right() - trailing - annotation_x).max(0.0);
                    if annotation_width > 0.0 {
                        self.draw_text(
                            target,
                            brush,
                            index,
                            CellPart::Annotation,
                            annotation,
                            metrics.annotation_font(),
                            Rect::new(annotation_x, rect.y, annotation_width, rect.height),
                            secondary,
                        );
                    }
                }
            }
            CandidateCellArrangement::Stacked => {
                // Measured at resolve; always present when the arrangement
                // stacks.
                let (line1, line2) = metrics.stacked_line_heights().unwrap_or_default();
                // The block is the CELL's: a cell carrying both scripts is two
                // lines and a gap, and one carrying a single script is one
                // line — centred in the cell rather than parked on the upper
                // line of a pair it has no second half for (USER 2026-09-09,
                // for the §34 literal cell under Hanji–Romanization Pairing). The cell's height
                // still comes from the content (`CandidateMetrics::
                // for_content`), so the row lines up either way.
                let block = if cell.annotation.is_some() {
                    line1 + metrics.stacked_line_gap() + line2
                } else {
                    line1
                };
                let top = rect.y + (rect.height - block) / 2.0;
                let centre = text_x + available / 2.0;
                let primary_width = self.primary_widths[index].min(available);
                self.draw_text(
                    target,
                    brush,
                    index,
                    CellPart::Primary,
                    &cell.text,
                    metrics.candidate_font(),
                    Rect::new(centre - primary_width / 2.0, top, primary_width, line1),
                    text_color,
                );
                if let (Some(annotation), Some(measured)) =
                    (&cell.annotation, self.annotation_widths[index])
                {
                    let annotation_width = measured.min(available);
                    self.draw_text(
                        target,
                        brush,
                        index,
                        CellPart::Annotation,
                        annotation,
                        metrics.annotation_font(),
                        Rect::new(
                            centre - annotation_width / 2.0,
                            top + line1 + metrics.stacked_line_gap(),
                            annotation_width,
                            line2,
                        ),
                        secondary,
                    );
                }
            }
        }
    }

    /// A chevron drawn as two strokes, centred on `centre`, its tip toward
    /// `pointing`.
    unsafe fn stroke_chevron(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        centre: (f32, f32),
        half: f32,
        pointing: ChevronPointing,
        color: D2D1_COLOR_F,
    ) {
        brush.SetColor(&color);
        let (cx, cy) = centre;
        let point = |x: f32, y: f32| Vector2 { X: x, Y: y };
        let (start, tip, end) = match pointing {
            ChevronPointing::Up => (
                point(cx - half, cy + half / 2.0),
                point(cx, cy - half / 2.0),
                point(cx + half, cy + half / 2.0),
            ),
            ChevronPointing::Down => (
                point(cx - half, cy - half / 2.0),
                point(cx, cy + half / 2.0),
                point(cx + half, cy - half / 2.0),
            ),
            ChevronPointing::Right => (
                point(cx - half / 2.0, cy - half),
                point(cx + half / 2.0, cy),
                point(cx - half / 2.0, cy + half),
            ),
        };
        target.DrawLine(start, tip, brush, CHEVRON_STROKE_WIDTH, None);
        target.DrawLine(tip, end, brush, CHEVRON_STROKE_WIDTH, None);
    }

    unsafe fn draw_page_arrows(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        metrics: &CandidateMetrics,
        rect: Rect,
        can_up: bool,
        can_down: bool,
    ) {
        self.fill(
            target,
            brush,
            Rect::new(rect.x, rect.y, SEPARATOR_WIDTH, rect.height),
            self.theme.separator,
        );
        let half = metrics.scaled_symbol_metric(ARROW_HALF_SIZE);
        let cx = Self::symbol_centre_x(metrics, rect.x, ARROW_SPACING);
        let cy = rect.y + rect.height / 2.0;
        let color = |enabled: bool| {
            if enabled {
                self.theme.secondary_text
            } else {
                self.theme.tertiary_text
            }
        };
        self.stroke_chevron(
            target,
            brush,
            (cx, cy + metrics.scaled_symbol_metric(ARROW_UP_OFFSET_Y)),
            half,
            ChevronPointing::Up,
            color(can_up),
        );
        self.stroke_chevron(
            target,
            brush,
            (cx, cy + metrics.scaled_symbol_metric(ARROW_DOWN_OFFSET_Y)),
            half,
            ChevronPointing::Down,
            color(can_down),
        );
    }

    unsafe fn draw_chevron(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        metrics: &CandidateMetrics,
        rect: Rect,
        unfold: CandidateNavigation,
    ) {
        self.fill(
            target,
            brush,
            Rect::new(rect.x, rect.y, SEPARATOR_WIDTH, rect.height),
            self.theme.separator,
        );
        let half = metrics.scaled_symbol_metric(CHEVRON_HALF_SIZE);
        let cx = Self::symbol_centre_x(metrics, rect.x, CHEVRON_SPACING);
        // A list unfolds only across itself: down under a row, right of a
        // column (`ExpandableAxis::unfold_direction`).
        let pointing = if unfold == CandidateNavigation::Right {
            ChevronPointing::Right
        } else {
            ChevronPointing::Down
        };
        self.stroke_chevron(
            target,
            brush,
            (cx, rect.y + rect.height / 2.0),
            half,
            pointing,
            self.theme.tertiary_text,
        );
    }

    /// An overlay scroller thumb at the right edge.
    unsafe fn draw_scroller(
        &self,
        target: &ID2D1HwndRenderTarget,
        brush: &ID2D1SolidColorBrush,
        width: f32,
        viewport: f32,
        content: f32,
        offset: f32,
    ) {
        if content <= viewport {
            return;
        }
        let track = viewport - 4.0;
        let thumb = (track * viewport / content).max(16.0);
        let y = 2.0 + (track - thumb) * (offset / (content - viewport)).clamp(0.0, 1.0);
        brush.SetColor(&self.theme.tertiary_text);
        let rounded = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: width - SCROLLER_WIDTH + SCROLLER_THUMB_INSET,
                top: y,
                right: width - SCROLLER_THUMB_INSET,
                bottom: y + thumb,
            },
            radiusX: SCROLLER_THUMB_RADIUS,
            radiusY: SCROLLER_THUMB_RADIUS,
        };
        target.FillRoundedRectangle(&rounded, brush);
    }

    // Mouse

    /// The candidate under `point` (DIPs), or a chrome hit.
    fn hit(&mut self, point: (f32, f32)) -> Option<WindowFrame> {
        if self.is_transitioning() {
            return None;
        }
        let p = Point {
            x: point.0,
            y: point.1,
        };
        let before = self.size;
        self.metrics.as_ref()?;
        let mut change = None;
        match self.layout.as_mut()? {
            LayoutModel::Horizontal(model) => {
                if let Some(arrow) = model.arrow_rect() {
                    if p.x >= arrow.x && p.x < arrow.right() {
                        let direction = if p.y < arrow.y + arrow.height / 2.0 {
                            CandidateNavigation::PageUp
                        } else {
                            CandidateNavigation::PageDown
                        };
                        model.navigate(direction);
                        return self.after_change(before, None);
                    }
                }
                if let Some(index) = model.hit_test(p) {
                    model.select(index);
                }
            }
            LayoutModel::Vertical(model) => {
                if let Some(row) = model.hit_test(p) {
                    model.select(row);
                }
            }
            LayoutModel::Expandable(model) => {
                if model.mode() == ExpandableDisplayMode::Collapsed
                    && model.has_overflow()
                    && model.chevron_rect().contains(p)
                {
                    change = model.expand();
                    return self.after_change(before, change);
                }
                // An unfolded column's chevron turns to its next page.
                if model.mode() == ExpandableDisplayMode::Expanded
                    && model
                        .expanded_chevron_rect()
                        .is_some_and(|chevron| chevron.contains(p))
                {
                    change = model.navigate(CandidateNavigation::PageDown);
                    return self.after_change(before, change);
                }
                if let Some(index) = model.hit_test(p) {
                    change = model.select(index);
                }
            }
        }
        self.after_change(before, change)
    }

    /// A wheel scroll; answers the frame when it revealed a wider row and
    /// the vertical window grew for it.
    fn scroll(&mut self, notches: f32) -> Option<WindowFrame> {
        let metrics = self.metrics.as_ref()?;
        let step = -notches * metrics.item_height() * ROWS_PER_WHEEL_NOTCH;
        let before = self.size;
        match self.layout.as_mut()? {
            LayoutModel::Vertical(model) => model.on_viewport_scrolled(model.scroll_y() + step),
            LayoutModel::Expandable(model) => model.on_viewport_scrolled(model.scroll_y() + step),
            LayoutModel::Horizontal(_) => return None,
        }
        self.after_change(before, None)
    }
}

/// The candidate column `mode`'s cells align their annotations on, with the
/// trailing padding `draw_cell` takes; `None` for a row, whose cells keep
/// their scripts inline.
fn aligned_column(
    model: &ExpandableListModel,
    mode: ExpandableDisplayMode,
    metrics: &CandidateMetrics,
) -> Option<(f32, f32)> {
    match mode {
        ExpandableDisplayMode::Collapsed => model.collapsed_primary_column_width(),
        ExpandableDisplayMode::Expanded => model.expanded_primary_column_width(),
    }
    .map(|primary| (primary, metrics.horizontal_padding()))
}
fn d2d_rect(rect: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: rect.x,
        top: rect.y,
        right: rect.right(),
        bottom: rect.bottom(),
    }
}

/// The message handling the presenter delegates here (it is the popup's
/// `WindowHandler`).
impl CandidateWindow {
    pub fn paint(&mut self, window: &WindowRef) {
        if !self.ensure_surface(window) {
            return;
        }
        let Some(surface) = &self.surface else { return };
        let lost = surface
            .frame(|target, brush| self.draw_all(target, brush))
            .is_err();
        if lost {
            // Device loss: the surface is rebuilt on the next paint.
            self.surface = None;
            window.invalidate();
        }
    }

    pub fn click(&mut self, window: &WindowRef, point: (f32, f32)) {
        if let Some(frame) = self.hit(point) {
            window.show_at(frame.frame);
            if self.is_transitioning() {
                window.set_timer(UNFOLD_TIMER_ID, UNFOLD_FRAME_MILLISECONDS);
            }
        }
        window.invalidate();
    }

    pub fn wheel(&mut self, window: &WindowRef, delta: f32) {
        if let Some(frame) = self.scroll(delta) {
            window.show_at(frame.frame);
        }
        window.invalidate();
    }

    /// The window crossed to a monitor of another scale: re-anchored to
    /// the same caret against that monitor's work area. Only when the caret
    /// is on no monitor any more is the OS's suggested frame used.
    pub fn dpi_changed(&mut self, window: &WindowRef, dpi: f32, suggested: RECT) {
        self.dpi = dpi;
        self.surface = None;
        self.monitor = Self::monitor_for_caret(self.caret);
        if self.monitor.is_some() {
            window.show_at(self.frame().frame);
        } else if suggested.right > suggested.left {
            window.show_at(suggested);
        }
    }

    pub fn timer(&mut self, window: &WindowRef, id: usize) {
        if id != UNFOLD_TIMER_ID {
            return;
        }
        match self.transition_step() {
            Some(frame) => {
                window.show_at(frame.frame);
                if !self.is_transitioning() {
                    window.kill_timer(UNFOLD_TIMER_ID);
                }
            }
            None => window.kill_timer(UNFOLD_TIMER_ID),
        }
    }
}

/// What the presenter needs to start a transition's timer after a
/// navigation it drove itself.
pub const UNFOLD_TIMER: (usize, u32) = (UNFOLD_TIMER_ID, UNFOLD_FRAME_MILLISECONDS);

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(width: f32) -> Size {
        Size {
            width,
            height: 40.0,
        }
    }

    #[test]
    fn a_window_at_a_caret_by_the_right_edge_keeps_the_screen_edge_margin() {
        // trace: work area 0..1920 DIP, caret x 1900, panel 300 wide:
        // placement area 12..1908, so the window ends at 1908, starts at 1608.
        let work_area = Rect::new(0.0, 0.0, 1920.0, 1040.0);
        let caret = Rect::new(1900.0, 500.0, 1.0, 20.0);
        let placed = panel_frame(caret, panel(300.0), placement_area(work_area));
        assert_eq!((placed.x, placed.right()), (1608.0, 1908.0));
    }

    #[test]
    fn a_window_at_a_caret_by_the_left_edge_keeps_the_screen_edge_margin() {
        let work_area = Rect::new(-1600.0, 0.0, 1600.0, 900.0);
        let caret = Rect::new(-1598.0, 500.0, 1.0, 20.0);
        let placed = panel_frame(caret, panel(300.0), placement_area(work_area));
        assert_eq!(placed.x, -1600.0 + SCREEN_EDGE_MARGIN);
    }

    #[test]
    fn a_window_the_width_budget_allows_fits_the_placement_area() {
        let work_area = Rect::new(0.0, 0.0, 1280.0, 760.0);
        let budget = usable_width(work_area.width);
        let caret = Rect::new(600.0, 300.0, 1.0, 20.0);
        let placed = panel_frame(caret, panel(budget), placement_area(work_area));
        assert_eq!((placed.x, placed.width), (SCREEN_EDGE_MARGIN, budget));
    }
}
