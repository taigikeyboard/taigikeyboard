//! The candidate window and the on-screen mini keyboard. One process, spawned
//! by either shell, spoken to over stdin (a command per line) and stdout (an
//! event per line).
//!
//! Placement is an override-redirect X11 window: the candidates under the
//! caret, the keyboard where the user left it. Such a window takes no focus, so
//! a click on a cap leaves the caret in the document. A Wayland
//! session has no such placement: the candidate window still draws, and may
//! not sit on the caret; the keyboard, which would take the focus there, stays
//! down. GTK 4 cannot move a window, which is why this is not the settings
//! toolkit.

use std::io::{BufRead, Write};
use std::num::NonZeroU32;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use taigi_desktop_core::keys::{ScreenRect, TpsKeyCapIndex};
use taigikeyboard_popup::keyboard::MiniKeyboard;
use taigikeyboard_popup::paint;
use taigikeyboard_popup::text::{self, Fonts};
use taigikeyboard_popup::{
    arrange, paint_chrome, px, watch_appearance, Arrangement, Caret, Command, Event, Fit, Hit,
    KeyboardPanel, Notice, Show, SystemAppearance, Target, SCREEN_MARGIN_PX,
};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::monitor::MonitorHandle;
use winit::window::{Window, WindowId, WindowLevel};

const GAP_PX: f32 = 4.0;

/// A monitor: its origin and size, physical px.
type Monitor = (PhysicalPosition<i32>, PhysicalSize<u32>);

fn main() -> ExitCode {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some() {
        use winit::platform::x11::EventLoopBuilderExtX11;
        builder.with_x11();
    }
    let event_loop = match builder.build() {
        Ok(loop_) => loop_,
        Err(error) => {
            eprintln!("taigikeyboard-popup: {error}");
            return ExitCode::FAILURE;
        }
    };
    let proxy = event_loop.create_proxy();
    let appearance_proxy = proxy.clone();
    watch_appearance(move |appearance| {
        let _ = appearance_proxy.send_event(UserEvent::Appearance(appearance));
    });
    thread::Builder::new()
        .name("taigi-popup-stdin".into())
        .spawn(move || {
            let stdin = std::io::stdin();
            for line in stdin.lock().lines() {
                let Ok(line) = line else { break };
                if line.is_empty() {
                    continue;
                }
                match serde_json::from_str::<Command>(&line) {
                    Ok(command) => {
                        if proxy.send_event(UserEvent::Command(command)).is_err() {
                            return;
                        }
                    }
                    Err(error) => eprintln!("taigikeyboard-popup: {error}"),
                }
            }
            let _ = proxy.send_event(UserEvent::Quit);
        })
        .ok();
    let mut app = App::default();
    if event_loop.run_app(&mut app).is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

enum UserEvent {
    Command(Command),
    Appearance(SystemAppearance),
    Quit,
}

type Surface = softbuffer::Surface<Arc<Window>, Arc<Window>>;

/// The mini keyboard's window and what it shows.
struct KeyboardWindow {
    window: Arc<Window>,
    surface: Surface,
    keyboard: Option<MiniKeyboard>,
    cursor: PhysicalPosition<f64>,
}

struct App {
    window: Option<Arc<Window>>,
    surface: Option<Surface>,
    /// `None` where no window can float over the document ([`can_float`]).
    keyboard: Option<KeyboardWindow>,
    fonts: Fonts,
    page: Option<Show>,
    caret: Caret,
    arrangement: Option<Arrangement>,
    cursor: PhysicalPosition<f64>,
    pending: Vec<Command>,
    /// Last origin and size actually sent to the window. Arrow keys repaint
    /// the same caret; configuring again walks an override-redirect window.
    placed: Option<PhysicalPosition<i32>>,
    placed_size: Option<PhysicalSize<u32>>,
    appearance: Option<SystemAppearance>,
    /// The first row a vertical list or an unfolded grid taller than its
    /// room shows; kept while the page stays the same so the rows scroll only
    /// with the cursor.
    first_row: usize,
    /// The screen width last reported to the parent ([`Notice::Screen`]).
    reported_screen: Option<u32>,
    /// The room and scale the shown arrangement was laid out for: a caret
    /// move that keeps both only moves the window.
    laid_for: Option<(Fit, f32)>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            window: None,
            surface: None,
            keyboard: None,
            fonts: Fonts::load(),
            page: None,
            caret: Caret {
                x: 0,
                y: 0,
                w: 0,
                h: 0,
            },
            arrangement: None,
            cursor: PhysicalPosition::new(0.0, 0.0),
            pending: Vec::new(),
            placed: None,
            placed_size: None,
            appearance: None,
            first_row: 0,
            reported_screen: None,
            laid_for: None,
        }
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        if can_float() {
            self.keyboard =
                open_window(event_loop, "taigikeyboard-keyboard").map(|(window, surface)| {
                    KeyboardWindow {
                        window,
                        surface,
                        keyboard: None,
                        cursor: PhysicalPosition::new(0.0, 0.0),
                    }
                });
        }
        let Some((window, surface)) = open_window(event_loop, "taigikeyboard-popup") else {
            event_loop.exit();
            return;
        };
        self.window = Some(window);
        self.surface = Some(surface);
        // The session packs its first rows before any caret arrives.
        if let Some(primary) = event_loop.primary_monitor() {
            let monitor = (primary.position(), primary.size());
            self.report_screen(Some(monitor), scale_of(&primary));
        }
        let pending = std::mem::take(&mut self.pending);
        for command in pending {
            self.apply(event_loop, command);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self
            .keyboard
            .as_ref()
            .is_some_and(|keyboard| keyboard.window.id() == id)
        {
            self.keyboard_event(event_loop, event);
            return;
        }
        match event {
            WindowEvent::CloseRequested => {
                self.hide();
            }
            WindowEvent::RedrawRequested => self.paint(),
            WindowEvent::CursorMoved { position, .. } => self.cursor = position,
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.click_at(self.cursor),
            WindowEvent::ScaleFactorChanged {
                mut inner_size_writer,
                ..
            } => {
                self.relayout(event_loop);
                // Without an answer winit resizes the window to its old size
                // times the change, over the size the new layout asked for.
                if let Some(size) = self.placed_size {
                    let _ = inner_size_writer.request_inner_size(size);
                }
            }
            _ => {}
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Quit => event_loop.exit(),
            UserEvent::Appearance(appearance) => {
                self.appearance = Some(appearance);
                if self
                    .page
                    .as_ref()
                    .is_some_and(|page| page.chrome.follow_system)
                {
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                }
                if let Some(keyboard) = &self.keyboard {
                    keyboard.window.request_redraw();
                }
            }
            UserEvent::Command(command) => {
                if self.window.is_none() {
                    self.pending.push(command);
                    return;
                }
                self.apply(event_loop, command);
            }
        }
    }

    /// The one timer: a lit cap goes out when its time is up.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let mut next = ControlFlow::Wait;
        if let Some(KeyboardWindow {
            window,
            keyboard: Some(keyboard),
            ..
        }) = &mut self.keyboard
        {
            if keyboard.end_flash(Instant::now()) {
                window.request_redraw();
            }
            if let Some(ends) = keyboard.flash_ends() {
                next = ControlFlow::WaitUntil(ends);
            }
        }
        event_loop.set_control_flow(next);
    }
}

impl App {
    fn apply(&mut self, event_loop: &ActiveEventLoop, command: Command) {
        match command {
            Command::Hide => self.hide(),
            // The room depends on the caret: a move that changes it lays the
            // page out again.
            Command::Move { caret } => {
                self.caret = caret;
                self.relayout(event_loop);
            }
            Command::Show { body } => {
                self.caret = body.caret;
                if self
                    .page
                    .as_ref()
                    .is_none_or(|page| page.cells != body.cells)
                {
                    self.first_row = 0;
                }
                self.page = Some(*body);
                self.laid_for = None;
                self.relayout(event_loop);
                if let Some(window) = &self.window {
                    window.set_visible(true);
                    window.request_redraw();
                }
            }
            Command::Keyboard { panel } => self.show_keyboard(event_loop, panel),
            Command::HideKeyboard => self.hide_keyboard(),
            Command::FlashKeyboard { row, cap } => {
                if let Some(KeyboardWindow {
                    window,
                    keyboard: Some(keyboard),
                    ..
                }) = &mut self.keyboard
                {
                    let cap = TpsKeyCapIndex {
                        row: row as usize,
                        cap: cap as usize,
                    };
                    keyboard.flash(cap, Instant::now());
                    window.request_redraw();
                }
            }
        }
    }

    /// Up on the screen the caret was last seen on, where and as large as the
    /// user left it.
    fn show_keyboard(&mut self, event_loop: &ActiveEventLoop, panel: KeyboardPanel) {
        let (monitor, scale) = monitor_for(event_loop, self.caret);
        let (Some(shown), Some(monitor)) = (&mut self.keyboard, monitor) else {
            return;
        };
        let is_coming_up = shown.keyboard.is_none();
        match &mut shown.keyboard {
            Some(keyboard) => {
                keyboard.set_screen(screen_rect(monitor), scale);
                keyboard.update(panel);
            }
            None => {
                shown.keyboard = Some(MiniKeyboard::new(panel, screen_rect(monitor), scale));
            }
        }
        shown.place();
        shown.window.set_visible(true);
        shown.window.request_redraw();
        // Mapping a window raises it: a candidate list already up is mapped
        // again, so it stays over the keyboard.
        if is_coming_up && self.page.is_some() {
            if let Some(window) = &self.window {
                window.set_visible(false);
                window.set_visible(true);
                window.request_redraw();
            }
        }
    }

    fn hide_keyboard(&mut self) {
        if let Some(shown) = &mut self.keyboard {
            shown.keyboard = None;
            shown.window.set_visible(false);
        }
    }

    /// The keyboard follows the caret to another screen.
    fn keyboard_to_screen(&mut self, monitor: Option<Monitor>, scale: f32) {
        let (Some(shown), Some(monitor)) = (&mut self.keyboard, monitor) else {
            return;
        };
        let Some(keyboard) = &mut shown.keyboard else {
            return;
        };
        let before = keyboard.frame();
        keyboard.set_screen(screen_rect(monitor), scale);
        if keyboard.frame() != before {
            shown.place();
        }
    }

    fn keyboard_event(&mut self, event_loop: &ActiveEventLoop, event: WindowEvent) {
        if let WindowEvent::ScaleFactorChanged {
            mut inner_size_writer,
            ..
        } = event
        {
            let (monitor, scale) = monitor_for(event_loop, self.caret);
            self.keyboard_to_screen(monitor, scale);
            // As the candidate window: the frame's size, not winit's.
            let shown = self.keyboard.as_ref();
            if let Some(keyboard) = shown.and_then(|shown| shown.keyboard.as_ref()) {
                let _ = inner_size_writer.request_inner_size(pixel_size(keyboard.frame()));
            }
            return;
        }
        let Some(shown) = &mut self.keyboard else {
            return;
        };
        let Some(keyboard) = &mut shown.keyboard else {
            return;
        };
        let point = |at: PhysicalPosition<f64>| (at.x as f32, at.y as f32);
        match event {
            WindowEvent::RedrawRequested => shown.paint(&self.fonts, self.appearance),
            WindowEvent::CursorMoved { .. } | WindowEvent::AxisMotion { .. } => {
                if let WindowEvent::CursorMoved { position, .. } = event {
                    shown.cursor = position;
                }
                // The window moves under the pointer, so its own coordinates
                // cannot measure the drag: the root's do. For the same reason
                // winit drops the `CursorMoved` of a pointer that kept its
                // place in the window; `AxisMotion` still comes.
                if keyboard.is_dragging()
                    && pointer_position().is_some_and(|pointer| keyboard.drag_to(pointer))
                {
                    shown.place();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let cursor = point(shown.cursor);
                match state {
                    ElementState::Pressed => keyboard.press(cursor, pointer_position()),
                    ElementState::Released => {
                        if let Some(pointer) = pointer_position() {
                            keyboard.drag_to(pointer);
                        }
                        if let Some(event) = keyboard.release(cursor) {
                            write_line(serde_json::to_string(&event));
                        }
                        shown.place();
                    }
                }
                shown.window.request_redraw();
            }
            _ => {}
        }
    }

    fn hide(&mut self) {
        self.page = None;
        self.arrangement = None;
        self.placed = None;
        self.placed_size = None;
        self.laid_for = None;
        if let Some(window) = &self.window {
            window.set_visible(false);
        }
    }

    fn relayout(&mut self, event_loop: &ActiveEventLoop) {
        let (monitor, scale) = monitor_for(event_loop, self.caret);
        self.report_screen(monitor, scale);
        self.keyboard_to_screen(monitor, scale);
        let Some(page) = self.page.clone() else {
            return;
        };
        let fit = fit_for(self.caret, monitor, scale, self.first_row);
        if self.laid_for == Some((fit, scale)) {
            self.place(monitor, scale);
            return;
        }
        self.fonts
            .set_families(&page.chrome.hanji_family, &page.chrome.roman_family);
        let arrangement = arrange(&page, &self.fonts, scale, fit);
        self.first_row = arrangement.first_row;
        let first_row = arrangement.first_row;
        self.laid_for = Some((Fit { first_row, ..fit }, scale));
        let size = PhysicalSize::new(px(arrangement.width), px(arrangement.height));
        if self.placed_size != Some(size) {
            if let Some(window) = &self.window {
                let _ = window.request_inner_size(size);
                self.placed_size = Some(size);
            }
        }
        self.arrangement = Some(arrangement);
        self.place(monitor, scale);
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn place(&mut self, monitor: Option<Monitor>, scale: f32) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let Some(arrangement) = &self.arrangement else {
            return;
        };
        let size = PhysicalSize::new(px(arrangement.width), px(arrangement.height));
        let origin = held_origin(self.placed, place_at(self.caret, size, monitor, scale));
        if self.placed == Some(origin) {
            return;
        }
        window.set_outer_position(origin);
        self.placed = Some(origin);
    }

    fn click_at(&self, at: PhysicalPosition<f64>) {
        let Some(arrangement) = &self.arrangement else {
            return;
        };
        let Some(hit) = hit_at(arrangement, at.x as f32, at.y as f32) else {
            return;
        };
        let event = match hit.target {
            Target::Cell(position) => Event::Click { position },
            Target::Page { forward } => Event::Page { forward },
        };
        write_line(serde_json::to_string(&event));
    }

    /// Tells the parent the width of `monitor` in px before scale, when it
    /// changed, so the session packs rows that fit it.
    fn report_screen(&mut self, monitor: Option<Monitor>, scale: f32) {
        let Some((_, size)) = monitor else {
            return;
        };
        let screen = (size.width as f32 / scale).floor() as u32;
        if self.reported_screen == Some(screen) {
            return;
        }
        self.reported_screen = Some(screen);
        write_line(serde_json::to_string(&Notice::Screen { width: screen }));
    }

    fn paint(&mut self) {
        let (Some(surface), Some(arrangement)) = (self.surface.as_mut(), self.arrangement.as_ref())
        else {
            return;
        };
        let width = px(arrangement.width);
        let height = px(arrangement.height);
        let (Some(width), Some(height)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return;
        };
        if surface.resize(width, height).is_err() {
            return;
        }
        let Ok(mut buffer) = surface.buffer_mut() else {
            return;
        };
        let pixels = width.get() as usize * height.get() as usize;
        buffer[..pixels].fill(0);
        let chrome = self
            .page
            .as_ref()
            .map(|page| paint_chrome(page.chrome.clone(), self.appearance))
            .unwrap_or_default();
        // The scale the arrangement was laid out at.
        let scale = self.laid_for.map_or(1.0, |(_, scale)| scale);
        text::paint_arrangement(
            &self.fonts,
            &chrome,
            arrangement,
            scale,
            &mut buffer,
            (width.get(), height.get()),
        );
        // X11's ARGB visual is premultiplied. Straight alpha leaves a bright
        // fringe on the rounded corner.
        paint::premultiply(&mut buffer[..pixels]);
        let _ = buffer.present();
    }
}

impl KeyboardWindow {
    /// Puts the window on the keyboard's frame, whole px, its size rounded on
    /// its own so a move never changes it.
    fn place(&self) {
        let Some(keyboard) = &self.keyboard else {
            return;
        };
        let frame = keyboard.frame();
        let origin = PhysicalPosition::new(frame.left.round() as i32, frame.top.round() as i32);
        let _ = self.window.request_inner_size(pixel_size(frame));
        self.window.set_outer_position(origin);
        self.window.request_redraw();
    }

    fn paint(&mut self, fonts: &Fonts, appearance: Option<SystemAppearance>) {
        let Some(keyboard) = &self.keyboard else {
            return;
        };
        let size = pixel_size(keyboard.frame());
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };
        if self.surface.resize(width, height).is_err() {
            return;
        }
        let Ok(mut buffer) = self.surface.buffer_mut() else {
            return;
        };
        let pixels = size.width as usize * size.height as usize;
        buffer[..pixels].fill(0);
        let chrome = paint_chrome(keyboard.chrome().clone(), appearance);
        keyboard.paint(fonts, &chrome, &mut buffer, (size.width, size.height));
        // As the candidate window: X11's ARGB visual is premultiplied.
        paint::premultiply(&mut buffer[..pixels]);
        let _ = buffer.present();
    }
}

/// A hidden window of this process, on top, in no window list, and never
/// focused: X11 hands an override-redirect window to no window manager.
fn open_window(event_loop: &ActiveEventLoop, name: &str) -> Option<(Arc<Window>, Surface)> {
    let attributes = Window::default_attributes()
        .with_title("TaigiKeyboard")
        .with_decorations(false)
        .with_resizable(false)
        .with_visible(false)
        .with_transparent(true)
        .with_window_level(WindowLevel::AlwaysOnTop);
    #[cfg(target_os = "linux")]
    let attributes = {
        use winit::platform::x11::WindowAttributesExtX11;
        attributes
            .with_override_redirect(true)
            .with_name(name, "taigikeyboard")
    };
    let opened = event_loop
        .create_window(attributes)
        .ok()
        .and_then(|window| {
            let window = Arc::new(window);
            let context = softbuffer::Context::new(window.clone()).ok()?;
            let surface = softbuffer::Surface::new(&context, window.clone()).ok()?;
            Some((window, surface))
        });
    if opened.is_none() {
        eprintln!("taigikeyboard-popup: the window {name} could not be created");
    }
    opened
}

/// Whether a window here can sit over the document without taking its focus:
/// on X11, XWayland included. A Wayland toplevel would take the focus, and with
/// it end the composition a click is meant to type into.
fn can_float() -> bool {
    !cfg!(target_os = "linux") || std::env::var_os("DISPLAY").is_some()
}

/// Read from the monitor, never from the window: on X11 winit refreshes a
/// window's own scale factor only on the `ConfigureNotify` a window manager
/// sends, which an override-redirect window never gets. A window opened at
/// login before the desktop set its DPI would keep scale 1 for good.
fn scale_of(monitor: &MonitorHandle) -> f32 {
    let scale = monitor.scale_factor() as f32;
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn pixel_size(frame: ScreenRect) -> PhysicalSize<u32> {
    PhysicalSize::new(
        frame.width.round().max(1.0) as u32,
        frame.height.round().max(1.0) as u32,
    )
}

fn screen_rect((origin, size): Monitor) -> ScreenRect {
    ScreenRect {
        left: f64::from(origin.x),
        top: f64::from(origin.y),
        width: f64::from(size.width),
        height: f64::from(size.height),
    }
}

fn write_line(line: serde_json::Result<String>) {
    if let Ok(line) = line {
        let mut stdout = std::io::stdout().lock();
        let _ = writeln!(stdout, "{line}");
        let _ = stdout.flush();
    }
}

fn hit_at(arrangement: &Arrangement, x: f32, y: f32) -> Option<&Hit> {
    arrangement
        .hits
        .iter()
        .rev()
        .find(|hit| x >= hit.x && y >= hit.y && x < hit.x + hit.w && y < hit.y + hit.h)
}

/// The usable part of the monitor under the caret, and its scale now; scale 1
/// when there is no monitor.
fn monitor_for(event_loop: &ActiveEventLoop, caret: Caret) -> (Option<Monitor>, f32) {
    let contains = |origin: PhysicalPosition<i32>, size: PhysicalSize<u32>| {
        caret.x >= origin.x
            && caret.y >= origin.y
            && caret.x < origin.x.saturating_add(size.width as i32)
            && caret.y < origin.y.saturating_add(size.height as i32)
    };
    let found = event_loop
        .available_monitors()
        .find(|monitor| contains(monitor.position(), monitor.size()));
    let Some(monitor) = found.or_else(|| event_loop.primary_monitor()) else {
        return (None, 1.0);
    };
    let usable = usable((monitor.position(), monitor.size()), work_area());
    (Some(usable), scale_of(&monitor))
}

/// `monitor` cut to the desktop's work area, as macOS keeps a panel inside
/// `visibleFrame`: the window never sits under a top bar or a dock. The
/// whole monitor when there is no work area or they do not overlap.
fn usable(monitor: Monitor, work_area: Option<Monitor>) -> Monitor {
    let Some((area_origin, area_size)) = work_area else {
        return monitor;
    };
    let (origin, size) = monitor;
    let left = origin.x.max(area_origin.x);
    let top = origin.y.max(area_origin.y);
    let right = (origin.x + size.width as i32).min(area_origin.x + area_size.width as i32);
    let bottom = (origin.y + size.height as i32).min(area_origin.y + area_size.height as i32);
    if right <= left || bottom <= top {
        return monitor;
    }
    (
        PhysicalPosition::new(left, top),
        PhysicalSize::new((right - left) as u32, (bottom - top) as u32),
    )
}

/// This process's own connection to the X server, for what winit does not
/// expose. One for the life of the windows.
#[cfg(target_os = "linux")]
struct Root {
    connection: x11rb::rust_connection::RustConnection,
    window: u32,
    work_area: u32,
    current_desktop: u32,
}

#[cfg(target_os = "linux")]
fn root() -> Option<&'static Root> {
    use std::sync::OnceLock;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::ConnectionExt;

    static ROOT: OnceLock<Option<Root>> = OnceLock::new();
    ROOT.get_or_init(|| {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let window = connection.setup().roots.get(screen)?.root;
        let atom = |name: &str| {
            connection
                .intern_atom(false, name.as_bytes())
                .ok()?
                .reply()
                .ok()
                .map(|reply| reply.atom)
        };
        let work_area = atom("_NET_WORKAREA")?;
        let current_desktop = atom("_NET_CURRENT_DESKTOP")?;
        Some(Root {
            connection,
            window,
            work_area,
            current_desktop,
        })
    })
    .as_ref()
}

/// The pointer on the screen, in root-window px.
#[cfg(target_os = "linux")]
fn pointer_position() -> Option<(f64, f64)> {
    use x11rb::protocol::xproto::ConnectionExt;

    let root = root()?;
    let reply = root.connection.query_pointer(root.window).ok()?;
    let reply = reply.reply().ok()?;
    Some((f64::from(reply.root_x), f64::from(reply.root_y)))
}

#[cfg(not(target_os = "linux"))]
fn pointer_position() -> Option<(f64, f64)> {
    None
}

/// The X11 work area of the current desktop (`_NET_WORKAREA`, EWMH), in
/// root-window px. The property is read again each time, since a dock that
/// hides changes it.
#[cfg(target_os = "linux")]
fn work_area() -> Option<Monitor> {
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    let root = root()?;
    let cardinals = |property: u32, offset: u32, length: u32| {
        let reply = root
            .connection
            .get_property(
                false,
                root.window,
                property,
                AtomEnum::CARDINAL,
                offset,
                length,
            )
            .ok()?
            .reply()
            .ok()?;
        let values: Vec<u32> = reply.value32()?.collect();
        Some(values)
    };
    // GNOME's XWayland publishes no current desktop: the first area.
    let desktop = cardinals(root.current_desktop, 0, 1)
        .and_then(|values| values.first().copied())
        .unwrap_or(0);
    let area = cardinals(root.work_area, desktop * 4, 4)?;
    let [x, y, width, height] = area[..] else {
        return None;
    };
    Some((
        PhysicalPosition::new(x as i32, y as i32),
        PhysicalSize::new(width, height),
    ))
}

#[cfg(not(target_os = "linux"))]
fn work_area() -> Option<Monitor> {
    None
}

/// Candidate navigation reports a caret a few pixels off the one the window
/// was opened on. Sending that to X11 again shifts an override-redirect
/// window. Hold the anchor until the caret actually moves.
fn held_origin(
    anchor: Option<PhysicalPosition<i32>>,
    next: PhysicalPosition<i32>,
) -> PhysicalPosition<i32> {
    const SLACK: i32 = 4;
    match anchor {
        Some(prev) if (next.x - prev.x).abs() <= SLACK && (next.y - prev.y).abs() <= SLACK => prev,
        _ => next,
    }
}

/// The gap from the caret and the margin from the monitor's edges, whole
/// physical px.
fn spacing(scale: f32) -> (i32, i32) {
    let whole = |value: f32| (value * scale).round().max(1.0) as i32;
    (whole(GAP_PX), whole(SCREEN_MARGIN_PX))
}

/// The room under and over `caret` on `monitor`, physical px.
fn vertical_room(caret: Caret, (origin, size): Monitor, scale: f32) -> (i32, i32) {
    let (gap, margin) = spacing(scale);
    let bottom = origin.y.saturating_add(size.height as i32) - margin;
    let below = bottom - caret.y.saturating_add(caret.h).saturating_add(gap);
    let above = caret.y.saturating_sub(gap) - (origin.y + margin);
    (below, above)
}

/// The room [`place_at`] can give the window: the monitor's width less its
/// margins, and the roomier side of the caret. No monitor: unbounded.
fn fit_for(caret: Caret, monitor: Option<Monitor>, scale: f32, first_row: usize) -> Fit {
    let Some(monitor) = monitor else {
        return Fit {
            first_row,
            ..Fit::UNBOUNDED
        };
    };
    let (_, margin) = spacing(scale);
    let (below, above) = vertical_room(caret, monitor, scale);
    Fit {
        width: (monitor.1.width as i32 - margin * 2).max(1) as f32,
        height: below.max(above).max(1) as f32,
        first_row,
    }
}

/// Under the caret when the window fits there, else over it, else on the
/// roomier side. A window [`fit_for`] sized never covers the caret's line,
/// unless the room is shorter than one row (a list always shows one). Kept
/// inside the monitor's margins.
fn place_at(
    caret: Caret,
    window: PhysicalSize<u32>,
    monitor: Option<Monitor>,
    scale: f32,
) -> PhysicalPosition<i32> {
    let (gap, margin) = spacing(scale);
    let below_y = caret.y.saturating_add(caret.h).saturating_add(gap);
    let mut x = caret.x;
    let Some((origin, size)) = monitor else {
        return PhysicalPosition::new(x, below_y);
    };
    let right = origin.x.saturating_add(size.width as i32);
    let window_w = window.width as i32;
    let window_h = window.height as i32;
    if x.saturating_add(window_w) > right - margin {
        x = (right - margin).saturating_sub(window_w);
    }
    if x < origin.x + margin {
        x = origin.x + margin;
    }
    let (below, above) = vertical_room(caret, (origin, size), scale);
    let above_y = caret.y.saturating_sub(gap).saturating_sub(window_h);
    let y = if window_h <= below {
        below_y
    } else if window_h <= above || above > below {
        above_y
    } else {
        below_y
    };
    // A window taller than both sides (a room shorter than one row) still
    // stays on the monitor.
    let bottom = origin.y.saturating_add(size.height as i32) - margin;
    let y = y.min(bottom - window_h).max(origin.y + margin);
    PhysicalPosition::new(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_pixels_of_caret_jitter_do_not_move_the_window() {
        let anchor = PhysicalPosition::new(100, 200);
        assert_eq!(
            held_origin(Some(anchor), PhysicalPosition::new(103, 201)),
            anchor
        );
        assert_eq!(
            held_origin(Some(anchor), PhysicalPosition::new(110, 200)),
            PhysicalPosition::new(110, 200)
        );
        assert_eq!(
            held_origin(None, PhysicalPosition::new(110, 200)),
            PhysicalPosition::new(110, 200)
        );
    }

    const MONITOR: Monitor = (PhysicalPosition::new(0, 0), PhysicalSize::new(1280, 800));

    fn caret_at(y: i32) -> Caret {
        Caret {
            x: 100,
            y,
            w: 2,
            h: 30,
        }
    }

    fn covers_caret(origin: PhysicalPosition<i32>, height: u32, caret: Caret) -> bool {
        origin.y < caret.y + caret.h && origin.y + height as i32 > caret.y
    }

    /// L2: a window taller than either side of the caret fell back to the
    /// screen's bottom edge, over the caret's line. The fit now caps it at the
    /// roomier side, where it is placed.
    #[test]
    fn a_tall_window_takes_the_roomier_side_and_never_covers_the_caret() {
        // trace: caret 300..330, gap 4, margin 4: below = 796 - 334 = 462,
        // above = 296 - 4 = 292.
        let caret = caret_at(300);
        let fit = fit_for(caret, Some(MONITOR), 1.0, 0);
        assert_eq!(fit.height, 462.0);
        assert_eq!(fit.width, 1272.0);
        let origin = place_at(caret, PhysicalSize::new(300, 462), Some(MONITOR), 1.0);
        assert_eq!(origin.y, 334);
        assert!(!covers_caret(origin, 462, caret));

        // trace: caret 600..630: below = 796 - 634 = 162, above = 596 - 4 = 592.
        let low = caret_at(600);
        let fit = fit_for(low, Some(MONITOR), 1.0, 0);
        assert_eq!(fit.height, 592.0);
        let origin = place_at(low, PhysicalSize::new(300, 592), Some(MONITOR), 1.0);
        assert_eq!(origin.y, 4);
        assert!(!covers_caret(origin, 592, low));
    }

    #[test]
    fn a_window_that_fits_below_stays_below() {
        let caret = caret_at(300);
        let origin = place_at(caret, PhysicalSize::new(300, 200), Some(MONITOR), 1.0);
        assert_eq!(origin, PhysicalPosition::new(100, 334));
    }

    #[test]
    fn a_window_taller_than_the_monitor_stays_on_it() {
        // A row taller than the room: 1000 px on an 800 px monitor.
        let origin = place_at(
            caret_at(300),
            PhysicalSize::new(300, 1000),
            Some(MONITOR),
            1.0,
        );
        assert_eq!(origin.y, 4);
    }

    #[test]
    fn the_work_area_cuts_the_monitor() {
        // trace: GNOME on the VM publishes 66, 32, 1214 × 768 (dock, top bar).
        let area = (PhysicalPosition::new(66, 32), PhysicalSize::new(1214, 768));
        assert_eq!(usable(MONITOR, Some(area)), area);
        assert_eq!(usable(MONITOR, None), MONITOR);
        // A work area on another monitor leaves this one whole.
        let elsewhere = (
            PhysicalPosition::new(1280, 0),
            PhysicalSize::new(1920, 1080),
        );
        assert_eq!(usable(MONITOR, Some(elsewhere)), MONITOR);
    }
}
