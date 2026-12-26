#!/usr/bin/env bash
# fetch.sh : download darktable and vcpkg at the pinned commits, and put the changes on darktable. About 1 GB.
set -eu
. "$(dirname "$0")/common.sh"; mkdir -p "$work"
[ -d "$vcpkg" ] || { git clone -q "$VCPKG_REPO" "$vcpkg"; git -C "$vcpkg" checkout -q "$VCPKG_BASE"; "$vcpkg/bootstrap-vcpkg.sh" -disableMetrics; }
[ -d "$src" ] && { echo "$src exists already; remove it to start again"; exit 0; }
git clone -q --filter=blob:none --no-checkout "$DARKTABLE_REPO" "$src"; git -C "$src" checkout -q "$DARKTABLE_BASE"
git -C "$src" submodule -q update --init --recursive --filter=blob:none
for p in "$repo"/patches/*.patch; do echo "$p"; git -C "$src" apply --index --binary --whitespace=nowarn "$p"; done
echo "ready: $src"
