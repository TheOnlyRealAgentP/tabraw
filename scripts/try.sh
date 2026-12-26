#!/usr/bin/env bash
# try.sh [SECONDS] [am start arguments]: install the test build on the emulator, start it, show its log
. "$(dirname "$0")/common.sh"
w=${1:-20}; shift || true
$A install -r "$repo"/app/android/app/build/outputs/apk/release/app-release.apk | tail -1; $A shell appops set $P MANAGE_EXTERNAL_STORAGE allow
$A shell am force-stop $P; $A logcat -c; $A shell am start -n $P/.SetupActivity "$@" | tail -1; sleep $w; $A exec-out screencap -p > "$work/screen.png"
echo "pid: $($A shell pidof $P)"; $A logcat -d -s tabraw AndroidRuntime DEBUG libc linker | grep -v s_glBind | tail -${LINES_:-40} | cut -c1-240
