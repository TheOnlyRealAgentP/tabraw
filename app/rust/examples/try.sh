#!/bin/bash
# try.sh OUT WIDTHxHEIGHT SCALE PROGRAM... < script : a GTK program inside the display server on this computer, kept away from the real desktop
here=$(cd "$(dirname "$0")/.." && pwd); w=~/tablet-ports/darktable/work; out=$1; size=$2; scale=$3; shift 3; mkdir -p "$out" "$w/try/home"
export PATH=~/.cargo/bin:$PATH CARGO_TARGET_DIR=$w/rust RUSTFLAGS="-L $w/hostlib"; (cd "$here" && cargo build -q --example host) || exit 1
export XDG_RUNTIME_DIR=$(mktemp -d "$w/try/run.XXXX"); chmod 700 "$XDG_RUNTIME_DIR"; mkfifo "$XDG_RUNTIME_DIR/in"
"$w/rust/debug/examples/host" tab-0 $size $scale "$out" < "$XDG_RUNTIME_DIR/in" & H=$!; exec 3> "$XDG_RUNTIME_DIR/in"; sleep 1
env -u DISPLAY -u DBUS_SESSION_BUS_ADDRESS HOME=$w/try/home WAYLAND_DISPLAY=tab-0 GDK_BACKEND=wayland GTK_IM_MODULE=wayland GIO_USE_VFS=local GSETTINGS_BACKEND=memory NO_AT_BRIDGE=1 dbus-run-session -- "$@" > "$out/program.log" 2>&1 & P=$!
cat >&3; exec 3>&-; wait $H; kill $P 2>/dev/null; wait $P 2>/dev/null; rm -r "$XDG_RUNTIME_DIR"
