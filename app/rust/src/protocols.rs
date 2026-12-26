//! What the program asks for, passed on to [`State`].

use crate::server::{ClientData, State};
use smithay::backend::input::TabletToolDescriptor;
use smithay::input::{Seat, SeatHandler, SeatState, pointer::CursorImageStatus};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::{
    Client,
    protocol::{wl_buffer::WlBuffer, wl_data_source::WlDataSource, wl_output::WlOutput, wl_seat::WlSeat, wl_surface::WlSurface},
};
use smithay::utils::Serial;
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{CompositorClientState, CompositorHandler, CompositorState};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::selection::data_device::{ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler};
use smithay::wayland::selection::primary_selection::{PrimarySelectionHandler, PrimarySelectionState};
use smithay::wayland::selection::{SelectionHandler, SelectionSource, SelectionTarget};
use smithay::wayland::shell::xdg::{PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::tablet_manager::TabletSeatHandler;
use std::os::fd::OwnedFd;

impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client.get_data::<ClientData>().unwrap().compositor
    }
    fn commit(&mut self, surface: &WlSurface) {
        self.committed(surface);
    }
}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}

impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}

impl OutputHandler for State {}

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;
    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seats
    }
    fn focus_changed(&mut self, _: &Seat<Self>, focused: Option<&WlSurface>) {
        self.keyboard_focus_changed(focused.cloned());
    }
    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        self.set_cursor(image);
    }
}

impl TabletSeatHandler for State {
    fn tablet_tool_image(&mut self, _: &TabletToolDescriptor, _: CursorImageStatus) {
        // A pen on the screen needs no pointer.
    }
}

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.shell
    }
    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        self.add_window(surface);
    }
    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.remove_window(&surface);
    }
    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        self.add_popup(surface, positioner);
    }
    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        self.place_popup(&surface, positioner);
        surface.send_repositioned(token);
    }
    fn popup_destroyed(&mut self, surface: PopupSurface) {
        self.remove_popup(&surface);
    }
    fn grab(&mut self, surface: PopupSurface, _: WlSeat, _: Serial) {
        self.grab_popup(surface);
    }
    fn move_request(&mut self, surface: ToplevelSurface, _: WlSeat, _: Serial) {
        self.start_drag(&surface, None);
    }
    fn resize_request(&mut self, surface: ToplevelSurface, _: WlSeat, _: Serial, edges: xdg_toplevel::ResizeEdge) {
        self.start_drag(&surface, Some(edges));
    }
    fn maximize_request(&mut self, surface: ToplevelSurface) {
        self.fill_request(&surface, true);
    }
    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        self.fill_request(&surface, false);
    }
    fn fullscreen_request(&mut self, surface: ToplevelSurface, _: Option<WlOutput>) {
        self.fill_request(&surface, true);
    }
    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        self.fill_request(&surface, false);
    }
    fn title_changed(&mut self, surface: ToplevelSurface) {
        self.title_changed(&surface);
    }
}

impl SelectionHandler for State {
    type SelectionUserData = String;
    fn new_selection(&mut self, target: SelectionTarget, source: Option<SelectionSource>, _: Seat<Self>) {
        if let (SelectionTarget::Clipboard, Some(source)) = (target, source) {
            self.program_copied(source.mime_types());
        }
    }
    fn send_selection(&mut self, _: SelectionTarget, _: String, fd: OwnedFd, _: Seat<Self>, text: &String) {
        crate::server::write_all(fd, text.clone());
    }
}

impl DataDeviceHandler for State {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data_device
    }
}
impl PrimarySelectionHandler for State {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary
    }
}
impl ServerDndGrabHandler for State {}
impl ClientDndGrabHandler for State {
    fn started(&mut self, _: Option<WlDataSource>, icon: Option<WlSurface>, _: Seat<Self>) {
        self.drag_icon = icon;
        self.redraw();
    }
    fn dropped(&mut self, _: Option<WlSurface>, _: bool, _: Seat<Self>) {
        self.drag_icon = None;
        self.redraw();
    }
}

smithay::delegate_compositor!(State);
smithay::delegate_shm!(State);
smithay::delegate_output!(State);
smithay::delegate_seat!(State);
smithay::delegate_pointer_gestures!(State);
smithay::delegate_tablet_manager!(State);
smithay::delegate_xdg_shell!(State);
smithay::delegate_data_device!(State);
smithay::delegate_primary_selection!(State);
smithay::delegate_viewporter!(State);
