//! The Android side: draws into the activity's surface, passes on what the user does, and starts the program.
//! The Java half is `Native.java`; events come in on Android's main thread and only get queued here.

use crate::{Canvas, Config, Cursor, Host, Input, Phase, Rect, Sender, start};
use jni::objects::{GlobalRef, JClass, JObject, JObjectArray, JString, JValue};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{JNIEnv, JavaVM};
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::{BufRead, BufReader};
use std::os::fd::FromRawFd;
use std::ptr::null_mut;
use std::sync::Mutex;

static SENDER: Mutex<Option<Sender>> = Mutex::new(None);
static SURFACE: Mutex<Option<Surface>> = Mutex::new(None);

static ACTIVITY: Mutex<Option<Activity>> = Mutex::new(None);

struct Surface(*mut ndk_sys::ANativeWindow);
// The window counts its references and may be used from any thread; the mutex keeps it to one at a time.
unsafe impl Send for Surface {}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { ndk_sys::ANativeWindow_release(self.0) }
    }
}

#[derive(Clone)]
struct Activity {
    vm: std::sync::Arc<JavaVM>,
    class: GlobalRef,
}
impl Activity {
    /// Calls a static method of `Native`. A Java exception is logged, not passed on.
    fn call(&self, name: &str, signature: &str, args: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<Vec<jni::objects::JValueOwned<'static>>>) {
        let Ok(mut env) = self.vm.attach_current_thread_permanently() else { return };
        let done = (|| {
            let args = args(&mut env)?;
            let args: Vec<JValue> = args.iter().map(|a| a.borrow()).collect();
            let class = unsafe { JClass::from_raw(self.class.as_obj().as_raw()) };
            env.call_static_method(&class, name, signature, &args).map(|_| ())
        })();
        if done.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
    }
    /// The same with one text or list that only lives for the call.
    fn call_object(&self, name: &str, signature: &str, numbers: &[jint], object: impl for<'a> FnOnce(&mut JNIEnv<'a>) -> jni::errors::Result<JObject<'a>>) {
        let Ok(mut env) = self.vm.attach_current_thread_permanently() else { return };
        let class = unsafe { JClass::from_raw(self.class.as_obj().as_raw()) };
        let done = env.with_local_frame(8, |env| -> jni::errors::Result<()> {
            let object = object(env)?;
            let mut args = vec![JValue::Object(&object)];
            args.extend(numbers.iter().map(|n| JValue::Int(*n)));
            env.call_static_method(&class, name, signature, &args).map(|_| ())
        });
        if done.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
    }
}

impl Host for Activity {
    fn present(&mut self, dirty: Rect, draw: &mut dyn FnMut(Canvas<'_>, Rect)) {
        let surface = SURFACE.lock().unwrap();
        let Some(Surface(window)) = &*surface else { return };
        let mut area = ndk_sys::ARect { left: dirty.x0, top: dirty.y0, right: dirty.x1, bottom: dirty.y1 };
        unsafe {
            let mut buffer: ndk_sys::ANativeWindow_Buffer = std::mem::zeroed();
            // The system widens the area when this buffer is a new one.
            if ndk_sys::ANativeWindow_lock(*window, &mut buffer, &mut area) != 0 {
                return;
            }
            let (width, height, stride) = (buffer.width, buffer.height, buffer.stride as usize);
            if !buffer.bits.is_null() && width > 0 && height > 0 {
                let pixels = std::slice::from_raw_parts_mut(buffer.bits.cast::<u32>(), stride * height as usize);
                let area = Rect { x0: area.left.max(0), y0: area.top.max(0), x1: area.right.min(width), y1: area.bottom.min(height) };
                draw(Canvas { pixels, width, height, stride }, area);
            }
            ndk_sys::ANativeWindow_unlockAndPost(*window);
        }
    }
    fn keyboard(&mut self, show: bool, digits: bool) {
        self.call("onKeyboard", "(ZZ)V", |_| Ok(vec![jni::objects::JValueGen::Bool(show as jboolean), jni::objects::JValueGen::Bool(digits as jboolean)]));
    }
    fn clipboard(&mut self, text: String) {
        self.call_object("onClipboard", "(Ljava/lang/String;)V", &[], |env| Ok(env.new_string(text)?.into()));
    }
    fn cursor(&mut self, cursor: Cursor) {
        let (kind, width, height, x, y, pixels) = match cursor {
            Cursor::Hidden => (0, 0, 0, 0, 0, vec![]),
            Cursor::Default => (1, 0, 0, 0, 0, vec![]),
            Cursor::Image { width, height, x, y, pixels } => (2, width, height, x, y, pixels),
        };
        self.call_object("onCursor", "([IIIIII)V", &[kind, width, height, x, y], |env| {
            // Android wants ARGB in an int, the server has RGBA bytes.
            let argb: Vec<jint> = pixels.iter().map(|p| (p & 0xff00_ff00 | (p & 0xff) << 16 | (p >> 16) & 0xff) as jint).collect();
            let array = env.new_int_array(argb.len() as jint)?;
            env.set_int_array_region(&array, 0, &argb)?;
            Ok(array.into())
        });
    }
    fn title(&mut self, title: String) {
        self.call_object("onTitle", "(Ljava/lang/String;)V", &[], |env| Ok(env.new_string(title)?.into()));
    }
    fn finished(&mut self) {
        self.call("onFinished", "()V", |_| Ok(vec![]));
    }
}

fn phase(what: jint) -> Phase {
    match what {
        0 => Phase::Start,
        1 => Phase::Move,
        _ => Phase::End,
    }
}

fn send(input: Input) {
    if let Some(tx) = &*SENDER.lock().unwrap() {
        let _ = tx.send(input);
    }
}

fn log(level: c_int, text: &str) {
    let text = CString::new(text.replace('\0', " ")).unwrap_or_default();
    unsafe { ndk_sys::__android_log_write(level, c"tabraw".as_ptr(), text.as_ptr()) };
}

/// What the program prints goes to Android's log.
fn log_output() {
    let mut fds = [0; 2];
    unsafe {
        if libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return;
        }
        libc::dup2(fds[1], 1);
        libc::dup2(fds[1], 2);
        libc::close(fds[1]);
    }
    let reader = BufReader::new(unsafe { std::fs::File::from_raw_fd(fds[0]) });
    let _ = std::thread::Builder::new().name("output".into()).spawn(move || {
        for line in reader.split(b'\n').map_while(Result::ok) {
            log(4, &String::from_utf8_lossy(&line));
        }
    });
}

macro_rules! native {
    ($name:ident($($arg:ident: $t:ty),*) $body:block) => {
        #[unsafe(no_mangle)]
        pub extern "system" fn $name(_env: JNIEnv, _class: JClass, $($arg: $t),*) $body
    };
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_theonlyrealagentp_tabraw_Native_setenv(mut env: JNIEnv, _class: JClass, name: JString, value: JString) {
    if let (Ok(name), Ok(value)) = (env.get_string(&name).map(String::from), env.get_string(&value).map(String::from)) {
        // Only called before the server and the program start their threads.
        unsafe { std::env::set_var(name, value) }
    }
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_io_github_theonlyrealagentp_tabraw_Native_startServer<'a>(
    mut env: JNIEnv<'a>, class: JClass<'a>, socket: JString<'a>, width: jint, height: jint, scale: jint, mm_x: jint, mm_y: jint, refresh_mhz: jint,
) -> jboolean {
    let mut sender = SENDER.lock().unwrap();
    if sender.is_some() {
        return 1;
    }
    log_output();
    std::panic::set_hook(Box::new(|p| log(6, &format!("{p}"))));
    let host = (|| Ok::<_, jni::errors::Error>((env.get_string(&socket)?.into(), Activity { vm: std::sync::Arc::new(env.get_java_vm()?), class: env.new_global_ref(&class)? })))();
    let Ok((socket, host)) = host else { return 0 };
    *ACTIVITY.lock().unwrap() = Some(host.clone());
    match start(Config { socket, width, height, scale, physical: (mm_x, mm_y), refresh_mhz }, Box::new(host)) {
        Ok(tx) => *sender = Some(tx),
        Err(e) => {
            log(6, &format!("The display server did not start: {e}"));
            return 0;
        }
    }
    1
}

/// Loads a program that was built as a library and runs its `main` on this thread until it ends.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_theonlyrealagentp_tabraw_Native_run<'a>(
    mut env: JNIEnv<'a>, _class: JClass<'a>, library: JString<'a>, args: JObjectArray<'a>,
) -> jint {
    let text = |env: &mut JNIEnv<'a>, s: &JString<'a>| env.get_string(s).ok().and_then(|s| CString::new(String::from(s)).ok());
    let Some(library) = text(&mut env, &library) else { return -1 };
    let mut list = Vec::new();
    for i in 0..env.get_array_length(&args).unwrap_or(0) {
        let Ok(arg) = env.get_object_array_element(&args, i) else { return -1 };
        list.extend(text(&mut env, &JString::from(arg)));
    }
    // The program may keep pointers into its arguments, so they are never freed.
    let mut argv: Vec<*mut c_char> = list.into_iter().map(CString::into_raw).collect();
    let argc = argv.len() as c_int;
    argv.push(null_mut());
    unsafe {
        let handle = libc::dlopen(library.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL);
        let main = if handle.is_null() { null_mut() } else { libc::dlsym(handle, c"main".as_ptr()) };
        if main.is_null() {
            let error = libc::dlerror();
            log(6, &if error.is_null() { "no main()".into() } else { CStr::from_ptr(error).to_string_lossy() });
            return -1;
        }
        let main: extern "C" fn(c_int, *mut *mut c_char) -> c_int = std::mem::transmute(main);
        main(argc, argv.leak().as_mut_ptr())
    }
}

/// Opens pictures or a folder in the program, which does it when it is ready. False while the program is still being loaded.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_theonlyrealagentp_tabraw_Native_open(mut env: JNIEnv, _class: JClass, paths: JObjectArray) -> jboolean {
    type Open = extern "C" fn(*const *const c_char, c_int);
    let Some(open) = symbol(c"libdarktable.so", c"dt_android_open") else { return 0 };
    let open: Open = unsafe { std::mem::transmute(open) };
    let mut list = Vec::new();
    for i in 0..env.get_array_length(&paths).unwrap_or(0) {
        let Ok(path) = env.get_object_array_element(&paths, i) else { return 1 };
        let path = JString::from(path);
        list.extend(env.get_string(&path).ok().and_then(|s| CString::new(String::from(s)).ok()));
        let _ = env.delete_local_ref(path);
    }
    let pointers: Vec<*const c_char> = list.iter().map(|p| p.as_ptr()).collect();
    open(pointers.as_ptr(), pointers.len() as c_int);
    1
}

static STORAGE: Mutex<Option<&'static CStr>> = Mutex::new(None);

/// Where photos are, a line with name, tab and path each; nothing without access to all files.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_theonlyrealagentp_tabraw_Native_storage(mut env: JNIEnv, _class: JClass, places: JString) {
    let new = env.get_string(&places).ok().and_then(|s| CString::new(String::from(s)).ok()).filter(|s| !s.is_empty());
    let mut now = STORAGE.lock().unwrap();
    // The program may still hold the last text, so it is never freed. It only changes with a memory card or a permission.
    if now.as_deref() != new.as_deref() {
        *now = new.map(|s| &*Box::leak(s.into_boxed_c_str()));
    }
}

/// For the program: the text from above, or null.
#[unsafe(no_mangle)]
pub extern "C" fn tabraw_storage() -> *const c_char {
    STORAGE.lock().unwrap().map_or(std::ptr::null(), |s| s.as_ptr())
}

/// For the program: lets the user choose photos in Android's own window.
#[unsafe(no_mangle)]
pub extern "C" fn tabraw_pick() {
    if let Some(a) = &*ACTIVITY.lock().unwrap() {
        a.call("onPick", "()V", |_| Ok(vec![]));
    }
}

/// Something in a library that the program has loaded.
fn symbol(library: &CStr, name: &CStr) -> Option<*mut c_void> {
    unsafe {
        let handle = libc::dlopen(library.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD);
        let found = if handle.is_null() { null_mut() } else { libc::dlsym(handle, name.as_ptr()) };
        (!found.is_null()).then_some(found)
    }
}

/// For the program: whether there is work the user waits for.
#[unsafe(no_mangle)]
pub extern "C" fn tabraw_busy(busy: c_int) {
    if let Some(a) = &*ACTIVITY.lock().unwrap() {
        a.call("onBusy", "(Z)V", |_| Ok(vec![jni::objects::JValueGen::Bool((busy != 0) as jboolean)]));
    }
}

/// For the program: a picture was saved here.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabraw_saved(path: *const c_char) {
    let path = unsafe { CStr::from_ptr(path) }.to_string_lossy();
    if let Some(a) = &*ACTIVITY.lock().unwrap() {
        a.call_object("onSaved", "(Ljava/lang/String;)V", &[], |env| Ok(env.new_string(path)?.into()));
    }
}

/// For the program: what is under the pointer, see [`crate::fingers::set_under`].
#[unsafe(no_mangle)]
pub extern "C" fn tabraw_under(kinds: c_int, step_x: f64, step_y: f64) {
    crate::fingers::set_under(kinds, step_x, step_y);
}

/// For the program: whether the user's last action was with a finger.
#[unsafe(no_mangle)]
pub extern "C" fn tabraw_by_finger() -> c_int {
    crate::fingers::by_finger().into()
}

/// For the program: opens a web page or folder in another app.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabraw_open_uri(uri: *const c_char) {
    let uri = unsafe { CStr::from_ptr(uri) }.to_string_lossy();
    if let Some(a) = &*ACTIVITY.lock().unwrap() {
        a.call_object("onOpenUri", "(Ljava/lang/String;)V", &[], |env| Ok(env.new_string(uri)?.into()));
    }
}

/// For the program: hands files to Android's share sheet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tabraw_share(paths: *const *const c_char, count: c_int) {
    let paths: Vec<String> = (0..count as usize).map(|i| unsafe { CStr::from_ptr(*paths.add(i)) }.to_string_lossy().into_owned()).collect();
    if let Some(a) = &*ACTIVITY.lock().unwrap() {
        a.call_object("onShare", "([Ljava/lang/String;)V", &[], |env| {
            let list = env.new_object_array(count, "java/lang/String", JObject::null())?;
            for (i, p) in paths.iter().enumerate() {
                let p = env.new_string(p)?;
                env.set_object_array_element(&list, i as jint, &p)?;
                env.delete_local_ref(p)?;
            }
            Ok(list.into())
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_theonlyrealagentp_tabraw_Native_setSurface(env: JNIEnv, _class: JClass, surface: JObject) {
    let new = if surface.is_null() {
        None
    } else {
        let window = unsafe { ndk_sys::ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast()) };
        // RGBA, at the size of the view.
        (!window.is_null()).then(|| {
            unsafe { ndk_sys::ANativeWindow_setBuffersGeometry(window, 0, 0, 1) };
            Surface(window)
        })
    };
    let visible = new.is_some();
    // Waits for a frame that is being drawn, as Android takes the surface away right after this.
    *SURFACE.lock().unwrap() = new;
    send(Input::Visible(visible));
    if !visible {
        // Android may end the app without a word from now on: let the program write everything to disk.
        if let Some(save) = symbol(c"libdarktable.so", c"dt_android_background") {
            unsafe { std::mem::transmute::<*mut c_void, extern "C" fn()>(save)() }
        }
    }
}

native!(Java_io_github_theonlyrealagentp_tabraw_Native_resize(width: jint, height: jint, scale: jint, refresh_mhz: jint) {
    send(Input::Resize { width, height, scale, refresh_mhz })
});
// `what`: 0 down, 1 move, 2 up, 3 end of a group of events, 4 cancel.
native!(Java_io_github_theonlyrealagentp_tabraw_Native_touch(what: jint, id: jint, x: jfloat, y: jfloat, time: jlong) {
    let (x, y, time) = (x as f64, y as f64, time as u32);
    send(match what {
        0 => Input::TouchDown { id, x, y, time },
        1 => Input::TouchMove { id, x, y, time },
        2 => Input::TouchUp { id, time },
        3 => Input::TouchFrame,
        _ => Input::TouchCancel,
    })
});
// Android gives the tilt from upright and the direction the pen leans to, in radians.
native!(Java_io_github_theonlyrealagentp_tabraw_Native_pen(x: jfloat, y: jfloat, pressure: jfloat, tilt: jfloat, direction: jfloat, flags: jint, time: jlong) {
    let (lean, turn) = (f64::from(tilt).tan(), f64::from(direction));
    let tilt = ((lean * turn.sin()).atan().to_degrees(), (-lean * turn.cos()).atan().to_degrees());
    send(Input::Pen {
        x: x as f64, y: y as f64, pressure: (pressure as f64).clamp(0.0, 1.0), tilt,
        down: flags & 1 != 0, button: flags & 2 != 0, eraser: flags & 4 != 0, time: time as u32,
    })
});
native!(Java_io_github_theonlyrealagentp_tabraw_Native_penOut(time: jlong) { send(Input::PenOut { time: time as u32 }) });
native!(Java_io_github_theonlyrealagentp_tabraw_Native_pointerMove(x: jfloat, y: jfloat, time: jlong) {
    send(Input::PointerMove { x: x as f64, y: y as f64, time: time as u32 })
});
native!(Java_io_github_theonlyrealagentp_tabraw_Native_pointerButton(button: jint, pressed: jboolean, time: jlong) {
    send(Input::PointerButton { button: button as u32, pressed: pressed != 0, time: time as u32 })
});
native!(Java_io_github_theonlyrealagentp_tabraw_Native_pointerScroll(x: jfloat, y: jfloat, time: jlong) {
    send(Input::PointerScroll { x: x as f64, y: y as f64, time: time as u32 })
});
native!(Java_io_github_theonlyrealagentp_tabraw_Native_padScroll(what: jint, x: jfloat, y: jfloat, time: jlong) {
    send(Input::PadScroll { phase: phase(what), x: x as f64, y: y as f64, time: time as u32 })
});
native!(Java_io_github_theonlyrealagentp_tabraw_Native_padPinch(what: jint, scale: jfloat, time: jlong) {
    send(Input::PadPinch { phase: phase(what), scale: scale as f64, time: time as u32 })
});
native!(Java_io_github_theonlyrealagentp_tabraw_Native_pointerLeave() { send(Input::PointerLeave) });
native!(Java_io_github_theonlyrealagentp_tabraw_Native_key(code: jint, pressed: jboolean, time: jlong) {
    send(Input::Key { code: code as u32, pressed: pressed != 0, time: time as u32 })
});
native!(Java_io_github_theonlyrealagentp_tabraw_Native_covered(height: jint) { send(Input::Covered(height)) });
native!(Java_io_github_theonlyrealagentp_tabraw_Native_closeWindow() { send(Input::CloseWindow) });

/// `what`: 0 typed, 1 still being composed, 2 on the clipboard.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_theonlyrealagentp_tabraw_Native_text(mut env: JNIEnv, _class: JClass, what: jint, text: JString) {
    let Ok(text) = env.get_string(&text).map(String::from) else { return };
    send(match what {
        0 => Input::Text(text),
        1 => Input::Composing(text),
        _ => Input::Clipboard(text),
    })
}
