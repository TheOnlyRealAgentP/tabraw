#!/usr/bin/env bash
# build-darktable.sh configure|build|install|TARGET : cross-compile darktable for Android against the libraries from build-deps.sh
set -eu
what=${1:-build}; repo=$(cd "$(dirname "$0")/.." && pwd); top=$(dirname "$repo")
work=${DT_WORK:-$top/work}; src=${DT_SRC:-$top/darktable}; vcpkg=${VCPKG_ROOT:-$HOME/gis-native/tools/vcpkg}
t=arm64-android-dt; deps=$work/deps/$t; b=$work/build; out=$work/install
export ANDROID_NDK_HOME=${ANDROID_NDK_HOME:-$HOME/Android/Sdk/ndk/28.2.13676358}
export PATH="$repo/scripts/bin:$HOME/tablet-ports/env/bin:$HOME/tablet-ports/env-gtk/bin:/usr/bin:/bin"; unset CONDA_PREFIX
export PKG_CONFIG_LIBDIR=$deps/lib/pkgconfig:$deps/share/pkgconfig PKG_CONFIG_PATH=
export CCACHE_DIR=$top/../cache/ccache-darktable CCACHE_MAXSIZE=5G CCACHE_NOHASHDIR=1 CCACHE_BASEDIR=$top
map="-ffile-prefix-map=$src=/darktable -ffile-prefix-map=$b=/build -ffile-prefix-map=$deps=/deps -ffile-prefix-map=$ANDROID_NDK_HOME=/ndk"
cc=$(command -v ccache || true)
cap(){ systemd-run --user --scope -q -p MemoryMax=${MEM:-8G} -p MemorySwapMax=1G nice -n 14 "$@"; }
case $what in
configure) mkdir -p "$b"; cap cmake -G Ninja -S "$src" -B "$b" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/ \
  -DCMAKE_TOOLCHAIN_FILE="$vcpkg/scripts/buildsystems/vcpkg.cmake" -DVCPKG_CHAINLOAD_TOOLCHAIN_FILE="$ANDROID_NDK_HOME/build/cmake/android.toolchain.cmake" \
  -DVCPKG_TARGET_TRIPLET=$t -DVCPKG_INSTALLED_DIR="$work/deps" -DVCPKG_MANIFEST_MODE=OFF -DVCPKG_OVERLAY_TRIPLETS="$repo/deps/triplets" -DVCPKG_APPLOCAL_DEPS=OFF \
  -DANDROID_ABI=arm64-v8a -DANDROID_PLATFORM=android-31 -DANDROID_STL=c++_shared -DANDROID_SUPPORT_FLEXIBLE_PAGE_SIZES=ON \
  -DCMAKE_C_FLAGS="$map" -DCMAKE_CXX_FLAGS="$map" ${cc:+-DCMAKE_C_COMPILER_LAUNCHER=$cc -DCMAKE_CXX_COMPILER_LAUNCHER=$cc} \
  -DCMAKE_SHARED_LINKER_FLAGS="-L$deps/lib" -DCMAKE_MODULE_LINKER_FLAGS="-L$deps/lib" -DCMAKE_EXE_LINKER_FLAGS="-L$deps/lib" -DPROJECT_VERSION=5.8.0 -DBINARY_PACKAGE_BUILD=ON -DBUILD_TESTING=OFF -DTESTBUILD_OPENCL_PROGRAMS=OFF \
  -DUSE_COLORD=OFF -DUSE_KWALLET=OFF -DUSE_LIBSECRET=OFF -DUSE_CAMERA_SUPPORT=OFF -DUSE_GMIC=OFF -DUSE_SDL2=OFF -DUSE_PORTMIDI=OFF \
  -DBUILD_PRINT=OFF -DBUILD_CMSTEST=OFF -DUSE_MCP=OFF -DBUILD_RS_IDENTIFY=OFF -DUSE_AI=OFF -DUSE_WAYLAND=OFF -DDONT_USE_INTERNAL_LUA=OFF ${EXTRA:-} ;;
build) cmake "$b" > /dev/null # darktable copies its scripts and settings while configuring
  cap ninja -C "$b" -j${JOBS:-6} -k ${KEEP:-1} ;;
install) DESTDIR=$out cap cmake --install "$b" --strip ;;
*) cap ninja -C "$b" -j${JOBS:-6} "$what" ;;
esac
