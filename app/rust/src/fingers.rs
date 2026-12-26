//! Fingers for a program made for a mouse. One finger is the pointer with its button held, a swipe over something that
//! scrolls moves it, two fingers pinch, and holding still is the right button. The program tells what is under the finger.

use crate::server::{BTN_LEFT, BTN_RIGHT, Phase, State};
use smithay::backend::input::{Axis, AxisSource};
use smithay::input::pointer::{AxisFrame, GesturePinchBeginEvent, GesturePinchEndEvent, GesturePinchUpdateEvent};
use smithay::reexports::calloop::RegistrationToken;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{Logical, Point, SERIAL_COUNTER};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const HOLD: Duration = Duration::from_millis(550);
/// After this long without moving, a finger drags what it holds, even where a swipe would scroll.
const GRIP: Duration = Duration::from_millis(220);
const SLOP: f64 = 7.0;
/// GDK divides the scroll distance by this.
const GDK_STEP: f64 = 10.0;
/// What darktable moves its photos by for one step.
const VIEW_STEP: f64 = 50.0;

/// What the program has under the pointer.
#[derive(Clone, Copy, Debug)]
pub struct Under {
    known: bool,
    vertical: bool,
    horizontal: bool,
    pinch: bool,
    /// How far one step of scrolling moves it, in its pixels.
    step: (f64, f64),
}
const UNKNOWN: Under = Under { known: false, vertical: false, horizontal: false, pinch: true, step: (GDK_STEP, GDK_STEP) };
static UNDER: Mutex<Under> = Mutex::new(UNKNOWN);
static BY_FINGER: AtomicBool = AtomicBool::new(false);

/// From the program's thread. `kinds`: 1 scrolls up and down, 2 scrolls sideways, 4 can be pinched.
pub fn set_under(kinds: i32, step_x: f64, step_y: f64) {
    *UNDER.lock().unwrap() = Under { known: true, vertical: kinds & 1 != 0, horizontal: kinds & 2 != 0, pinch: kinds & 4 != 0, step: (step_x.max(1.0), step_y.max(1.0)) };
}
/// Whether the user's last action was with a finger.
pub fn by_finger() -> bool {
    BY_FINGER.load(Ordering::Relaxed)
}
pub fn set_by_finger(finger: bool) {
    BY_FINGER.store(finger, Ordering::Relaxed);
}

type Spot = Point<f64, Logical>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    Nothing,
    /// It isn't clear yet what the finger will do.
    Waiting { from: Spot, since: Instant },
    Dragging,
    Scrolling { last: Spot, speed: (f64, f64), time: u32 },
    Pinching { center: Spot, span: f64 },
    /// Two fingers over something that can't be pinched.
    Panning { last: Spot },
    /// The rest of this gesture means nothing.
    Done,
}

pub struct Fingers {
    down: Vec<(i32, Spot)>,
    /// What this gesture started on: other things come under the pointer while it scrolls.
    on: Under,
    doing: Doing,
    timer: Option<RegistrationToken>,
    glide: Option<RegistrationToken>,
    pad: Pad,
}

/// Two fingers on a trackpad.
#[derive(Default)]
struct Pad {
    speed: (f64, f64),
    time: u32,
    scale: f64,
}
impl Default for Fingers {
    fn default() -> Self {
        Self { down: Vec::new(), on: UNKNOWN, doing: Doing::Nothing, timer: None, glide: None, pad: Pad::default() }
    }
}

/// Which way a finger that moved by `by` scrolls, if it does.
fn swipes(by: Spot, under: &Under) -> bool {
    let (x, y) = (by.x.abs(), by.y.abs());
    (under.vertical && y > x) || (under.horizontal && x > y)
}

impl State {
    pub(crate) fn finger_down(&mut self, id: i32, at: Spot, time: u32) {
        set_by_finger(true);
        self.stop_gliding();
        self.fingers.down.push((id, at));
        match self.fingers.down.len() {
            1 => {
                *UNDER.lock().unwrap() = UNKNOWN;
                self.pointer_move(at, time); // the program answers with what is there
                self.fingers.doing = Doing::Waiting { from: at, since: Instant::now() };
                let hold = Timer::from_duration(HOLD);
                self.fingers.timer = self.events.insert_source(hold, |_, _, state| { state.fingers.timer = None; state.finger_held(); TimeoutAction::Drop }).ok();
            }
            2 => {
                self.end_hold();
                match self.fingers.doing {
                    Doing::Dragging => self.let_go(BTN_LEFT, time),
                    Doing::Scrolling { .. } => self.scroll((0.0, 0.0), true, time),
                    _ => {}
                }
                let (center, span) = self.spread();
                let under = *UNDER.lock().unwrap();
                self.fingers.on = under;
                self.fingers.doing = if under.pinch {
                    self.pointer_move(center, time);
                    let pointer = self.pointer();
                    pointer.gesture_pinch_begin(self, &GesturePinchBeginEvent { serial: SERIAL_COUNTER.next_serial(), time, fingers: 2 });
                    Doing::Pinching { center, span }
                } else {
                    Doing::Panning { last: center }
                };
            }
            _ => {}
        }
    }

    pub(crate) fn finger_moved(&mut self, id: i32, at: Spot, time: u32) {
        let Some(finger) = self.fingers.down.iter_mut().find(|f| f.0 == id) else { return };
        finger.1 = at;
        let first = self.fingers.down[0].0 == id;
        match self.fingers.doing {
            Doing::Waiting { from, since } if first => {
                let (by, held) = (at - from, since.elapsed());
                if by.x.hypot(by.y) < SLOP {
                    return;
                }
                let under = *UNDER.lock().unwrap();
                if !under.known && held < GRIP {
                    return; // the program is still busy
                }
                self.end_hold();
                self.fingers.on = under;
                if held < GRIP && swipes(by, &under) {
                    self.fingers.doing = Doing::Scrolling { last: from, speed: (0.0, 0.0), time };
                } else {
                    self.press_at(from, time);
                    self.fingers.doing = Doing::Dragging;
                }
                self.finger_moved(id, at, time);
            }
            Doing::Dragging if first => self.pointer_move(at, time),
            Doing::Scrolling { last, speed, time: before } if first => {
                let by = at - last;
                let ms = f64::from(time.wrapping_sub(before)).clamp(1.0, 100.0);
                let new = (by.x / ms, by.y / ms);
                let speed = (speed.0 * 0.4 + new.0 * 0.6, speed.1 * 0.4 + new.1 * 0.6);
                self.fingers.doing = Doing::Scrolling { last: at, speed, time };
                self.scroll((by.x, by.y), false, time);
            }
            Doing::Pinching { center, span } => {
                let (new, now) = self.spread();
                self.fingers.doing = Doing::Pinching { center: new, span };
                let pointer = self.pointer();
                pointer.gesture_pinch_update(self, &GesturePinchUpdateEvent { time, delta: center - new, scale: now / span, rotation: 0.0 });
            }
            Doing::Panning { last } => {
                let (new, _) = self.spread();
                self.fingers.doing = Doing::Panning { last: new };
                self.scroll((new.x - last.x, new.y - last.y), false, time);
            }
            _ => {}
        }
    }

    pub(crate) fn finger_up(&mut self, id: i32, time: u32) {
        let Some(i) = self.fingers.down.iter().position(|f| f.0 == id) else { return };
        let (_, at) = self.fingers.down.remove(i);
        self.end_hold();
        match self.fingers.doing {
            // A flick that was over before the program told what is there: better nothing than a wrong tap.
            Doing::Waiting { from, .. } if (at - from).x.hypot((at - from).y) >= SLOP => {}
            Doing::Waiting { from, .. } => {
                self.press_at(from, time);
                self.let_go(BTN_LEFT, time);
            }
            Doing::Dragging if i == 0 => self.let_go(BTN_LEFT, time),
            Doing::Scrolling { speed, time: before, .. } => {
                // A finger that stopped before it was lifted leaves nothing moving.
                let speed = if time.wrapping_sub(before) > 60 { (0.0, 0.0) } else { speed };
                self.glide(speed);
            }
            Doing::Pinching { .. } => self.end_pinch(false, time),
            Doing::Panning { .. } => self.scroll((0.0, 0.0), true, time),
            _ => {}
        }
        self.fingers.doing = if self.fingers.down.is_empty() { Doing::Nothing } else { Doing::Done };
    }

    /// Android took the fingers for a gesture of its own, or the app went away.
    pub(crate) fn fingers_gone(&mut self) {
        let time = self.now();
        self.end_hold();
        self.stop_gliding();
        match self.fingers.doing {
            Doing::Dragging => self.let_go(BTN_LEFT, time),
            Doing::Scrolling { .. } | Doing::Panning { .. } => self.scroll((0.0, 0.0), true, time),
            Doing::Pinching { .. } => self.end_pinch(true, time),
            _ => {}
        }
        self.fingers.down.clear();
        self.fingers.doing = Doing::Nothing;
    }

    fn finger_held(&mut self) {
        let Doing::Waiting { from, .. } = self.fingers.doing else { return };
        self.fingers.doing = Doing::Done;
        let time = self.now();
        self.pointer_move(from, time);
        self.button(BTN_RIGHT, true, time);
        self.button(BTN_RIGHT, false, time);
    }

    fn press_at(&mut self, at: Spot, time: u32) {
        self.pointer_move(at, time);
        self.button(BTN_LEFT, true, time);
    }

    fn end_hold(&mut self) {
        if let Some(t) = self.fingers.timer.take() {
            self.events.remove(t);
        }
    }

    fn end_pinch(&mut self, cancelled: bool, time: u32) {
        let pointer = self.pointer();
        pointer.gesture_pinch_end(self, &GesturePinchEndEvent { serial: SERIAL_COUNTER.next_serial(), time, cancelled });
    }

    /// The middle of the first two fingers and the distance between them.
    fn spread(&self) -> (Spot, f64) {
        let (a, b) = (self.fingers.down[0].1, self.fingers.down.get(1).unwrap_or(&self.fingers.down[0]).1);
        (((a.x + b.x) / 2.0, (a.y + b.y) / 2.0).into(), (a.x - b.x).hypot(a.y - b.y).max(20.0))
    }

    pub(crate) fn pad_scroll(&mut self, phase: Phase, by: Spot, time: u32) {
        match phase {
            Phase::Start => {
                self.stop_gliding();
                *UNDER.lock().unwrap() = UNKNOWN;
                self.fingers.on = UNKNOWN;
                self.fingers.pad = Pad { time, ..Pad::default() };
                self.pointer_move(self.at, time); // the program answers with what is there
            }
            Phase::Move => {
                if !self.fingers.on.known {
                    self.fingers.on = *UNDER.lock().unwrap();
                }
                let (on, pad) = (self.fingers.on, &mut self.fingers.pad);
                let ms = f64::from(time.wrapping_sub(pad.time)).clamp(1.0, 100.0);
                pad.speed = (pad.speed.0 * 0.4 + by.x / ms * 0.6, pad.speed.1 * 0.4 + by.y / ms * 0.6);
                pad.time = time;
                let mut frame = AxisFrame::new(time).source(AxisSource::Finger);
                for (axis, by, scrolls, step) in [(Axis::Horizontal, by.x, on.horizontal, on.step.0), (Axis::Vertical, by.y, on.vertical, on.step.1)] {
                    if by != 0.0 {
                        frame = frame.value(axis, -by * GDK_STEP / if scrolls { step } else { VIEW_STEP });
                    }
                }
                let pointer = self.pointer();
                pointer.axis(self, frame);
                pointer.frame(self);
            }
            Phase::End => {
                let (on, pad) = (self.fingers.on, &self.fingers.pad);
                let rolls = (on.horizontal || on.vertical) && time.wrapping_sub(pad.time) <= 60;
                self.glide(if rolls { pad.speed } else { (0.0, 0.0) });
            }
        }
    }

    pub(crate) fn pad_pinch(&mut self, phase: Phase, scale: f64, time: u32) {
        let pointer = self.pointer();
        match phase {
            Phase::Start => {
                self.stop_gliding();
                self.fingers.pad.scale = 1.0;
                pointer.gesture_pinch_begin(self, &GesturePinchBeginEvent { serial: SERIAL_COUNTER.next_serial(), time, fingers: 2 });
            }
            Phase::Move => {
                self.fingers.pad.scale *= scale;
                let scale = self.fingers.pad.scale;
                pointer.gesture_pinch_update(self, &GesturePinchUpdateEvent { time, delta: (0.0, 0.0).into(), scale, rotation: 0.0 });
            }
            Phase::End => self.end_pinch(false, time),
        }
    }

    /// Moves what is under the pointer along with a finger.
    fn scroll(&mut self, by: (f64, f64), stop: bool, time: u32) {
        let under = self.fingers.on;
        let mut frame = AxisFrame::new(time).source(AxisSource::Finger);
        for (axis, by, step, on) in [(Axis::Horizontal, by.0, under.step.0, under.horizontal), (Axis::Vertical, by.1, under.step.1, under.vertical)] {
            if !on && !stop {
                continue;
            }
            frame = if stop { frame.stop(axis) } else if by != 0.0 { frame.value(axis, -by * GDK_STEP / step) } else { frame };
        }
        let pointer = self.pointer();
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    /// Lets it roll on after a flick, in pixels per millisecond.
    fn glide(&mut self, speed: (f64, f64)) {
        if speed.0.hypot(speed.1) < 0.15 {
            let time = self.now();
            self.scroll((0.0, 0.0), true, time);
            return;
        }
        let (mut speed, mut last) = (speed, Instant::now());
        let timer = self.events.insert_source(Timer::from_duration(self.frame_time), move |_, _, state| {
            let ms = last.elapsed().as_secs_f64() * 1000.0;
            last = Instant::now();
            let time = state.now();
            state.scroll((speed.0 * ms, speed.1 * ms), false, time);
            let slower = (-ms / 325.0).exp();
            speed = (speed.0 * slower, speed.1 * slower);
            if speed.0.hypot(speed.1) < 0.02 {
                state.fingers.glide = None;
                state.scroll((0.0, 0.0), true, time);
                TimeoutAction::Drop
            } else {
                TimeoutAction::ToDuration(state.frame_time)
            }
        });
        self.fingers.glide = timer.ok();
    }

    fn stop_gliding(&mut self) {
        if let Some(t) = self.fingers.glide.take() {
            self.events.remove(t);
            let time = self.now();
            self.scroll((0.0, 0.0), true, time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swipe_scrolls_only_what_can_scroll_that_way() {
        let list = Under { known: true, vertical: true, horizontal: false, pinch: false, step: (1.0, 1.0) };
        assert!(swipes((2.0, -9.0).into(), &list));
        assert!(!swipes((9.0, 2.0).into(), &list)); // a slider in the list
        let strip = Under { vertical: false, horizontal: true, ..list };
        assert!(swipes((9.0, 2.0).into(), &strip));
        assert!(!swipes((2.0, 9.0).into(), &strip));
        assert!(!swipes((2.0, 9.0).into(), &UNKNOWN));
    }
}
