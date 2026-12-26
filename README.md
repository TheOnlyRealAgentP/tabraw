# TabRaw: darktable on Android tablets (unofficial build)

The whole darktable desktop program for camera raw files, as an Android app.
Not made, endorsed or supported by the darktable project. darktable itself: https://www.darktable.org

Built from darktable 5.8.0. Its source is not copied into this repository: `scripts/fetch.sh` downloads it at the exact
commit in [versions.env](versions.env), and everything changed for Android is in [patches/](patches).

![A raw photo in the darkroom](docs/images/darkroom.jpg)

*The darkroom on an emulated 11-inch tablet. All pictures are real screenshots.*

## What is in it

The light table with ratings, tags, filters and collections, the darkroom with all its modules and masks, the map, the
slide show, styles, presets, and export to JPEG, PNG, TIFF, WebP, AVIF, JPEG XL, JPEG 2000, OpenEXR and PDF. Edits go into
`.xmp` files next to the photos, so a library can move between a tablet and a computer.

Added for tablets:

| | |
|---|---|
| One finger | A mouse: sliders, curves, masks. A swipe scrolls panels, lists and thumbnails. Holding still is a right click |
| Two fingers | Zoom and move the photo |
| S Pen | Pressure and tilt for masks |
| Keyboard, mouse, trackpad | All of darktable's shortcuts; smooth scrolling and pinch |
| Panels and lists | Wider, with rows a finger can hit. Toolbars that don't fit can be swiped |
| Share | Photos come in from other apps, and exports go out to them. The gallery sees exports at once |
| Leaving the app | Edits and settings are saved first, because Android can end an app that is out of sight |

Not in it: cameras connected by USB, printing, HEIF export (opening HEIF works), compressed look-up tables (they need G'MIC), and MIDI controllers.
Processing on the graphics chip is there but switched off, as it isn't tested on real tablets yet.
Keep the app on the screen during a long export; it keeps the screen on by itself.

## Install it

Download the APK from the Releases page on the tablet and tap it. It needs a 64-bit ARM tablet with Android 12 or later,
and works best with 8 GB of memory and a screen of 10 inches or more.

## Build it

```bash
scripts/fetch.sh                        # darktable and vcpkg, about 1 GB
scripts/build-deps.sh                   # GTK and about 100 other libraries for Android
scripts/build-darktable.sh configure
scripts/build-darktable.sh build
scripts/build-server.sh                 # the display server, in Rust
scripts/package.sh                      # APK; "bundle" for Google Play
```

It needs Linux with cmake, ninja, ccache, meson, gettext, glib's tools, Java 21, the Android SDK with the NDK in
`versions.env`, and Rust with `cargo-ndk`. [How it works](docs/how-it-works.md) explains the parts with their code.

## Credits and license

darktable is made by the [darktable developers](https://www.darktable.org), and does all the real work here. The display
server is built on [Smithay](https://github.com/Smithay/smithay). GTK, GLib and the other libraries come through
[vcpkg](https://github.com/microsoft/vcpkg). The Android port is by Harrison Stewart.

GPL-3.0-or-later, like darktable.
