#!/usr/bin/env bash
# Build the display server (app/rust) for Android.
set -eu
. "$(dirname "$0")/common.sh"
export CARGO_TARGET_DIR=$work/rust PATH="$HOME/.cargo/bin:$PATH"
export RUSTFLAGS="-L $work/deps/arm64-android-dt/lib -C link-arg=-Wl,-z,max-page-size=16384 --remap-path-prefix=$repo=/tabraw --remap-path-prefix=$HOME/.cargo=/cargo"
cd "$repo/app/rust"; exec nice cargo ndk -t arm64-v8a -P 31 build --release -j${JOBS:-4}
