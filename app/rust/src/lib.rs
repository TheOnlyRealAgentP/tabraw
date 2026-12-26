//! A small Wayland display server for one program: the program's windows are put together by the
//! processor and handed to a [`Host`], which is an Android activity or, for tests, a PNG file.

mod draw;
mod fingers;
mod protocols;
mod server;
mod text_input;

#[cfg(target_os = "android")]
mod android;

pub use draw::{Canvas, Rect};
pub use server::{Config, Cursor, Host, Input, Phase, Sender, start};
