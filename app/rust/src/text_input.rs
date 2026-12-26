//! `zwp_text_input_v3`: typing with an on-screen keyboard. Smithay's own version only works with
//! a separate input method program, while here the keyboard belongs to Android.

use crate::server::State;
use smithay::reexports::wayland_protocols::wp::text_input::zv3::server::{
    zwp_text_input_manager_v3::{self, ZwpTextInputManagerV3},
    zwp_text_input_v3::{self, ContentHint, ContentPurpose, ZwpTextInputV3},
};
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum, backend::ClientId,
    protocol::wl_surface::WlSurface,
};
use smithay::utils::{Logical, Rectangle};

#[derive(Clone, Default)]
struct Pending {
    enable: Option<bool>,
    cursor: Option<Rectangle<i32, Logical>>,
    digits: Option<bool>,
}

struct Instance {
    object: ZwpTextInputV3,
    commits: u32,
    pending: Pending,
    enabled: bool,
    digits: bool,
}

#[derive(Default)]
pub struct TextInputs {
    instances: Vec<Instance>,
    focus: Option<WlSurface>,
    /// In the coordinates of the focused surface.
    pub cursor: Option<Rectangle<i32, Logical>>,
}

/// What the keyboard should do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Hide,
    Show { digits: bool },
}

impl TextInputs {
    fn focused(&mut self) -> impl Iterator<Item = &mut Instance> {
        let client = self.focus.as_ref().and_then(|s| s.client()).map(|c| c.id());
        self.instances.iter_mut().filter(move |i| client.is_some() && i.object.client().map(|c| c.id()) == client)
    }

    pub fn focus(&self) -> Option<&WlSurface> {
        self.focus.as_ref()
    }

    pub fn set_focus(&mut self, focus: Option<WlSurface>) {
        if self.focus == focus {
            return;
        }
        if let Some(old) = self.focus.clone().filter(|s| s.is_alive()) {
            for i in self.focused() {
                i.object.leave(&old);
                i.enabled = false;
            }
        }
        self.cursor = None;
        self.focus = focus;
        if let Some(new) = self.focus.clone() {
            for i in self.focused() {
                i.object.enter(&new);
            }
        }
    }

    pub fn wish(&mut self) -> Wish {
        match self.focused().find(|i| i.enabled) {
            Some(i) => Wish::Show { digits: i.digits },
            None => Wish::Hide,
        }
    }

    /// Types `text` into the field with the cursor. False if there is none.
    pub fn commit(&mut self, text: &str) -> bool {
        // One message holds 4096 bytes.
        let mut parts = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let mut n = rest.len().min(4000);
            while !rest.is_char_boundary(n) {
                n -= 1;
            }
            parts.push(&rest[..n]);
            rest = &rest[n..];
        }
        let Some(i) = self.focused().find(|i| i.enabled) else { return false };
        for part in parts {
            i.object.commit_string(Some(part.to_owned()));
            i.object.done(i.commits);
        }
        true
    }

    /// Shows text that is still being composed, underlined at the cursor.
    pub fn preedit(&mut self, text: &str) {
        if let Some(i) = self.focused().find(|i| i.enabled) {
            let end = text.len() as i32;
            i.object.preedit_string((!text.is_empty()).then(|| text.chars().take(1000).collect()), end, end);
            i.object.done(i.commits);
        }
    }
}

impl GlobalDispatch<ZwpTextInputManagerV3, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, new: New<ZwpTextInputManagerV3>, _: &(), init: &mut DataInit<'_, Self>) {
        init.init(new, ());
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for State {
    fn request(
        state: &mut Self, client: &Client, _: &ZwpTextInputManagerV3, request: zwp_text_input_manager_v3::Request, _: &(),
        _: &DisplayHandle, init: &mut DataInit<'_, Self>,
    ) {
        if let zwp_text_input_manager_v3::Request::GetTextInput { id, .. } = request {
            let object = init.init(id, ());
            if let Some(focus) = state.text.focus.as_ref().filter(|s| s.client().map(|c| c.id()) == Some(client.id())) {
                object.enter(focus);
            }
            state.text.instances.push(Instance { object, commits: 0, pending: Pending::default(), enabled: false, digits: false });
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for State {
    fn request(
        state: &mut Self, _: &Client, object: &ZwpTextInputV3, request: zwp_text_input_v3::Request, _: &(), _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use zwp_text_input_v3::Request;
        let Some(i) = state.text.instances.iter_mut().find(|i| &i.object == object) else { return };
        match request {
            Request::Enable => i.pending = Pending { enable: Some(true), ..Default::default() },
            Request::Disable => i.pending = Pending { enable: Some(false), ..Default::default() },
            Request::SetCursorRectangle { x, y, width, height } => {
                i.pending.cursor = Some(Rectangle::new((x, y).into(), (width.max(0), height.max(0)).into()));
            }
            Request::SetContentType { hint, purpose } => {
                let _: WEnum<ContentHint> = hint;
                i.pending.digits = Some(matches!(purpose, WEnum::Value(ContentPurpose::Digits | ContentPurpose::Number | ContentPurpose::Phone)));
            }
            Request::Commit => {
                i.commits += 1;
                let p = std::mem::take(&mut i.pending);
                if let Some(e) = p.enable {
                    i.enabled = e;
                }
                if let Some(d) = p.digits {
                    i.digits = d;
                }
                if p.cursor.is_some() {
                    state.text.cursor = p.cursor;
                }
                state.keyboard_wish(p.enable == Some(true));
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, object: &ZwpTextInputV3, _: &()) {
        state.text.instances.retain(|i| &i.object != object);
        state.keyboard_wish(false);
    }
}
