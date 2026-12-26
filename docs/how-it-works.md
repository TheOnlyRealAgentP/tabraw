# How it works

darktable draws its windows with GTK, and GTK for Android needs a newer GTK than darktable uses. But GTK can speak
Wayland, the display language of Linux desktops. So the app brings a small Wayland display server of its own, and
darktable runs on it unchanged, as if on a desktop.

```
 Android ──touch, pen, keys──► display server (Rust, app/rust) ◄──Wayland socket──► GTK ──► darktable (C)
    ▲                                   │                                                      │
    └────────── picture ────────────────┘            share, gallery, links ◄── common/android.h┘
```

Both sides live in one process. darktable is built as a library, and its `main` runs on a thread with a large stack.

## 1. Fingers for a program made for a mouse

darktable's sliders, curves and masks only know a mouse. The server turns one finger into one, and a swipe into the
scrolling of a trackpad. Which of the two it is depends on what lies under the finger, and only the program knows that.
So darktable answers each movement of the pointer with what is there:

```c
// src/common/android.h
DT_ANDROID_UNDER_VERTICAL = 1 << 0,   // swiping up and down scrolls it
```

The server decides once the finger has moved a little. A finger that has rested for a moment drags, even in a list:

```rust
// app/rust/src/fingers.rs
if held < GRIP && swipes(by, &under) {
```

GTK tells every window around the one under the finger that it was entered, from the outside in. Only the last one counts,
or every swipe in a new place would be judged by the main window:

```c
// darktable: src/gui/gtk.c
const gboolean enters = event->type == GDK_ENTER_NOTIFY
                        && event->crossing.detail != GDK_NOTIFY_VIRTUAL
                        && event->crossing.detail != GDK_NOTIFY_NONLINEAR_VIRTUAL;
```

Two fingers become the pinch of a trackpad, which darktable already uses for zooming. Its filter against noisy trackpads
would swallow slow fingers, so it is off here, and the photo stays exactly under them.

### Quitting and starting again

`exit()` cleans up C++ objects that Android's own drawing threads still use, and the app would "stop" each time somebody
quits. So darktable's `main` returns to Java, which ends the process. When darktable wants to start again, for another
library, it returns 75, and a small activity in a process of its own starts it.

## 2. Drawing only what changed

GTK says which part of a window is new. The server copies only that part to the screen, on the processor: a slider moves
a few thousand pixels, not all five million.

### The graphics chip

darktable can develop photos with OpenCL, which ARM's drivers have. Each module was run on the same photo with and
without it, and the pictures compared. The ones that failed, differed or were slower stay on the processor:

```c
// darktable: src/common/opencl.c
#define DT_OPENCL_ANDROID_AVOID "bilat,filmicrgb,hazeremoval,highpass,nlmeans,soften"
```

ARM's compiler can't index a vector with a variable, so one of darktable's programs is written out by component.
Drivers differ from tablet to tablet, and one that crashes takes the app with it. So OpenCL only starts by itself on the
chips it was tested on, and after three starts that never finished it is left alone until the next version:

```c
static gboolean _opencl_android_guard_begin(void)
```

## 3. Leaving the app

Android may end an app that is out of sight, at any time and without asking. darktable saves its settings when it is
closed properly, which then never happens. When the window goes away, the app asks it to save at once:

```c
// src/common/darktable.c
G_MODULE_EXPORT void dt_android_background(void)
```

Settings are written to a new file that replaces the old one, so an end in the middle can't leave half a file.

## 4. Photos without access to all files

Without that permission the app can't look into folders. The import window then opens Android's picker, and the chosen
photos are copied to `Documents/TabRaw`, on a thread of their own so that the app keeps answering:

```java
// app/android: MainActivity.java
Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*")
```

An `.xmp` file next to a photo comes along if it was chosen too. One photo opens in the darkroom, several become a film roll.

## 5. Libraries

`deps/vcpkg.json` lists them, `deps/ports` has the ones that needed a change for Android, each as small as possible.
Android loads libraries only from one folder, so darktable's 160 plug-ins get flat names, and a list says which is which.

## 6. Tests

```bash
scripts/turn.sh server                      # build what changed and start it on the emulator
scripts/starts.sh 10                        # start it ten times
tests/touch.sh 2560 1600 60 1200,700,1000,550 1400,800,1600,950      # a pinch with two fingers
tests/make_dng.py picture.png test.dng      # a raw photo to test with
SERIAL=emulator-5554 tests/torture.sh io.github.theonlyrealagentp.tabraw io.github.theonlyrealagentp.tabraw.SetupActivity
```

After a crash, `scripts/where.sh crash` shows where it happened, with function names.
