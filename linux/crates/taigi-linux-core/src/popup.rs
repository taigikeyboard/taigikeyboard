//! The candidate window and the mini keyboard's, shared by both shells. This process does not draw:
//! it spawns `taigikeyboard-popup` and writes one JSON command per line.
//! Clicks come back on the child's stdout and wake the shell through a
//! pipe — Fcitx5 watches the read end, IBus blocks a thread on it.
//!
//! The window places itself on X11. A Wayland app's caret is relative to its
//! own window, so the candidate list goes to the framework there
//! (`draws_candidates`); the mini keyboard stays this window's.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command as Process, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;

use taigi_desktop_core::candidates::{ExpandableAxis, ExpandableDisplayMode};
use taigi_desktop_core::composing::CandidateCellContent;
use taigi_desktop_core::keys::TpsKeyCapIndex;
use taigi_desktop_core::session::{EngineState, LookupTableContent};
use taigi_desktop_core::settings::{keys, SettingsDocument};
use taigi_linux_platform::{paths::POPUP_BINARY_NAME, InstallLayout};
pub use taigikeyboard_popup::{Caret, Event};
use taigikeyboard_popup::{Cell, Chrome, Command, ExpandableView, KeyboardPanel, Notice, Show};

/// Primary and secondary sizes, typefaces and colors for one page. The
/// primary size is `hanji_px` (settings key `hanjiFontSize`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PopupStyle {
    pub hanji_px: u32,
    pub roman_px: u32,
    /// The leading script of a two-script cell is Hanji.
    pub hanji_leads: bool,
    pub chrome: Chrome,
}

impl PopupStyle {
    /// The shipped look, used when no settings document is open yet.
    pub fn standard() -> Self {
        Self {
            hanji_px: 16,
            roman_px: 16,
            hanji_leads: true,
            chrome: Chrome {
                follow_system: true,
                ..Chrome::default()
            },
        }
    }

    pub fn from_document(document: &SettingsDocument) -> Self {
        Self {
            hanji_px: clamp_px(
                document.i64(&keys::HANJI_FONT_SIZE),
                keys::CANDIDATE_FONT_PX_RANGE,
            ),
            roman_px: clamp_px(
                document.i64(&keys::ROMAN_FONT_SIZE),
                keys::CANDIDATE_FONT_PX_RANGE,
            ),
            hanji_leads: document.engine_settings().is_hanji_first,
            chrome: chrome_from(document),
        }
    }
}

pub(crate) fn chrome_from(document: &SettingsDocument) -> Chrome {
    let padding = clamp_px(
        document.i64(&keys::CANDIDATE_WINDOW_PADDING),
        keys::CANDIDATE_CHROME_PX_RANGE,
    );
    let radius = clamp_px(
        document.i64(&keys::CANDIDATE_CORNER_RADIUS),
        keys::CANDIDATE_CHROME_PX_RANGE,
    );
    let colors = keys::candidate_colors(document);
    // Default's four colors are what the window paints when the desktop
    // portal cannot be read. A named theme or custom colors are final.
    let follow_system = keys::shown_candidate_color_theme(document)
        == taigi_desktop_core::settings::CandidateColorTheme::Default;
    Chrome {
        padding,
        radius,
        hanji_family: document.string(&keys::HANJI_FONT_FAMILY),
        roman_family: document.string(&keys::ROMAN_FONT_FAMILY),
        text_color: colors.text,
        selected_text_color: colors.selected_text,
        background_color: colors.background,
        selected_background_color: colors.selected_background,
        follow_system,
        highlight_fill: clamp_px(
            document.i64(&keys::CANDIDATE_HIGHLIGHT_FILL),
            keys::CANDIDATE_HIGHLIGHT_FILL_RANGE,
        ),
    }
}

fn clamp_px(value: i64, range: std::ops::RangeInclusive<i64>) -> u32 {
    value.clamp(*range.start(), *range.end()) as u32
}

/// Shows `content`'s current page. An empty list hides the window.
/// Whether this window draws the candidate list, or the framework does
/// (Fcitx5 classic UI, the IBus panel). The window is an X11 window placed at
/// the caret's screen position. A caret relative to the app's own window (a
/// Wayland app; Fcitx5 `CapabilityFlag::RelativeRect`) has no screen position
/// to place it at — the framework's list is the one the compositor can put
/// on the caret. `systemCandidateWindow` hands the list over always.
pub fn draws_candidates(document: &SettingsDocument, caret_is_relative: bool) -> bool {
    !caret_is_relative && !document.bool(&keys::IS_SYSTEM_CANDIDATE_WINDOW_ENABLED)
}

pub fn present(content: &LookupTableContent, state: &EngineState, style: PopupStyle, caret: Caret) {
    let Some(client) = client() else {
        return;
    };
    let Some(command) = show_command(content, state, style, caret) else {
        hide();
        return;
    };
    client.note_caret(caret);
    if client.send(&command) {
        client.shown.store(true, Ordering::Relaxed);
    }
}

pub fn hide() {
    let Some(client) = client() else {
        return;
    };
    client.shown.store(false, Ordering::Relaxed);
    let _ = client.send(&Command::Hide);
}

/// The caret moved: a candidate window that is up goes to it, and the mini
/// keyboard to its screen. Kept while neither is up, for the keyboard to come up
/// on the right screen; the candidate list brings its own caret.
pub fn move_to(caret: Caret) {
    let Some(client) = client() else {
        return;
    };
    if client.note_caret(caret) == Some(caret) {
        return;
    }
    let has_keyboard = client
        .keyboard
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some();
    if client.shown.load(Ordering::Relaxed) || has_keyboard {
        let _ = client.send(&Command::Move { caret });
    }
}

/// [`move_to`] for a caret read off the field rather than reported by it: all
/// zero is a field that has not reported one yet.
pub fn caret_at(caret: Caret) {
    if (caret.x, caret.y, caret.w, caret.h) != (0, 0, 0, 0) {
        move_to(caret);
    }
}

/// Puts the mini keyboard up as `panel` says, or takes it down. Kept, so a
/// popup process started again shows it again.
pub(crate) fn show_keyboard(panel: Option<KeyboardPanel>) {
    let Some(client) = client() else {
        return;
    };
    let command = match panel.clone() {
        Some(panel) => Command::Keyboard { panel },
        None => Command::HideKeyboard,
    };
    let is_coming_up = panel.is_some();
    let was_up = std::mem::replace(
        &mut *client
            .keyboard
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
        panel,
    )
    .is_some();
    // The window heard no caret while nothing was up.
    if is_coming_up && !was_up {
        if let Some(caret) = client.last_caret() {
            let _ = client.send(&Command::Move { caret });
        }
    }
    let _ = client.send(&command);
}

/// Lights the cap of a key the engine took.
pub(crate) fn flash_keyboard(cap: TpsKeyCapIndex) {
    if let Some(client) = client() {
        let _ = client.send(&Command::FlashKeyboard {
            row: cap.row as u32,
            cap: cap.cap as u32,
        });
    }
}

/// Starts the window before the first list, so its screen report
/// ([`Notice::Screen`]) reaches the session in time to pack that list. The
/// IBus shell calls it where it starts watching the window; Fcitx5 starts it
/// through [`notify_fd`].
pub fn start() {
    if let Some(client) = client() {
        client.ensure();
    }
}

/// The read end Fcitx5 watches. Valid for the life of the process; the
/// caller does not close it. Made non-blocking, so [`poll_one`] never waits.
/// Starts the window too ([`start`]).
pub fn notify_fd() -> i32 {
    let Some(client) = client() else {
        return -1;
    };
    client.ensure();
    let reader = client
        .reader
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if set_nonblocking(&reader).is_err() {
        return -1;
    }
    use std::os::unix::io::AsRawFd;
    reader.as_raw_fd()
}

/// One queued event, or nothing. Reads the notify pipe when the queue is
/// empty so a level-triggered watcher does not spin.
pub fn poll_one() -> Option<Event> {
    let client = client()?;
    if let Some(event) = pop(client) {
        return Some(event);
    }
    read_available(client);
    pop(client)
}

/// Blocks until the window reports something. An empty vec is a leftover
/// wake; the caller waits again.
pub fn wait() -> Vec<Event> {
    let Some(client) = client() else {
        return Vec::new();
    };
    {
        let mut reader = client
            .reader
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut byte = [0_u8; 1];
        if reader.read(&mut byte).is_err() {
            return Vec::new();
        }
    }
    let mut events = client
        .events
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    events.drain(..).collect()
}

/// The command for what is on screen. `None` when there is nothing to show.
pub fn show_command(
    content: &LookupTableContent,
    state: &EngineState,
    style: PopupStyle,
    caret: Caret,
) -> Option<Command> {
    if content.cells.is_empty() {
        return None;
    }
    let expandable = state
        .symbol_picker
        .as_ref()
        .and_then(|picker| picker.selection.expandable())
        .or_else(|| state.selection.expandable());
    if let Some(model) = expandable {
        return Some(Command::Show {
            body: Box::new(build_expandable_show(content, model, style, caret)),
        });
    }
    // The list in view: the symbol picker's while it is up, which the core
    // pages by width too (`session/table.rs` `apply_horizontal_pages`).
    let selection = state
        .symbol_picker
        .as_ref()
        .map_or(&state.selection, |picker| &picker.selection);
    let bounds = selection.page_bounds();
    let mut command = page_command(content, style, caret, bounds)?;
    if let Command::Show { body } = &mut command {
        if !body.vertical {
            body.min_content_width = selection.content_floor();
        }
    }
    Some(command)
}

fn build_expandable_show(
    content: &LookupTableContent,
    model: &taigi_desktop_core::candidates::ExpandableListModel,
    style: PopupStyle,
    caret: Caret,
) -> Show {
    let base = show_chrome(style, caret);
    // A row's measured widths each carry the gap after the cell; the window
    // wants the cells' own extent.
    let gap = taigikeyboard_popup::pads(base.chrome.padding, 1.0).gap;
    let cells_extent = |width: f32| (width - gap).max(0.0).ceil() as u32;
    match model.mode() {
        ExpandableDisplayMode::Collapsed => {
            let collapsed = model.collapsed_cells();
            let cells: Vec<Cell> = collapsed
                .iter()
                .map(|slot| cell_of(&content.cells[slot.candidate_index]))
                .collect();
            let absolute_indices: Vec<u32> = collapsed
                .iter()
                .map(|slot| slot.candidate_index as u32)
                .collect();
            let cursor = collapsed
                .iter()
                .position(|slot| slot.candidate_index == model.selected_index())
                .map(|index| index as u32);
            Show {
                cells,
                labels: content
                    .labels
                    .iter()
                    .take(collapsed.len())
                    .cloned()
                    .collect(),
                cursor,
                vertical: model.axis() == ExpandableAxis::Column,
                has_prev: false,
                has_next: model.has_overflow(),
                min_content_width: match model.axis() {
                    ExpandableAxis::Row => cells_extent(model.collapsed_content_width()),
                    ExpandableAxis::Column => model.collapsed_content_width().ceil() as u32,
                },
                expandable: Some(ExpandableView {
                    absolute_indices,
                    mode: 0,
                    axis: axis_tag(model.axis()),
                    ..ExpandableView::default()
                }),
                ..base
            }
        }
        ExpandableDisplayMode::Expanded => {
            let grid = model.grid();
            let mut cells = Vec::new();
            let mut absolute_indices = Vec::new();
            for row in &grid.rows {
                for cell in row {
                    cells.push(cell_of(&content.cells[cell.candidate_index]));
                    absolute_indices.push(cell.candidate_index as u32);
                }
            }
            let cursor = absolute_indices
                .iter()
                .position(|&index| index == model.selected_index() as u32)
                .map(|index| index as u32);
            let mut row_indexes = Vec::new();
            let mut column_starts = Vec::new();
            let mut column_spans = Vec::new();
            let mut labels = Vec::new();
            let mut slot = 0usize;
            let band = model.keyed_band_rect();
            for (row_index, row) in grid.rows.iter().enumerate() {
                for cell in row {
                    row_indexes.push(row_index as u32);
                    column_starts.push(cell.column_start as u32);
                    column_spans.push(cell.column_span.max(1) as u32);
                    let in_band = band.is_some_and(|band| {
                        model
                            .grid_cell_rect(cell.candidate_index)
                            .is_some_and(|rect| {
                                rect.x >= band.x - 0.5
                                    && rect.y >= band.y - 0.5
                                    && rect.x < band.x + band.width - 0.5
                                    && rect.y < band.y + band.height - 0.5
                            })
                    });
                    if in_band {
                        labels.push(content.labels.get(slot).cloned().unwrap_or_default());
                        slot += 1;
                    } else {
                        labels.push(String::new());
                    }
                }
            }
            Show {
                cells,
                labels,
                cursor,
                vertical: false,
                has_prev: false,
                has_next: model.is_paged() && model.has_next_page(),
                min_content_width: match model.axis() {
                    ExpandableAxis::Row => cells_extent(model.grid_width()),
                    ExpandableAxis::Column => 0,
                },
                expandable: Some(ExpandableView {
                    absolute_indices,
                    mode: 1,
                    axis: axis_tag(model.axis()),
                    column_width: model.column_width().ceil() as u32,
                    grid_columns: grid.column_count as u32,
                    scroll_y: model.scroll_y().ceil() as u32,
                    row_indexes,
                    column_starts,
                    column_spans,
                    visible_rows: model.visible_rows() as u32,
                    row_height: model.row_height().ceil() as u32,
                }),
                hanji_px: base.hanji_px,
                roman_px: base.roman_px,
                hanji_leads: base.hanji_leads,
                chrome: base.chrome,
                caret: base.caret,
            }
        }
    }
}

fn show_chrome(style: PopupStyle, caret: Caret) -> Show {
    Show {
        cells: Vec::new(),
        labels: Vec::new(),
        cursor: None,
        vertical: false,
        has_prev: false,
        has_next: false,
        hanji_px: style.hanji_px,
        roman_px: style.roman_px,
        hanji_leads: style.hanji_leads,
        chrome: style.chrome,
        caret,
        min_content_width: 0,
        expandable: None,
    }
}

fn axis_tag(axis: ExpandableAxis) -> u8 {
    match axis {
        ExpandableAxis::Row => 0,
        ExpandableAxis::Column => 1,
    }
}

/// The command for the cells in `bounds` (`[start, end)`, the list's page
/// from `ListSelection::page_bounds`). `None` when there is nothing to show.
/// Labels are already the current page's.
fn page_command(
    content: &LookupTableContent,
    style: PopupStyle,
    caret: Caret,
    (start, end): (usize, usize),
) -> Option<Command> {
    if content.cells.is_empty() {
        return None;
    }
    let last = content.cells.len() - 1;
    let start = start.min(last);
    let end = end.clamp(start + 1, content.cells.len());
    let cells = content.cells[start..end]
        .iter()
        .map(cell_of)
        .collect::<Vec<_>>();
    let count = cells.len();
    Some(Command::Show {
        body: Box::new(Show {
            cells,
            labels: content.labels.iter().take(count).cloned().collect(),
            cursor: content
                .cursor_visible
                .then_some(content.cursor as usize)
                .filter(|index| *index >= start && *index < end)
                .map(|index| (index - start) as u32),
            vertical: content.vertical,
            has_prev: start > 0,
            has_next: end < content.cells.len(),
            hanji_px: style.hanji_px,
            roman_px: style.roman_px,
            hanji_leads: style.hanji_leads,
            chrome: style.chrome,
            caret,
            min_content_width: 0,
            expandable: None,
        }),
    })
}

fn cell_of(cell: &CandidateCellContent) -> Cell {
    Cell {
        text: cell.text.clone(),
        annotation: cell.annotation.clone(),
    }
}

struct Host {
    events: Mutex<VecDeque<Event>>,
    reader: Mutex<os_pipe::PipeReader>,
    writer: Mutex<os_pipe::PipeWriter>,
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Option<Child>>,
    shown: AtomicBool,
    /// The mini keyboard as last asked for ([`show_keyboard`]).
    keyboard: Mutex<Option<KeyboardPanel>>,
    /// The last caret the shell reported ([`move_to`], [`present`]).
    caret: Mutex<Option<Caret>>,
}

fn client() -> Option<&'static Host> {
    CLIENT.get_or_init(Host::open).as_ref()
}

fn set_nonblocking(reader: &os_pipe::PipeReader) -> std::io::Result<()> {
    let flags = rustix::fs::fcntl_getfl(reader)?;
    rustix::fs::fcntl_setfl(reader, flags | rustix::fs::OFlags::NONBLOCK)?;
    Ok(())
}

fn pop(client: &Host) -> Option<Event> {
    client
        .events
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .pop_front()
}

fn read_available(client: &Host) {
    let mut reader = client
        .reader
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut buffer = [0_u8; 64];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

static CLIENT: OnceLock<Option<Host>> = OnceLock::new();

/// The width of the screen under the caret, px before scale, as the window
/// last reported it ([`Notice::Screen`]); 0 until it has.
static SCREEN_WIDTH: AtomicU32 = AtomicU32::new(0);

/// The screen width the window last reported, px before scale. `None` before
/// the window has started.
pub fn screen_width() -> Option<u32> {
    Some(SCREEN_WIDTH.load(Ordering::Relaxed)).filter(|width| *width > 0)
}

impl Host {
    fn open() -> Option<Self> {
        let (reader, writer) = match os_pipe::pipe() {
            Ok(ends) => ends,
            Err(error) => {
                log::error!("popup.pipe_failed error={error}");
                return None;
            }
        };
        Some(Self {
            events: Mutex::new(VecDeque::new()),
            reader: Mutex::new(reader),
            writer: Mutex::new(writer),
            stdin: Mutex::new(None),
            child: Mutex::new(None),
            shown: AtomicBool::new(false),
            keyboard: Mutex::new(None),
            caret: Mutex::new(None),
        })
    }

    /// Keeps `caret` as the last one reported and answers the one before.
    fn note_caret(&self, caret: Caret) -> Option<Caret> {
        self.caret
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .replace(caret)
    }

    fn last_caret(&self) -> Option<Caret> {
        *self
            .caret
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn send(&self, command: &Command) -> bool {
        if !self.ensure() {
            return false;
        }
        let Ok(mut line) = serde_json::to_string(command) else {
            return false;
        };
        line.push('\n');
        let mut stdin = self
            .stdin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(pipe) = stdin.as_mut() else {
            return false;
        };
        if pipe
            .write_all(line.as_bytes())
            .and_then(|()| pipe.flush())
            .is_ok()
        {
            return true;
        }
        drop(stdin);
        self.stop();
        if !self.ensure() {
            return false;
        }
        let mut stdin = self
            .stdin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(pipe) = stdin.as_mut() else {
            return false;
        };
        pipe.write_all(line.as_bytes())
            .and_then(|()| pipe.flush())
            .is_ok()
    }

    fn ensure(&self) -> bool {
        {
            let mut child = self
                .child
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(running) = child.as_mut() {
                match running.try_wait() {
                    Ok(None) => return true,
                    _ => {
                        *child = None;
                    }
                }
            }
        }
        self.spawn()
    }

    fn stop(&self) {
        let mut stdin = self
            .stdin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *stdin = None;
        let mut child = self
            .child
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(mut running) = child.take() {
            let _ = running.kill();
            let _ = running.wait();
        }
    }

    fn spawn(&self) -> bool {
        let Some(binary) = locate() else {
            log::error!("popup.missing");
            return false;
        };
        let mut process = match Process::new(&binary)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
        {
            Ok(process) => process,
            Err(error) => {
                log::error!("popup.spawn_failed path={} error={error}", binary.display());
                return false;
            }
        };
        let Some(stdout) = process.stdout.take() else {
            return false;
        };
        let Some(mut stdin) = process.stdin.take() else {
            return false;
        };
        let keyboard = self
            .keyboard
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(panel) = keyboard {
            let caret = self.last_caret().map(|caret| Command::Move { caret });
            for command in caret.into_iter().chain([Command::Keyboard { panel }]) {
                if let Ok(line) = serde_json::to_string(&command) {
                    let _ = writeln!(stdin, "{line}");
                }
            }
        }
        let Ok(writer) = self
            .writer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .try_clone()
        else {
            return false;
        };
        let events = EventsHandle {
            host: client_pointer(),
        };
        thread::Builder::new()
            .name("taigi-popup-stdout".into())
            .spawn(move || read_stdout(stdout, writer, events))
            .ok();
        *self
            .stdin
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(stdin);
        *self
            .child
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(process);
        true
    }
}

/// The reader thread cannot name the `OnceLock` while `open` is still
/// running, and it starts only after `open` has published the host. A
/// raw pointer to the leaked host would need `unsafe`. The thread instead
/// receives clones of the two pieces it writes.
struct EventsHandle {
    host: Option<&'static Host>,
}

fn client_pointer() -> Option<&'static Host> {
    CLIENT.get().and_then(Option::as_ref)
}

fn read_stdout(
    mut stdout: std::process::ChildStdout,
    mut writer: os_pipe::PipeWriter,
    events: EventsHandle,
) {
    let mut lines = std::io::BufReader::new(&mut stdout);
    let mut line = String::new();
    loop {
        line.clear();
        match std::io::BufRead::read_line(&mut lines, &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if let Ok(Notice::Screen { width }) = serde_json::from_str::<Notice>(line.trim()) {
            SCREEN_WIDTH.store(width, Ordering::Relaxed);
            continue;
        }
        let Ok(event) = serde_json::from_str::<Event>(line.trim()) else {
            continue;
        };
        let Some(host) = events.host else {
            continue;
        };
        host.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push_back(event);
        let _ = writer.write_all(&[1]);
        let _ = writer.flush();
    }
}

/// `TAIGIKEYBOARD_POPUP` when that file exists, else the binary beside this
/// process (an uninstalled IBus engine), else `<prefix>/bin/taigikeyboard-popup`.
pub fn locate() -> Option<PathBuf> {
    let override_path = std::env::var_os("TAIGIKEYBOARD_POPUP").map(PathBuf::from);
    let executable = std::env::current_exe().ok();
    resolve_binary(
        override_path.as_deref(),
        executable.as_deref(),
        &InstallLayout::shipped().popup_binary(),
    )
}

pub fn resolve_binary(
    override_path: Option<&Path>,
    executable: Option<&Path>,
    installed: &Path,
) -> Option<PathBuf> {
    if let Some(path) = override_path {
        if path.is_file() {
            return Some(path.to_owned());
        }
    }
    if let Some(executable) = executable {
        if let Some(directory) = executable.parent() {
            let sibling = directory.join(POPUP_BINARY_NAME);
            if sibling.is_file() {
                return Some(sibling);
            }
        }
    }
    installed.is_file().then(|| installed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use taigi_desktop_core::settings::CandidateColorTheme;

    fn cell(text: &str, annotation: Option<&str>) -> CandidateCellContent {
        CandidateCellContent::new(text, annotation.map(str::to_owned))
    }

    fn content(cursor: u32, vertical: bool) -> LookupTableContent {
        LookupTableContent {
            cells: (0..12)
                .map(|index| cell(&index.to_string(), None))
                .collect(),
            labels: vec!["q".into(), "w".into(), "e".into()],
            cursor,
            cursor_visible: true,
            page_size: 9,
            vertical,
        }
    }

    fn style() -> PopupStyle {
        PopupStyle::standard()
    }

    fn caret() -> Caret {
        Caret {
            x: 1,
            y: 2,
            w: 3,
            h: 4,
        }
    }

    #[test]
    fn the_cells_in_the_page_bounds_are_what_is_shown() {
        let Command::Show { body } =
            page_command(&content(10, false), style(), caret(), (9, 12)).expect("page")
        else {
            panic!("show");
        };
        assert_eq!(body.cells.len(), 3);
        assert_eq!(body.cells[0].text, "9");
        assert_eq!(body.cursor, Some(1));
        assert!(body.has_prev);
        assert!(!body.has_next);
        assert_eq!(body.labels, ["q", "w", "e"]);
        assert!(!body.vertical);
        assert_eq!(body.caret, caret());
    }

    #[test]
    fn the_symbol_picker_shows_its_own_page() {
        // trace: no candidates under the picker; the picker's highlight on
        // cell 10 of 12, nine to a page → its second page, cells 9–11.
        let mut selection = taigi_desktop_core::session::ListSelection::new(12);
        selection.select(10);
        let state = EngineState {
            symbol_picker: Some(taigi_desktop_core::session::SymbolPicker {
                symbols: (0..12).map(|index| index.to_string()).collect(),
                selection,
            }),
            ..EngineState::default()
        };
        let Some(Command::Show { body }) =
            show_command(&content(10, false), &state, style(), caret())
        else {
            panic!("show");
        };
        assert_eq!(body.cells.len(), 3);
        assert_eq!(body.cells[0].text, "9");
        assert_eq!(body.cursor, Some(1));
    }

    #[test]
    fn the_framework_draws_for_a_relative_caret_or_when_asked() {
        let mut document = SettingsDocument::default();
        assert!(draws_candidates(&document, false));
        // A Wayland app's window-relative caret: no screen point to sit on.
        assert!(!draws_candidates(&document, true));
        document.set_bool(&keys::IS_SYSTEM_CANDIDATE_WINDOW_ENABLED, true);
        assert!(!draws_candidates(&document, false));
        assert!(!draws_candidates(&document, true));
    }

    #[test]
    fn an_empty_list_is_not_a_page() {
        let mut empty = content(0, true);
        empty.cells.clear();
        assert!(page_command(&empty, style(), caret(), (0, 0)).is_none());
    }

    #[test]
    fn a_stored_size_outside_the_range_is_clamped() {
        let mut document = SettingsDocument::default();
        document.set_i64(&keys::HANJI_FONT_SIZE, 99);
        document.set_i64(&keys::ROMAN_FONT_SIZE, 1);
        let style = PopupStyle::from_document(&document);
        assert_eq!(style.hanji_px, 48);
        assert_eq!(style.roman_px, 12);
        document.set_i64(&keys::CANDIDATE_WINDOW_PADDING, -4);
        document.set_i64(&keys::CANDIDATE_CORNER_RADIUS, 99);
        document.set_string(&keys::CANDIDATE_TEXT_COLOR, "nope");
        document.set_choice(&keys::CANDIDATE_COLOR_THEME, CandidateColorTheme::Custom);
        document.set_string(&keys::HANJI_FONT_FAMILY, "Noto Serif CJK TC");
        let style = PopupStyle::from_document(&document);
        assert_eq!(style.chrome.padding, 0);
        assert_eq!(style.chrome.radius, 32);
        assert_eq!(style.chrome.text_color, 0x1A_1A_1A);
        assert_eq!(style.chrome.hanji_family, "Noto Serif CJK TC");
        document.set_i64(&keys::CANDIDATE_HIGHLIGHT_FILL, 150);
        let style = PopupStyle::from_document(&document);
        assert_eq!(style.chrome.highlight_fill, 100);
        document.set_i64(&keys::CANDIDATE_HIGHLIGHT_FILL, -3);
        let style = PopupStyle::from_document(&document);
        assert_eq!(style.chrome.highlight_fill, 0);
        assert!(!style.chrome.follow_system);
        document.set_choice(&keys::CANDIDATE_COLOR_THEME, CandidateColorTheme::Sakura);
        let style = PopupStyle::from_document(&document);
        assert_eq!(style.chrome.text_color, 0x1A_1A_1A);
        assert_eq!(style.chrome.selected_text_color, 0xFF_FFFF);
        assert_eq!(style.chrome.background_color, 0xE6_E5E3);
        assert_eq!(style.chrome.selected_background_color, 0xA5_3945);
        assert!(!style.chrome.follow_system);
    }

    #[test]
    fn the_default_theme_follows_the_desktop_and_keeps_the_shipped_fallback() {
        let style = PopupStyle::from_document(&SettingsDocument::default());
        assert!(style.chrome.follow_system);
        assert_eq!(style.chrome.background_color, 0xF6_F5F4);
        assert_eq!(style.chrome.selected_background_color, 0x1A_5FB4);
        assert!(PopupStyle::standard().chrome.follow_system);
    }

    #[test]
    fn the_override_wins_over_a_sibling_and_the_install() {
        let directory = tempfile::tempdir().expect("tempdir");
        let override_path = directory.path().join("override");
        let sibling_dir = directory.path().join("bin");
        std::fs::create_dir(&sibling_dir).expect("dir");
        let sibling = sibling_dir.join(POPUP_BINARY_NAME);
        let installed = directory.path().join("installed");
        std::fs::write(&override_path, b"x").expect("file");
        std::fs::write(&sibling, b"x").expect("file");
        std::fs::write(&installed, b"x").expect("file");
        let executable = sibling_dir.join("ibus-engine-taigikeyboard");
        assert_eq!(
            resolve_binary(Some(&override_path), Some(&executable), &installed),
            Some(override_path)
        );
        let missing = directory.path().join("missing");
        assert_eq!(
            resolve_binary(Some(&missing), Some(&executable), &installed),
            Some(sibling)
        );
        assert_eq!(resolve_binary(None, None, &installed), Some(installed));
    }
}
