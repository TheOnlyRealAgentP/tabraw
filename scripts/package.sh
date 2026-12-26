#!/usr/bin/env bash
# package.sh [apk|bundle] : gather the libraries and data, and build the Android package.
# DEBUGGABLE=true for a test build. TAB_KEYSTORE, TAB_KEY_ALIAS and TAB_KEYSTORE_PASSWORD sign it; without them the debug key does.
set -eu
what=${1:-apk}; repo=$(cd "$(dirname "$0")/.." && pwd); top=$(dirname "$repo"); work=${DT_WORK:-$top/work}
deps=$work/deps/arm64-android-dt; b=$work/build/usr; stage=$work/stage; sysroot=${SYSROOT:-/usr}
ndk=${ANDROID_NDK_HOME:-$HOME/Android/Sdk/ndk/28.2.13676358}; bin=$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin
export JAVA_HOME=${JAVA_HOME:-$(ls -d ~/.local/share/jdk/jdk-21* | head -1)} ANDROID_HOME=${ANDROID_HOME:-$HOME/Android/Sdk}
export PATH="$HOME/tablet-ports/env/bin:$HOME/tablet-ports/env-gtk/bin:/usr/bin:/bin"
rm -rf "$stage"; mkdir -p "$stage/lib/arm64-v8a" "$stage/assets" "$stage/run/share"; l=$stage/lib/arm64-v8a; r=$stage/run

# The icon loader for SVG pictures, which the librsvg port leaves out.
$bin/aarch64-linux-android31-clang -shared -fPIC -O2 -DGDK_PIXBUF_ENABLE_BACKEND -DPACKAGE_VERSION='"2.40"' -I"$repo/scripts/empty" -I"$deps/include/librsvg-2.0" -I"$deps/include/librsvg-2.0/librsvg" \
  -I"$deps/include/gdk-pixbuf-2.0" -I"$deps/include/glib-2.0" -I"$deps/lib/glib-2.0/include" -I"$deps/include/cairo" -I"$deps/include" \
  $(ls "$work"/buildtrees/librsvg/src/*/gdk-pixbuf-loader/io-svg.c | head -1) -o "$l/libpixbufloader-svg.so" -L"$deps/lib" -lrsvg-2 -lgdk_pixbuf-2.0 -lgobject-2.0 -lglib-2.0 -Wl,-z,max-page-size=16384

python3 -I "$repo/scripts/stage.py" "$b" "$deps" "$work/rust/aarch64-linux-android/release/libtabraw.so" "$ndk" "$stage"

cp -rL "$b/share/darktable" "$b/share/locale" "$r/share/"; find "$r/share" -name CMakeFiles -prune -exec rm -r {} +; find "$r/share" -name "*.cmake" -delete
for d in "$deps/share/locale"/*/; do n=$(basename "$d"); [ -d "$r/share/locale/$n" ] && cp -rL "$d" "$r/share/locale/"; done; find "$r/share/locale" -name "iso_3166*" -delete -o -name "iso_639_[35]*" -delete
cp -r "$deps/share/lensfun" "$r/share/"; mkdir -p "$r/share/glib-2.0/schemas" "$r/share/mime" "$r/share/icons/hicolor"
glib-compile-schemas --targetdir="$r/share/glib-2.0/schemas" "$deps/share/glib-2.0/schemas"
[ -d "$deps/share/iso-codes" ] && { mkdir -p "$r/share/iso-codes"; cp -rL "$deps/share/iso-codes/json" "$r/share/iso-codes/" 2>/dev/null || true; }
cp "$sysroot/share/mime/mime.cache" "$r/share/mime/"; cp "$sysroot/share/icons/hicolor/index.theme" "$r/share/icons/hicolor/"
mkdir -p "$r/share/icons/Adwaita"; cp -rL "$sysroot/share/icons/Adwaita"/{index.theme,symbolic,scalable,16x16} "$r/share/icons/Adwaita/"
python3 -I "$repo/scripts/cursors.py" "$sysroot/share/icons/Adwaita/cursors" "$r/share/icons/Adwaita/cursors"
cp -rL "$sysroot/share/X11/xkb" "$r/xkb"; rm -rf "$r/xkb/geometry"; cp "$repo/scripts/fonts.conf" "$r/"
find "$r" -type l -print -exec false {} + || { echo "links can't go into the package"; exit 1; }
(cd "$r" && find . -type f | LC_ALL=C sort | TZ=UTC zip -q -X -9 -@ "$stage/assets/runtime.zip"); du -sh "$l" "$stage/assets/runtime.zip"

cd "$repo/app/android"; out=app/build; rm -rf $out/outputs $out/intermediates/incremental/packageRelease
[ "$what" = bundle ] && task=bundleRelease || task=assembleRelease
systemd-run --user --scope -q -p MemoryMax=5G -p MemorySwapMax=1G nice -n 10 sh ./gradlew -q --no-daemon $task -PtabStage="$stage" -PtabVersionCode="${VERSION_CODE:-1}" -PtabVersionName="${VERSION_NAME:-5.8.0.1}" -PtabDebuggable="${DEBUGGABLE:-false}"
ls -la $out/outputs/*/release/*.a?b $out/outputs/*/release/*.apk 2>/dev/null || true
