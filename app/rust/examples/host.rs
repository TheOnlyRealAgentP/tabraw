//! Runs the server on a desktop computer, plays a script of input, and saves what the screen shows.
//! host SOCKET WIDTHxHEIGHT SCALE OUT_FOLDER < script
//! Script lines: wait MS | shot NAME | tap X Y | hold X Y | swipe X0 Y0 X1 Y1 | pinch X Y FROM TO | move X Y | click X Y [BUTTON]
//! | scroll X Y | pen X0 Y0 X1 Y1 | key CODE | text TEXT | clip TEXT | cover HEIGHT | size W H SCALE | close | crash

use std::io::BufRead;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tabraw::{Canvas, Config, Cursor, Host, Input, Rect};

#[derive(Default)]
struct Screen {
    width: i32,
    height: i32,
    pixels: Vec<u32>,
    frames: u32,
    area: i64,
}

struct Files(Arc<Mutex<Screen>>);
impl Host for Files {
    fn present(&mut self, dirty: Rect, draw: &mut dyn FnMut(Canvas<'_>, Rect)) {
        let mut s = self.0.lock().unwrap();
        s.frames += 1;
        s.area += (dirty.x1 - dirty.x0) as i64 * (dirty.y1 - dirty.y0) as i64;
        let (width, height) = (s.width, s.height);
        draw(Canvas { pixels: &mut s.pixels, width, height, stride: width as usize }, dirty);
    }
    fn keyboard(&mut self, show: bool, digits: bool) {
        println!("keyboard show={show} digits={digits}");
    }
    fn clipboard(&mut self, text: String) {
        println!("clipboard {text:?}");
    }
    fn cursor(&mut self, cursor: Cursor) {
        match cursor {
            Cursor::Image { width, height, x, y, .. } => println!("cursor {width}x{height} at {x},{y}"),
            c => println!("cursor {c:?}"),
        }
    }
    fn title(&mut self, title: String) {
        println!("title {title:?}");
    }
    fn finished(&mut self) {
        println!("finished");
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h) = a[2].split_once('x').unwrap();
    let (w, h): (i32, i32) = (w.parse().unwrap(), h.parse().unwrap());
    let screen = Arc::new(Mutex::new(Screen { width: w, height: h, pixels: vec![0; (w * h) as usize], ..Default::default() }));
    let config = Config { socket: a[1].clone(), width: w, height: h, scale: a[3].parse().unwrap(), physical: (314, 196), refresh_mhz: 120_000 };
    let tx = tabraw::start(config, Box::new(Files(screen.clone()))).expect("server");
    println!("ready");
    let start = Instant::now();
    let now = || start.elapsed().as_millis() as u32;
    let pause = |ms: u64| std::thread::sleep(Duration::from_millis(ms));
    let send = |i: Input| tx.send(i).unwrap();
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let (cmd, rest) = line.split_once(' ').unwrap_or((&line, ""));
        let n: Vec<f64> = rest.split(' ').filter_map(|x| x.parse().ok()).collect();
        match cmd {
            "wait" => pause(n[0] as u64),
            "shot" => {
                let mut s = screen.lock().unwrap();
                let file = std::fs::File::create(format!("{}/{rest}.png", a[4])).unwrap();
                let mut e = png::Encoder::new(file, s.width as u32, s.height as u32);
                e.set_color(png::ColorType::Rgba);
                e.set_compression(png::Compression::Fast);
                let bytes: Vec<u8> = s.pixels.iter().flat_map(|p| p.to_le_bytes()).collect();
                e.write_header().unwrap().write_image_data(&bytes).unwrap();
                println!("shot {rest}: {} frames, {} pixels drawn", s.frames, s.area);
                (s.frames, s.area) = (0, 0);
            }
            "tap" | "hold" => {
                send(Input::TouchDown { id: 0, x: n[0], y: n[1], time: now() });
                send(Input::TouchFrame);
                pause(if cmd == "tap" { 60 } else { 700 });
                send(Input::TouchUp { id: 0, time: now() });
                send(Input::TouchFrame);
            }
            "swipe" => {
                send(Input::TouchDown { id: 0, x: n[0], y: n[1], time: now() });
                send(Input::TouchFrame);
                for i in 1..=40 {
                    pause(8);
                    let t = i as f64 / 40.0;
                    send(Input::TouchMove { id: 0, x: n[0] + (n[2] - n[0]) * t, y: n[1] + (n[3] - n[1]) * t, time: now() });
                    send(Input::TouchFrame);
                }
                send(Input::TouchUp { id: 0, time: now() });
                send(Input::TouchFrame);
            }
            "pinch" => {
                for (id, d) in [(0, -n[2]), (1, n[2])] {
                    send(Input::TouchDown { id, x: n[0] + d, y: n[1], time: now() });
                }
                send(Input::TouchFrame);
                for i in 1..=40 {
                    pause(8);
                    let d = n[2] + (n[3] - n[2]) * i as f64 / 40.0;
                    send(Input::TouchMove { id: 0, x: n[0] - d, y: n[1], time: now() });
                    send(Input::TouchMove { id: 1, x: n[0] + d, y: n[1], time: now() });
                    send(Input::TouchFrame);
                }
                send(Input::TouchUp { id: 0, time: now() });
                send(Input::TouchUp { id: 1, time: now() });
                send(Input::TouchFrame);
            }
            "move" => send(Input::PointerMove { x: n[0], y: n[1], time: now() }),
            "click" => {
                send(Input::PointerMove { x: n[0], y: n[1], time: now() });
                let button = n.get(2).map_or(0x110, |b| *b as u32);
                send(Input::PointerButton { button, pressed: true, time: now() });
                pause(50);
                send(Input::PointerButton { button, pressed: false, time: now() });
            }
            "scroll" => send(Input::PointerScroll { x: n[0], y: n[1], time: now() }),
            "pen" => {
                let pen = |t: f64, down: bool| Input::Pen {
                    x: n[0] + (n[2] - n[0]) * t, y: n[1] + (n[3] - n[1]) * t,
                    pressure: if down { 0.2 + 0.8 * t } else { 0.0 }, tilt: (20.0, -10.0), eraser: false, down, button: false, time: now(),
                };
                send(pen(0.0, false));
                for i in 0..=60 {
                    pause(5);
                    send(pen(i as f64 / 60.0, true));
                }
                send(pen(1.0, false));
                send(Input::PenOut { time: now() });
            }
            "key" => {
                send(Input::Key { code: n[0] as u32, pressed: true, time: now() });
                send(Input::Key { code: n[0] as u32, pressed: false, time: now() });
            }
            "text" => send(Input::Text(rest.to_owned())),
            "clip" => send(Input::Clipboard(rest.to_owned())),
            "cover" => send(Input::Covered(n[0] as i32)),
            "size" => {
                let (width, height) = (n[0] as i32, n[1] as i32);
                let mut s = screen.lock().unwrap();
                (s.width, s.height, s.pixels) = (width, height, vec![0; (width * height) as usize]);
                drop(s);
                send(Input::Resize { width, height, scale: n[2] as i32, refresh_mhz: 120_000 });
            }
            "close" => send(Input::CloseWindow),
            _ => println!("unknown: {line}"),
        }
    }
    send(Input::Quit);
    pause(200);
}
