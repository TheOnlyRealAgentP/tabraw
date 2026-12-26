#!/usr/bin/env bash
# Build the Android libraries in deps/vcpkg.json. Extra arguments go to vcpkg (e.g. --dry-run).
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd); work=${DT_WORK:-$(dirname "$repo")/work}; vcpkg=${VCPKG_ROOT:-$HOME/gis-native/tools/vcpkg}
export ANDROID_NDK_HOME=${ANDROID_NDK_HOME:-$HOME/Android/Sdk/ndk/28.2.13676358} VCPKG_DISABLE_METRICS=1
export PATH="$HOME/tablet-ports/env/bin:$HOME/tablet-ports/env-gtk/bin:$PATH" VCPKG_MAX_CONCURRENCY=${JOBS:-6}; unset CONDA_PREFIX
export VCPKG_DEFAULT_BINARY_CACHE=$work/cache; mkdir -p "$VCPKG_DEFAULT_BINARY_CACHE"
exec systemd-run --user --scope -q -p MemoryMax=${MEM:-7G} -p MemorySwapMax=1G nice -n 15 "$vcpkg/vcpkg" install \
  --triplet arm64-android-dt --host-triplet x64-linux --x-manifest-root="$repo/deps" --x-install-root="$work/deps" \
  --x-buildtrees-root="$work/buildtrees" --x-packages-root="$work/packages" \
  --overlay-triplets="$repo/deps/triplets" --overlay-ports="$repo/deps/ports" --allow-unsupported --keep-going "$@"
