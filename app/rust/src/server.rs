//! The server itself: windows, input, and drawing what has changed.

use crate::draw::{Canvas, Rect, Source};
use crate::text_input::{TextInputs, Wish};
use smithay::backend::input::{Axis, AxisSource, ButtonState, KeyState, TabletToolCapabilities, TabletToolDescriptor, TabletToolType};
use smithay::backend::renderer::utils::{CommitCounter, on_commit_buffer_handler, with_renderer_surface_state};
use smithay::desktop::utils::send_frames_surface_tree;
use smithay::desktop::{PopupKind, PopupManager, Window, WindowSurfaceType};
use smithay::input::keyboard::{FilterResult, Keycode, XkbConfig};
use smithay::input::pointer::{AxisFrame, ButtonEvent, CursorImageAttributes, CursorImageStatus, MotionEvent, PointerHandle};
use smithay::input::touch::{DownEvent, MotionEvent as TouchMotion, TouchHandle, UpEvent};
use smithay::input::{Seat, SeatState};
use smithay::output::{Mode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::calloop::channel::{self, Channel};
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{EventLoop, Interest, LoopHandle, LoopSignal, Mode as PollMode, PostAction, RegistrationToken};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_manager_v3::ZwpTextInputManagerV3;
use smithay::reexports::wayland_server::backend::{ClientData as WlClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::{wl_shm, wl_surface::WlSurface};
use smithay::reexports::wayland_server::{Display, DisplayHandle, Resource};
use smithay::utils::{IsAlive, Logical, Point, Rectangle, SERIAL_COUNTER, Size, Transform};
use smithay::wayland::compositor::{
    CompositorClientState, CompositorState, TraversalAction, get_parent, is_sync_subsurface, with_states, with_surface_tree_upward,
};
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::selection::data_device::{
    DataDeviceState, request_data_device_client_selection, set_data_device_focus, set_data_device_selection,
};
use smithay::wayland::selection::primary_selection::{PrimarySelectionState, set_primary_focus};
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, SurfaceCachedState, ToplevelSurface, XdgShellState, XdgToplevelSurfaceData,
};
use smithay::wayland::shm::{ShmState, with_buffer_contents};
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::tablet_manager::{TabletDescriptor, TabletHandle, TabletManagerState, TabletSeatTrait, TabletToolHandle};
use smithay::wayland::viewporter::ViewporterState;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BTN_RIGHT: u32 = 0x111;
const LONG_PRESS: Duration = Duration::from_millis(500);
const BACKGROUND: u32 = 0xff20_2020;

/// The program's pointer, for hosts that show one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cursor {
    Hidden,
    Default,
    /// RGBA pixels, and the point in them that points.
    Image { width: i32, height: i32, x: i32, y: i32, pixels: Vec<u32> },
}

/// Where the picture goes and what else the server needs from the system. Called on its thread.
pub trait Host: Send + 'static {
    /// Draw a frame of which only `dirty` changed: `draw` may be asked for more than that.
    fn present(&mut self, dirty: Rect, draw: &mut dyn FnMut(Canvas<'_>, Rect));
    fn keyboard(&mut self, _show: bool, _digits: bool) {}
    fn clipboard(&mut self, _text: String) {}
    fn cursor(&mut self, _cursor: Cursor) {}
    fn title(&mut self, _title: String) {}
    /// The program has closed its last connection.
    fn finished(&mut self) {}
}

pub struct Config {
    /// Name of the socket in `XDG_RUNTIME_DIR`.
    pub socket: String,
    pub width: i32,
    pub height: i32,
    pub scale: i32,
    /// Millimetres, for programs that work out their own size of text.
    pub physical: (i32, i32),
    pub refresh_mhz: i32,
}

/// Everything that happens on the screen, in physical pixels and milliseconds.
#[derive(Clone, Debug)]
pub enum Input {
    Resize { width: i32, height: i32, scale: i32, refresh_mhz: i32 },
    /// There is a surface to draw on, or it is gone.
    Visible(bool),
    TouchDown { id: i32, x: f64, y: f64, time: u32 },
    TouchMove { id: i32, x: f64, y: f64, time: u32 },
    TouchUp { id: i32, time: u32 },
    TouchFrame,
    TouchCancel,
    PointerMove { x: f64, y: f64, time: u32 },
    /// A Linux button code.
    PointerButton { button: u32, pressed: bool, time: u32 },
    /// Steps of a wheel, positive to the right and down.
    PointerScroll { x: f64, y: f64, time: u32 },
    PointerLeave,
    /// The pen, touching the screen or above it. Tilt is in degrees.
    Pen { x: f64, y: f64, pressure: f64, tilt: (f64, f64), eraser: bool, down: bool, button: bool, time: u32 },
    PenOut { time: u32 },
    /// A Linux key code.
    Key { code: u32, pressed: bool, time: u32 },
    Text(String),
    Composing(String),
    /// Android's clipboard holds this now.
    Clipboard(String),
    /// Height that the on-screen keyboard covers.
    Covered(i32),
    CloseWindow,
    Quit,
}

pub type Sender = channel::Sender<Input>;

#[derive(Default)]
pub struct ClientData {
    pub compositor: CompositorClientState,
}
impl WlClientData for ClientData {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

struct Win {
    window: Window,
    surface: ToplevelSurface,
    /// Of the visible window, without its shadow.
    loc: Point<i32, Logical>,
    /// Fills the screen, below all others.
    main: bool,
    mapped: bool,
    configured: bool,
    /// Asked to be maximized before it was shown.
    fills: bool,
}

struct Drag {
    surface: ToplevelSurface,
    edges: Option<xdg_toplevel::ResizeEdge>,
    from: Point<f64, Logical>,
    geometry: Rectangle<i32, Logical>,
    loc: Point<i32, Logical>,
}

struct Press {
    slot: i32,
    at: Point<f64, Logical>,
    timer: RegistrationToken,
}

/// A surface as it was drawn last.
struct Drawn {
    surface: WlSurface,
    rect: Rect,
    commit: CommitCounter,
}

pub struct State {
    display: DisplayHandle,
    events: LoopHandle<'static, State>,
    signal: LoopSignal,
    host: Box<dyn Host>,
    pub(crate) compositor: CompositorState,
    pub(crate) shm: ShmState,
    pub(crate) shell: XdgShellState,
    pub(crate) seats: SeatState<State>,
    pub(crate) data_device: DataDeviceState,
    pub(crate) primary: PrimarySelectionState,
    pub(crate) text: TextInputs,
    seat: Seat<State>,
    output: Output,
    popups: PopupManager,
    grabs: Vec<PopupSurface>,
    windows: Vec<Win>,
    pub(crate) drag_icon: Option<WlSurface>,
    drag: Option<Drag>,
    cursor: CursorImageStatus,
    tablet: TabletHandle,
    pen: Option<(TabletToolHandle, bool, bool)>,
    press: Option<Press>,
    /// Touches of a gesture that was taken away from the program.
    ignored: Vec<i32>,
    touches: Vec<(i32, Point<f64, Logical>)>,
    /// Last place of a finger, pen or pointer.
    at: Point<f64, Logical>,
    pixels: (i32, i32),
    scale: i32,
    visible: bool,
    covered: i32,
    shift: i32,
    wish: Wish,
    /// When the user last pressed something.
    acted: Instant,
    started: Instant,
    drawn: Vec<Drawn>,
    all_dirty: bool,
    frame_due: bool,
    last_frame: Instant,
    frame_time: Duration,
    had_client: bool,
    /// Time of the last input, and when that was.
    clock: (u32, Instant),
}

/// Starts the server on its own thread. The program can connect as soon as this returns.
pub fn start(config: Config, host: Box<dyn Host>) -> Result<Sender, String> {
    let (tx, rx) = channel::channel();
    let (ready, wait) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .name("display".into())
        .spawn(move || {
            if let Err(e) = run(config, host, rx, &ready) {
                let _ = ready.send(Err(e.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    wait.recv().map_err(|_| "the display server ended at once".to_owned())??;
    Ok(tx)
}

fn run(
    config: Config, host: Box<dyn Host>, input: Channel<Input>, ready: &std::sync::mpsc::Sender<Result<(), String>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut event_loop: EventLoop<'static, State> = EventLoop::try_new()?;
    let events = event_loop.handle();
    let display: Display<State> = Display::new()?;
    let dh = display.handle();

    let output = Output::new(
        "tablet".into(),
        PhysicalProperties { size: config.physical.into(), subpixel: Subpixel::None, make: "Android".into(), model: "Tablet".into() },
    );
    output.create_global::<State>(&dh);
    let _outputs = OutputManagerState::new_with_xdg_output::<State>(&dh);
    let _viewports = ViewporterState::new::<State>(&dh);
    let _tablets = TabletManagerState::new::<State>(&dh);
    dh.create_global::<State, ZwpTextInputManagerV3, _>(1, ());

    let mut seats = SeatState::new();
    let mut seat = seats.new_wl_seat(&dh, "tablet");
    seat.add_keyboard(XkbConfig::default(), 400, 30)?;
    seat.add_pointer();
    seat.add_touch();
    let tablet = seat.tablet_seat().add_tablet::<State>(&dh, &TabletDescriptor { name: "S Pen".into(), usb_id: None, syspath: None });

    let mut state = State {
        compositor: CompositorState::new::<State>(&dh),
        shm: ShmState::new::<State>(&dh, [wl_shm::Format::Argb8888, wl_shm::Format::Xrgb8888]),
        shell: XdgShellState::new::<State>(&dh),
        data_device: DataDeviceState::new::<State>(&dh),
        primary: PrimarySelectionState::new::<State>(&dh),
        display: dh,
        events: events.clone(),
        signal: event_loop.get_signal(),
        host,
        seats,
        text: TextInputs::default(),
        seat,
        output,
        popups: PopupManager::default(),
        grabs: Vec::new(),
        windows: Vec::new(),
        drag_icon: None,
        drag: None,
        cursor: CursorImageStatus::default_named(),
        tablet,
        pen: None,
        press: None,
        ignored: Vec::new(),
        touches: Vec::new(),
        at: Point::default(),
        pixels: (config.width, config.height),
        scale: config.scale.max(1),
        visible: true,
        covered: 0,
        shift: 0,
        wish: Wish::Hide,
        acted: Instant::now() - Duration::from_secs(5),
        started: Instant::now(),
        drawn: Vec::new(),
        all_dirty: true,
        frame_due: false,
        last_frame: Instant::now(),
        frame_time: frame_time(config.refresh_mhz),
        had_client: false,
        clock: (0, Instant::now()),
    };
    state.describe_output(config.refresh_mhz);
    let tools = state.seat.tablet_seat();
    for eraser in [false, true] {
        let dh = state.display.clone();
        tools.add_tool::<State>(&mut state, &dh, &tool(eraser));
    }

    let socket = ListeningSocketSource::with_name(&config.socket)?;
    events.insert_source(socket, |stream, _, state| {
        if state.display.insert_client(stream, Arc::new(ClientData::default())).is_ok() {
            state.had_client = true;
        }
    })?;
    events.insert_source(Generic::new(display, Interest::READ, PollMode::Level), |_, display, state| {
        // The display is not moved or dropped while the source is alive.
        unsafe { display.get_mut().dispatch_clients(state)? };
        Ok(PostAction::Continue)
    })?;
    events.insert_source(input, |event, _, state| match event {
        channel::Event::Msg(input) => state.input(input),
        channel::Event::Closed => state.signal.stop(),
    })?;

    let _ = ready.send(Ok(()));
    event_loop.run(None, &mut state, |state| {
        state.popups.cleanup();
        state.draw_if_due();
        let _ = state.display.flush_clients();
        if state.had_client && state.display.backend_handle().get_object_data_for_clients_is_empty() {
            state.had_client = false;
            state.host.finished();
        }
    })?;
    Ok(())
}

/// Whether any program is still connected.
trait NoClients {
    fn get_object_data_for_clients_is_empty(&self) -> bool;
}
impl NoClients for smithay::reexports::wayland_server::backend::Handle {
    fn get_object_data_for_clients_is_empty(&self) -> bool {
        let mut any = false;
        self.with_all_clients(|_| any = true);
        !any
    }
}

fn frame_time(refresh_mhz: i32) -> Duration {
    Duration::from_micros(1_000_000_000 / refresh_mhz.clamp(24_000, 240_000) as u64)
}

fn tool(eraser: bool) -> TabletToolDescriptor {
    TabletToolDescriptor {
        tool_type: if eraser { TabletToolType::Eraser } else { TabletToolType::Pen },
        hardware_serial: 1 + eraser as u64,
        hardware_id_wacom: 0,
        capabilities: TabletToolCapabilities::PRESSURE | TabletToolCapabilities::TILT,
    }
}

/// Without blocking the server: a program that never reads must not stop the screen.
pub(crate) fn write_all(fd: OwnedFd, text: String) {
    std::thread::spawn(move || {
        let _ = std::fs::File::from(fd).write_all(text.as_bytes());
    });
}

impl State {
    /// The time on the clock that the input comes with: GTK compares the times of all events.
    fn now(&self) -> u32 {
        self.clock.0.wrapping_add(self.clock.1.elapsed().as_millis() as u32)
    }
    fn screen(&self) -> Size<i32, Logical> {
        ((self.pixels.0 + self.scale - 1) / self.scale, (self.pixels.1 + self.scale - 1) / self.scale).into()
    }
    fn point(&self, x: f64, y: f64) -> Point<f64, Logical> {
        (x / self.scale as f64, y / self.scale as f64 + self.shift as f64).into()
    }
    fn pointer(&self) -> PointerHandle<State> {
        self.seat.get_pointer().unwrap()
    }
    fn touch(&self) -> TouchHandle<State> {
        self.seat.get_touch().unwrap()
    }
    pub(crate) fn redraw(&mut self) {
        self.all_dirty = true;
        self.frame_due = true;
    }

    fn describe_output(&mut self, refresh_mhz: i32) {
        let mode = Mode { size: self.pixels.into(), refresh: refresh_mhz };
        self.output.change_current_state(Some(mode), Some(Transform::Normal), Some(Scale::Integer(self.scale)), Some((0, 0).into()));
        self.output.set_preferred(mode);
    }

    // ---- windows

    pub(crate) fn add_window(&mut self, surface: ToplevelSurface) {
        self.output.enter(surface.wl_surface());
        let window = Window::new_wayland_window(surface.clone());
        self.windows.push(Win { window, surface, loc: (0, 0).into(), main: false, mapped: false, configured: false, fills: false, });
    }

    pub(crate) fn remove_window(&mut self, surface: &ToplevelSurface) {
        self.windows.retain(|w| &w.surface != surface);
        if self.drag.as_ref().is_some_and(|d| &d.surface == surface) {
            self.drag = None;
        }
        self.focus_top();
        self.redraw();
    }

    pub(crate) fn title_changed(&mut self, surface: &ToplevelSurface) {
        if self.windows.iter().any(|w| &w.surface == surface && w.main) {
            let title = with_states(surface.wl_surface(), |s| {
                s.data_map.get::<XdgToplevelSurfaceData>().and_then(|d| d.lock().unwrap().title.clone())
            });
            self.host.title(title.unwrap_or_default());
        }
    }

    fn limits(surface: &ToplevelSurface) -> (Size<i32, Logical>, Size<i32, Logical>) {
        with_states(surface.wl_surface(), |s| {
            let mut c = s.cached_state.get::<SurfaceCachedState>();
            (c.current().min_size, c.current().max_size)
        })
    }

    /// The first configuration: the program's main window fills the screen, all others choose their size.
    fn configure_first(&mut self, index: usize) {
        let screen = self.screen();
        let surface = self.windows[index].surface.clone();
        let (min, max) = Self::limits(&surface);
        let fixed = max.w > 0 && max.h > 0 && min == max;
        // A splash screen may have come first: the window that wants the whole screen is the main one.
        let main = !fixed && surface.parent().is_none() && (self.windows[index].fills || !self.windows.iter().any(|w| w.main));
        if main {
            self.windows.iter_mut().for_each(|w| w.main = false);
        }
        self.windows[index].main = main;
        self.windows[index].configured = true;
        surface.with_pending_state(|s| {
            s.bounds = Some((screen.w - 40, screen.h - 40).into());
            if main {
                s.size = Some(screen);
                s.states.set(xdg_toplevel::State::Fullscreen);
            }
        });
        surface.send_configure();
        self.title_changed(&surface);
    }

    /// A window that fits must stay where it can be reached.
    fn keep_on_screen(&mut self, index: usize) {
        let screen = self.screen();
        let w = &mut self.windows[index];
        let g = w.window.geometry().size;
        if w.main {
            w.loc = (0, 0).into();
            return;
        }
        let (min, _) = Self::limits(&w.surface);
        if (g.w > screen.w && min.w <= screen.w) || (g.h > screen.h && min.h <= screen.h) {
            let size = (g.w.min(screen.w), g.h.min(screen.h)).into();
            w.surface.with_pending_state(|s| s.size = Some(size));
            w.surface.send_pending_configure();
        }
        let margin = 60;
        w.loc.x = w.loc.x.clamp((margin - g.w).min(0), (screen.w - margin).max(0));
        w.loc.y = w.loc.y.clamp(0, (screen.h - margin).max(0));
    }

    pub(crate) fn committed(&mut self, surface: &WlSurface) {
        on_commit_buffer_handler::<State>(surface);
        self.popups.commit(surface);
        self.frame_due = true;
        if is_sync_subsurface(surface) {
            return;
        }
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if let Some(PopupKind::Xdg(popup)) = self.popups.find_popup(&root) {
            if !popup.is_initial_configure_sent() {
                let _ = popup.send_configure();
            }
        }
        if let CursorImageStatus::Surface(s) = &self.cursor {
            if *s == root {
                self.send_cursor();
            }
        }
        let Some(i) = self.windows.iter().position(|w| w.surface.wl_surface() == &root) else { return };
        self.windows[i].window.on_commit();
        if !self.windows[i].configured {
            self.configure_first(i);
            return;
        }
        let has_picture = with_renderer_surface_state(&root, |s| s.buffer().is_some()).unwrap_or(false);
        if has_picture && !self.windows[i].mapped {
            self.windows[i].mapped = true;
            let screen = self.screen();
            // Dialogs open over the window they belong to, which is the middle of the screen or a dialog.
            let parent = self.windows[i].surface.parent();
            let around = self
                .windows
                .iter()
                .find(|w| parent.as_ref() == Some(w.surface.wl_surface()) && w.mapped)
                .map(|w| Rectangle::new(w.loc, w.window.geometry().size))
                .unwrap_or_else(|| Rectangle::from_size(screen));
            let size = self.windows[i].window.geometry().size;
            let centre = (around.loc.x + (around.size.w - size.w) / 2, around.loc.y + (around.size.h - size.h) / 2);
            self.windows[i].loc = (centre.0.clamp(0, (screen.w - size.w).max(0)), centre.1.clamp(0, (screen.h - size.h).max(0))).into();
            self.keep_on_screen(i);
            self.raise(&root);
            self.redraw();
        } else if !has_picture && self.windows[i].mapped {
            self.windows[i].mapped = false;
            self.windows[i].configured = false;
            self.focus_top();
            self.redraw();
        } else if has_picture {
            self.keep_on_screen(i);
        }
    }

    /// Brings a window and the dialogs that belong to it to the front, and lets it have the keyboard.
    fn raise(&mut self, root: &WlSurface) {
        let mut order = vec![root.clone()];
        let mut i = 0;
        while i < order.len() {
            for w in &self.windows {
                if w.surface.parent().as_ref() == Some(&order[i]) && !order.contains(w.surface.wl_surface()) {
                    order.push(w.surface.wl_surface().clone());
                }
            }
            i += 1;
        }
        let place = |w: &Win| match (w.main, order.iter().position(|s| s == w.surface.wl_surface())) {
            (true, _) => 0,
            (false, None) => 1,
            (false, Some(n)) => 2 + n,
        };
        let before: Vec<_> = self.windows.iter().map(|w| w.surface.clone()).collect();
        self.windows.sort_by_key(place);
        if before.iter().ne(self.windows.iter().map(|w| &w.surface)) {
            self.redraw();
        }
        let target = order.iter().rev().find(|s| self.windows.iter().any(|w| w.mapped && w.surface.wl_surface() == *s)).cloned();
        self.focus(target);
    }

    fn focus_top(&mut self) {
        let top = self.windows.iter().rev().find(|w| w.mapped).map(|w| w.surface.wl_surface().clone());
        self.focus(top);
    }

    fn focus(&mut self, window: Option<WlSurface>) {
        for w in &self.windows {
            let active = Some(w.surface.wl_surface()) == window.as_ref();
            if w.window.set_activated(active) && w.configured {
                w.surface.send_pending_configure();
            }
        }
        let target = self.grabs.iter().rev().find(|p| p.alive()).map(|p| p.wl_surface().clone()).or(window);
        let keyboard = self.seat.get_keyboard().unwrap();
        if keyboard.current_focus() != target {
            keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
        }
    }

    pub(crate) fn keyboard_focus_changed(&mut self, focus: Option<WlSurface>) {
        let client = focus.as_ref().and_then(|s| s.client());
        set_data_device_focus(&self.display, &self.seat, client.clone());
        set_primary_focus(&self.display, &self.seat, client);
        self.text.set_focus(focus);
        self.keyboard_wish(false);
    }

    pub(crate) fn fill_request(&mut self, surface: &ToplevelSurface, fill: bool) {
        let screen = self.screen();
        let Some(w) = self.windows.iter_mut().find(|w| &w.surface == surface) else { return };
        if !w.configured {
            w.fills = fill;
            return; // the first configuration decides
        }
        if !w.main {
            surface.with_pending_state(|s| {
                if fill {
                    s.size = Some(screen);
                    s.states.set(xdg_toplevel::State::Maximized);
                } else {
                    s.size = None;
                    s.states.unset(xdg_toplevel::State::Maximized);
                }
            });
            if fill {
                w.loc = (0, 0).into();
            }
        }
        surface.send_configure();
        self.redraw();
    }

    // ---- menus and other popups

    fn popup_root(&self, popup: &PopupSurface) -> Option<(WlSurface, Point<i32, Logical>)> {
        let mut at = Point::default();
        let mut parent = popup.get_parent_surface()?;
        while let Some(PopupKind::Xdg(p)) = self.popups.find_popup(&parent) {
            at += p.with_pending_state(|s| s.geometry.loc);
            parent = p.get_parent_surface()?;
        }
        Some((parent, at))
    }

    pub(crate) fn place_popup(&mut self, popup: &PopupSurface, positioner: PositionerState) {
        let mut geometry = positioner.get_geometry();
        if let Some((root, at)) = self.popup_root(popup) {
            if let Some(w) = self.windows.iter().find(|w| w.surface.wl_surface() == &root) {
                let mut screen = Rectangle::from_size(self.screen());
                screen.loc -= w.loc + at;
                geometry = positioner.get_unconstrained_geometry(screen);
            }
        }
        popup.with_pending_state(|s| {
            s.geometry = geometry;
            s.positioner = positioner;
        });
        self.redraw();
    }

    pub(crate) fn add_popup(&mut self, popup: PopupSurface, positioner: PositionerState) {
        self.output.enter(popup.wl_surface());
        self.place_popup(&popup, positioner);
        let _ = self.popups.track_popup(PopupKind::Xdg(popup));
    }

    pub(crate) fn remove_popup(&mut self, popup: &PopupSurface) {
        let before = self.grabs.len();
        self.grabs.retain(|p| p != popup && p.alive());
        if self.grabs.len() != before {
            self.focus_top();
        }
        self.redraw();
    }

    pub(crate) fn grab_popup(&mut self, popup: PopupSurface) {
        self.grabs.push(popup.clone());
        let keyboard = self.seat.get_keyboard().unwrap();
        keyboard.set_focus(self, Some(popup.wl_surface().clone()), SERIAL_COUNTER.next_serial());
    }

    /// A press outside everything the program shows closes its menus.
    fn pressed_on(&mut self, target: Option<&WlSurface>) {
        let Some(target) = target else {
            for popup in std::mem::take(&mut self.grabs).into_iter().rev() {
                popup.send_popup_done();
            }
            return;
        };
        if self.grabs.iter().any(|p| p.alive()) {
            return;
        }
        let mut root = target.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if self.windows.iter().any(|w| w.surface.wl_surface() == &root) {
            self.raise(&root);
        }
    }

    fn under(&self, at: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        self.windows.iter().rev().filter(|w| w.mapped).find_map(|w| {
            let origin = w.loc - w.window.geometry().loc;
            w.window.surface_under(at - origin.to_f64(), WindowSurfaceType::ALL).map(|(s, p)| (s, (p + origin).to_f64()))
        })
    }

    // ---- moving and resizing windows by their title bar and edges

    pub(crate) fn start_drag(&mut self, surface: &ToplevelSurface, edges: Option<xdg_toplevel::ResizeEdge>) {
        let Some(w) = self.windows.iter().find(|w| &w.surface == surface && !w.main) else { return };
        self.drag = Some(Drag { surface: surface.clone(), edges, from: self.at, geometry: w.window.geometry(), loc: w.loc });
        self.end_press();
        self.take_touches();
        let pointer = self.pointer();
        pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), 0);
        let (location, serial, time) = (self.at, SERIAL_COUNTER.next_serial(), self.now());
        pointer.motion(self, None, &MotionEvent { location, serial, time });
        pointer.frame(self);
    }

    fn drag_to(&mut self, at: Point<f64, Logical>) {
        let Some(d) = &self.drag else { return };
        let by: Point<i32, Logical> = (at - d.from).to_i32_round();
        let Some(i) = self.windows.iter().position(|w| w.surface == d.surface) else { return };
        match d.edges {
            None => self.windows[i].loc = d.loc + by,
            Some(edges) => {
                let e = edges as u32; // 1 top, 2 bottom, 4 left, 8 right
                let (min, max) = Self::limits(&d.surface);
                let limit = |v: i32, min: i32, max: i32| v.max(min.max(40)).min(if max > 0 { max } else { i32::MAX });
                let s = d.geometry.size;
                let w = limit(s.w + if e & 8 != 0 { by.x } else if e & 4 != 0 { -by.x } else { 0 }, min.w, max.w);
                let h = limit(s.h + if e & 2 != 0 { by.y } else if e & 1 != 0 { -by.y } else { 0 }, min.h, max.h);
                if e & 4 != 0 {
                    self.windows[i].loc.x = d.loc.x + s.w - w;
                }
                if e & 1 != 0 {
                    self.windows[i].loc.y = d.loc.y + s.h - h;
                }
                d.surface.with_pending_state(|p| {
                    p.size = Some((w, h).into());
                    p.states.set(xdg_toplevel::State::Resizing);
                });
                d.surface.send_pending_configure();
            }
        }
        self.keep_on_screen(i);
        self.redraw();
    }

    fn end_drag(&mut self) -> bool {
        let Some(d) = self.drag.take() else { return false };
        if d.surface.alive() {
            d.surface.with_pending_state(|p| p.states.unset(xdg_toplevel::State::Resizing));
            d.surface.send_pending_configure();
        }
        true
    }

    // ---- input

    fn input(&mut self, input: Input) {
        if let Input::TouchDown { time, .. }
        | Input::TouchMove { time, .. }
        | Input::TouchUp { time, .. }
        | Input::PointerMove { time, .. }
        | Input::PointerButton { time, .. }
        | Input::PointerScroll { time, .. }
        | Input::Pen { time, .. }
        | Input::PenOut { time }
        | Input::Key { time, .. } = &input
        {
            self.clock = (*time, Instant::now());
        }
        if matches!(&input, Input::TouchDown { .. } | Input::TouchUp { .. } | Input::PointerButton { .. } | Input::Pen { down: true, .. } | Input::Key { .. }) {
            self.acted = Instant::now();
        }
        match input {
            Input::Resize { width, height, scale, refresh_mhz } => {
                self.frame_time = frame_time(refresh_mhz);
                if width < 1 || height < 1 || ((width, height) == self.pixels && scale == self.scale) {
                    self.redraw();
                    return;
                }
                self.pixels = (width, height);
                self.scale = scale.max(1);
                self.describe_output(refresh_mhz);
                let screen = self.screen();
                for i in 0..self.windows.len() {
                    let (main, surface) = (self.windows[i].main, self.windows[i].surface.clone());
                    let filled = surface.with_pending_state(|s| s.states.contains(xdg_toplevel::State::Maximized));
                    if main || filled {
                        surface.with_pending_state(|s| s.size = Some(screen));
                        surface.send_pending_configure();
                    }
                    self.keep_on_screen(i);
                }
                self.follow_cursor();
                self.redraw();
            }
            Input::Visible(v) => {
                self.visible = v;
                if v {
                    self.redraw();
                } else {
                    self.cancel_touches();
                    self.release_keys();
                }
            }
            Input::TouchDown { id, x, y, time } => self.touch_down(id, self.point(x, y), time),
            Input::TouchMove { id, x, y, time } => self.touch_move(id, self.point(x, y), time),
            Input::TouchUp { id, time } => {
                self.touches.retain(|t| t.0 != id);
                self.end_press();
                self.end_drag();
                if let Some(i) = self.ignored.iter().position(|t| *t == id) {
                    self.ignored.remove(i);
                    return;
                }
                let serial = SERIAL_COUNTER.next_serial();
                self.touch().up(self, &UpEvent { slot: slot(id), serial, time });
            }
            Input::TouchFrame => self.touch().frame(self),
            Input::TouchCancel => self.cancel_touches(),
            Input::PointerMove { x, y, time } => self.pointer_move(self.point(x, y), time),
            Input::PointerButton { button, pressed, time } => {
                if !pressed && self.end_drag() {
                    // The program was told that the pointer had left: only the state is brought up to date.
                    self.button(button, false, time);
                    self.pointer_move(self.at, time);
                    return;
                }
                self.button(button, pressed, time);
            }
            Input::PointerScroll { x, y, time } => {
                let mut frame = AxisFrame::new(time).source(AxisSource::Wheel);
                for (axis, v) in [(Axis::Horizontal, x), (Axis::Vertical, y)] {
                    if v != 0.0 {
                        frame = frame.value(axis, v * 15.0).v120(axis, (v * 120.0) as i32);
                    }
                }
                let pointer = self.pointer();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            Input::PointerLeave => {
                if self.drag.is_none() {
                    let (location, serial, time) = (self.at, SERIAL_COUNTER.next_serial(), self.now());
                    let pointer = self.pointer();
                    pointer.motion(self, None, &MotionEvent { location, serial, time });
                    pointer.frame(self);
                }
            }
            Input::Pen { x, y, pressure, tilt, eraser, down, button, time } => {
                self.pen(self.point(x, y), pressure, tilt, eraser, down, button, time)
            }
            Input::PenOut { time } => self.pen_out(time),
            Input::Key { code, pressed, time } => self.key(code, pressed, time),
            Input::Text(text) => self.type_text(&text),
            Input::Composing(text) => self.text.preedit(&text),
            Input::Clipboard(text) => {
                let types = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"].map(String::from).to_vec();
                set_data_device_selection(&self.display, &self.seat, types, text);
            }
            Input::Covered(height) => {
                self.covered = height;
                self.follow_cursor();
            }
            Input::CloseWindow => {
                if let Some(w) = self.windows.iter().rev().find(|w| w.mapped) {
                    w.surface.send_close();
                }
            }
            Input::Quit => self.signal.stop(),
        }
    }

    fn touch_down(&mut self, id: i32, at: Point<f64, Logical>, time: u32) {
        self.at = at;
        self.touches.push((id, at));
        if self.drag.is_some() || !self.ignored.is_empty() {
            self.ignored.push(id);
            return;
        }
        let under = self.under(at);
        self.pressed_on(under.as_ref().map(|u| &u.0));
        let serial = SERIAL_COUNTER.next_serial();
        self.touch().down(self, under, &DownEvent { slot: slot(id), location: at, serial, time });
        self.end_press();
        if self.touches.len() == 1 {
            let timer = self.events.insert_source(Timer::from_duration(LONG_PRESS), |_, _, state| {
                state.long_press();
                TimeoutAction::Drop
            });
            if let Ok(timer) = timer {
                self.press = Some(Press { slot: id, at, timer });
            }
        }
    }

    fn touch_move(&mut self, id: i32, at: Point<f64, Logical>, time: u32) {
        self.at = at;
        if let Some(t) = self.touches.iter_mut().find(|t| t.0 == id) {
            t.1 = at;
        }
        if self.drag.is_some() {
            self.drag_to(at);
            return;
        }
        if self.ignored.contains(&id) {
            return;
        }
        if self.press.as_ref().is_some_and(|p| p.slot == id && ((p.at.x - at.x).abs() > 8.0 || (p.at.y - at.y).abs() > 8.0)) {
            self.end_press();
        }
        let under = self.under(at);
        self.touch().motion(self, under, &TouchMotion { slot: slot(id), location: at, time });
        if self.drag_icon.is_some() {
            self.redraw();
        }
    }

    fn end_press(&mut self) {
        if let Some(p) = self.press.take() {
            self.events.remove(p.timer);
        }
    }

    /// Holding a finger still is a click with the right button.
    fn long_press(&mut self) {
        let Some(p) = self.press.take() else { return };
        if self.touch().is_grabbed() && self.drag_icon.is_some() {
            return;
        }
        self.take_touches();
        let time = self.now();
        self.pointer_move(p.at, time);
        self.button(BTN_RIGHT, true, time);
        self.button(BTN_RIGHT, false, time);
    }

    /// The fingers on the screen now do something else than touch the program.
    fn take_touches(&mut self) {
        let time = self.now();
        for (id, at) in self.touches.clone() {
            if !self.ignored.contains(&id) {
                // Smithay only sends a cancel to surfaces with news since the last frame.
                let under = self.under(at);
                self.touch().motion(self, under, &TouchMotion { slot: slot(id), location: at, time });
                self.ignored.push(id);
            }
        }
        self.touch().cancel(self);
    }

    fn cancel_touches(&mut self) {
        self.end_press();
        self.end_drag();
        self.take_touches();
        self.touches.clear();
        self.ignored.clear();
    }

    fn pointer_move(&mut self, at: Point<f64, Logical>, time: u32) {
        self.at = at;
        if self.drag.is_some() {
            self.drag_to(at);
            return;
        }
        let under = self.under(at);
        let pointer = self.pointer();
        pointer.motion(self, under, &MotionEvent { location: at, serial: SERIAL_COUNTER.next_serial(), time });
        pointer.frame(self);
        if self.drag_icon.is_some() {
            self.redraw();
        }
    }

    fn button(&mut self, button: u32, pressed: bool, time: u32) {
        let pointer = self.pointer();
        if pressed {
            let under = self.under(self.at);
            self.pressed_on(under.as_ref().map(|u| &u.0));
        }
        let state = if pressed { ButtonState::Pressed } else { ButtonState::Released };
        pointer.button(self, &ButtonEvent { button, state, serial: SERIAL_COUNTER.next_serial(), time });
        pointer.frame(self);
    }

    #[allow(clippy::too_many_arguments)]
    fn pen(&mut self, at: Point<f64, Logical>, pressure: f64, tilt: (f64, f64), eraser: bool, down: bool, button: bool, time: u32) {
        self.at = at;
        if self.drag.is_some() {
            self.drag_to(at);
            if !down {
                self.end_drag();
                if let Some(p) = &mut self.pen {
                    p.1 = false;
                }
            }
            return;
        }
        let under = self.under(at);
        let Some(handle) = self.seat.tablet_seat().get_tool(&tool(eraser)) else { return };
        if self.pen.as_ref().is_some_and(|p| p.0.to_owned_id() != handle.to_owned_id()) {
            self.pen_out(time);
        }
        let (_, was_down, was_button) = *self.pen.get_or_insert((handle.clone(), false, false));
        if down && !was_down {
            self.pressed_on(under.as_ref().map(|u| &u.0));
        }
        handle.pressure(pressure.clamp(0.0, 1.0));
        handle.tilt(tilt);
        handle.motion(at, under, &self.tablet, SERIAL_COUNTER.next_serial(), time);
        if down != was_down {
            if down {
                handle.tip_down(SERIAL_COUNTER.next_serial(), time);
            } else {
                handle.tip_up(time);
            }
            handle.motion(at, self.under(at), &self.tablet, SERIAL_COUNTER.next_serial(), time);
        }
        if button != was_button {
            // GTK takes the second button of a pen for the right one.
            let state = if button { ButtonState::Pressed } else { ButtonState::Released };
            handle.button(0x14c, state, SERIAL_COUNTER.next_serial(), time);
            handle.motion(at, self.under(at), &self.tablet, SERIAL_COUNTER.next_serial(), time);
        }
        self.pen = Some((handle, down, button));
    }

    fn pen_out(&mut self, time: u32) {
        if let Some((handle, down, _)) = self.pen.take() {
            if down {
                handle.tip_up(time);
            }
            handle.proximity_out(time);
        }
    }

    fn key(&mut self, code: u32, pressed: bool, time: u32) {
        let keyboard = self.seat.get_keyboard().unwrap();
        let state = if pressed { KeyState::Pressed } else { KeyState::Released };
        keyboard.input::<(), _>(self, Keycode::new(code + 8), state, SERIAL_COUNTER.next_serial(), time, |_, _, _| FilterResult::Forward);
    }

    /// Keys that are let go of in another app are never reported here.
    fn release_keys(&mut self) {
        let keys = self.seat.get_keyboard().unwrap().pressed_keys();
        let time = self.now();
        for k in keys {
            self.key(k.raw() - 8, false, time);
        }
    }

    /// Text from the on-screen keyboard: into the field that is being edited, or else as keys.
    fn type_text(&mut self, text: &str) {
        if self.text.commit(text) {
            return;
        }
        let time = self.now();
        for c in text.chars() {
            if let Some((code, shift)) = key_for(c) {
                if shift {
                    self.key(42, true, time);
                }
                self.key(code, true, time);
                self.key(code, false, time);
                if shift {
                    self.key(42, false, time);
                }
            }
        }
    }

    pub(crate) fn keyboard_wish(&mut self, again: bool) {
        let mut wish = self.text.wish();
        // Programs also put the cursor in a field by themselves; only a tap or key of the user calls the keyboard.
        if wish != Wish::Hide && self.wish == Wish::Hide && self.acted.elapsed() > Duration::from_millis(1500) {
            wish = Wish::Hide;
        }
        if wish != self.wish || (again && wish != Wish::Hide) {
            self.wish = wish;
            match wish {
                Wish::Hide => self.host.keyboard(false, false),
                Wish::Show { digits } => self.host.keyboard(true, digits),
            }
        }
        self.follow_cursor();
    }

    /// Moves the picture up while the on-screen keyboard would cover the text being typed.
    fn follow_cursor(&mut self) {
        let mut shift = 0;
        if self.covered > 0 && self.wish != Wish::Hide {
            if let (Some(c), Some(focus)) = (self.text.cursor, self.text.focus()) {
                if let Some(w) = self.windows.iter().find(|w| w.surface.wl_surface() == focus) {
                    let bottom = w.loc.y - w.window.geometry().loc.y + c.loc.y + c.size.h + 24;
                    let free = self.screen().h - self.covered / self.scale;
                    shift = (bottom - free).clamp(0, self.covered / self.scale);
                }
            }
        }
        if shift != self.shift {
            self.shift = shift;
            self.redraw();
        }
    }

    // ---- clipboard

    pub(crate) fn program_copied(&mut self, types: Vec<String>) {
        let Some(kind) = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"].into_iter().find(|t| types.iter().any(|x| x == t)) else {
            return;
        };
        // The selection is only in place after this handler has returned.
        self.events.insert_idle(move |state| {
            let Ok((read, write)) = std::io::pipe() else { return };
            if request_data_device_client_selection(&state.seat, kind.to_owned(), write.into()).is_err() {
                return;
            }
            let (tx, rx) = channel::channel();
            std::thread::spawn(move || {
                let mut bytes = Vec::new();
                if read.take(1 << 20).read_to_end(&mut bytes).is_ok() {
                    let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
                }
            });
            let _ = state.events.insert_source(rx, |event, _, state| {
                if let channel::Event::Msg(text) = event {
                    state.host.clipboard(text);
                }
            });
        });
    }

    // ---- pointer picture

    pub(crate) fn set_cursor(&mut self, image: CursorImageStatus) {
        if self.cursor != image {
            self.cursor = image;
            self.send_cursor();
        }
    }

    fn send_cursor(&mut self) {
        let cursor = match &self.cursor {
            CursorImageStatus::Hidden => Cursor::Hidden,
            CursorImageStatus::Named(_) => Cursor::Default,
            CursorImageStatus::Surface(s) if s.alive() => {
                let hot = with_states(s, |d| {
                    d.data_map.get::<Mutex<CursorImageAttributes>>().map(|a| a.lock().unwrap().hotspot).unwrap_or_default()
                });
                let Some(mut image) = picture(s) else { return };
                if let Cursor::Image { x, y, width, height, .. } = &mut image.0 {
                    *x = (hot.x * image.1).clamp(0, *width - 1);
                    *y = (hot.y * image.1).clamp(0, *height - 1);
                }
                image.0
            }
            CursorImageStatus::Surface(_) => Cursor::Default,
        };
        self.host.cursor(cursor);
    }

    // ---- drawing

    /// Everything that can be seen, from back to front, as places of whole surface trees.
    fn trees(&self) -> Vec<(WlSurface, Point<i32, Logical>)> {
        let mut trees = Vec::new();
        for w in self.windows.iter().filter(|w| w.mapped) {
            let root = w.surface.wl_surface();
            trees.push((root.clone(), w.loc - w.window.geometry().loc));
            let mut popups: Vec<_> = PopupManager::popups_for_surface(root).collect();
            popups.reverse();
            for (popup, at) in popups {
                trees.push((popup.wl_surface().clone(), w.loc + at - popup.geometry().loc));
            }
        }
        if let Some(icon) = self.drag_icon.as_ref().filter(|s| s.alive()) {
            let at: Point<i32, Logical> = self.at.to_i32_round();
            trees.push((icon.clone(), at + Point::from((4, 4))));
        }
        for t in &mut trees {
            t.1.y -= self.shift;
        }
        trees
    }

    fn draw_if_due(&mut self) {
        if !self.frame_due || !self.visible {
            return;
        }
        let since = self.last_frame.elapsed();
        if since < self.frame_time {
            // At most one picture per refresh of the screen.
            self.frame_due = false;
            let _ = self.events.insert_source(Timer::from_duration(self.frame_time - since), |_, _, state| {
                state.frame_due = true;
                TimeoutAction::Drop
            });
            return;
        }
        self.frame_due = false;
        self.last_frame = Instant::now();
        self.draw();
    }

    fn draw(&mut self) {
        let scale = self.scale;
        let screen = Rect::new(0, 0, self.pixels.0, self.pixels.1);
        let trees = self.trees();
        let mut now: Vec<(Drawn, Vec<Rect>)> = Vec::new();
        let mut dirty = if self.all_dirty { screen } else { Rect::default() };
        for (root, at) in &trees {
            with_surface_tree_upward(
                root,
                *at,
                |surface, states, at| {
                    match states.data_map.get::<smithay::backend::renderer::utils::RendererSurfaceStateUserData>() {
                        Some(d) => {
                            let d = d.lock().unwrap();
                            match d.view() {
                                Some(v) => TraversalAction::DoChildren(*at + v.offset),
                                None => TraversalAction::SkipChildren,
                            }
                        }
                        None => {
                            let _ = surface;
                            TraversalAction::SkipChildren
                        }
                    }
                },
                |surface, states, at| {
                    let Some(d) = states.data_map.get::<smithay::backend::renderer::utils::RendererSurfaceStateUserData>() else { return };
                    let d = d.lock().unwrap();
                    let Some(v) = d.view() else { return };
                    let p = *at + v.offset;
                    let rect = Rect::new(p.x * scale, p.y * scale, v.dst.w * scale, v.dst.h * scale);
                    let old = self.drawn.iter().find(|o| &o.surface == surface);
                    match old {
                        Some(o) if o.rect == rect => {
                            if let Some(b) = d.buffer_size() {
                                let bs = d.buffer_scale();
                                for r in d.damage_since(Some(o.commit)).iter() {
                                    // Buffer pixels to screen pixels, rounded outwards.
                                    let (bw, bh) = ((b.w * bs).max(1) as i64, (b.h * bs).max(1) as i64);
                                    let (w, h) = ((rect.x1 - rect.x0) as i64, (rect.y1 - rect.y0) as i64);
                                    let grow = i32::from(w != bw || h != bh);
                                    let part = Rect {
                                        x0: rect.x0 + (r.loc.x as i64 * w / bw) as i32 - grow,
                                        y0: rect.y0 + (r.loc.y as i64 * h / bh) as i32 - grow,
                                        x1: rect.x0 + ((r.loc.x + r.size.w) as i64 * w + bw - 1).div_euclid(bw) as i32 + grow,
                                        y1: rect.y0 + ((r.loc.y + r.size.h) as i64 * h + bh - 1).div_euclid(bh) as i32 + grow,
                                    };
                                    dirty = dirty.or(part.and(rect));
                                }
                            }
                        }
                        Some(o) => dirty = dirty.or(o.rect).or(rect),
                        None => dirty = dirty.or(rect),
                    }
                    let solid = d.opaque_regions().unwrap_or(&[]).iter().map(|r| {
                        Rect::new((p.x + r.loc.x) * scale, (p.y + r.loc.y) * scale, r.size.w * scale, r.size.h * scale)
                    });
                    now.push((Drawn { surface: surface.clone(), rect, commit: d.current_commit() }, solid.collect()));
                },
                |_, _, _| true,
            );
        }
        for o in &self.drawn {
            if !now.iter().any(|(n, _)| n.surface == o.surface) {
                dirty = dirty.or(o.rect);
            }
        }
        dirty = dirty.and(screen);
        self.all_dirty = false;
        if !dirty.is_empty() {
            self.host.present(dirty, &mut |mut canvas, area| {
                // Nothing below a surface that hides all of the area has to be drawn.
                let first = now.iter().rposition(|(_, solid)| solid.iter().any(|r| r.contains(area.and(screen))));
                if first.is_none() {
                    canvas.fill(area, BACKGROUND);
                }
                for (d, _) in &now[first.unwrap_or(0)..] {
                    if !d.rect.and(area).is_empty() {
                        with_source(&d.surface, |src| canvas.draw(src, d.rect, area));
                    }
                }
            });
        }
        self.drawn = now.into_iter().map(|n| n.0).collect();
        let time = self.started.elapsed();
        for (root, _) in &trees {
            send_frames_surface_tree(root, &self.output, time, None, |_, _| Some(self.output.clone()));
        }
        if let CursorImageStatus::Surface(s) = &self.cursor {
            if s.alive() {
                send_frames_surface_tree(s, &self.output, time, None, |_, _| Some(self.output.clone()));
            }
        }
    }
}

trait ToolId {
    fn to_owned_id(&self) -> String;
}
impl ToolId for TabletToolHandle {
    fn to_owned_id(&self) -> String {
        format!("{:?}", self)
    }
}

fn slot(id: i32) -> smithay::backend::input::TouchSlot {
    Some(id as u32).into()
}

fn with_source(surface: &WlSurface, f: impl FnOnce(&Source)) {
    with_renderer_surface_state(surface, |state| {
        if let Some(buffer) = state.buffer() {
            let _ = with_buffer_contents(buffer, |ptr, len, data| {
                let offset = data.offset.max(0) as usize;
                if offset < len && data.stride > 0 {
                    f(&Source {
                        ptr: unsafe { ptr.add(offset) },
                        len: len - offset,
                        width: data.width,
                        height: data.height,
                        stride: data.stride as usize,
                        opaque: data.format == wl_shm::Format::Xrgb8888,
                    });
                }
            });
        }
    });
}

/// A whole surface as a pointer picture, and its scale.
fn picture(surface: &WlSurface) -> Option<(Cursor, i32)> {
    let mut out = None;
    let scale = with_renderer_surface_state(surface, |s| s.buffer_scale())?;
    with_source(surface, |src| {
        if src.width <= 0 || src.height <= 0 || src.width > 512 || src.height > 512 {
            return;
        }
        let (width, height) = (src.width, src.height);
        let mut pixels = vec![0u32; (width * height) as usize];
        let all = Rect::new(0, 0, width, height);
        Canvas { pixels: &mut pixels, width, height, stride: width as usize }.draw(src, all, all);
        out = Some(Cursor::Image { width, height, x: 0, y: 0, pixels });
    });
    Some((out?, scale))
}

/// The key of a US keyboard for a character, and whether it needs Shift.
fn key_for(c: char) -> Option<(u32, bool)> {
    const ROWS: [(u32, &str, &str); 5] = [
        (2, "1234567890-=", "!@#$%^&*()_+"),
        (16, "qwertyuiop[]", "QWERTYUIOP{}"),
        (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
        (43, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
        (57, " ", " "),
    ];
    match c {
        '\n' => return Some((28, false)),
        '\t' => return Some((15, false)),
        '\u{8}' => return Some((14, false)),
        _ => {}
    }
    ROWS.iter().find_map(|(first, plain, shifted)| {
        plain
            .chars()
            .position(|x| x == c)
            .map(|i| (first + i as u32, false))
            .or_else(|| shifted.chars().position(|x| x == c).map(|i| (first + i as u32, true)))
    })
}

#[cfg(test)]
mod tests {
    use super::key_for;

    #[test]
    fn characters_have_the_right_keys() {
        for (c, k) in [('a', (30, false)), ('Z', (44, true)), ('0', (11, false)), ('/', (53, false)), ('`', (41, false)), ('\\', (43, false)), ('=', (13, false)), (' ', (57, false))] {
            assert_eq!(key_for(c), Some(k), "{c}");
        }
        assert_eq!(key_for('é'), None);
    }
}
