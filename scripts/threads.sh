#!/usr/bin/env bash
# threads.sh [NAME]: all threads of the last crash of the test build on the emulator, with function names. NAME: only threads that contain it.
A="adb -s ${SERIAL:-emulator-5586}"; w=~/tablet-ports/darktable/work; S=$(ls -d ~/Android/Sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin)
T=$($A shell su 0 ls -t /data/tombstones | grep -v pb | head -1 | tr -d '\r'); $A shell su 0 cat "/data/tombstones/$T" > $w/tomb.txt
grep -aE ", name: |#[0-9]+ pc .*/lib/arm64/" $w/tomb.txt | sed -E 's#/data/app/[^ ]*/lib/arm64/##' | while read -r a b c d rest; do case $a in
  \#*) [ -n "$on" ] || continue; n=$((n+1)); [ $n -le ${N:-14} ] || continue; f=$w/deps/arm64-android-dt/lib/$d; [ -f "$f" ] || f=$w/deps/arm64-android-dt/lib/${d%_*.so}.so
    case $d in libdt_*) f=$w/build/usr/lib/darktable/$(awk -v l="$d" '$2==l{print $1}' $w/stage/run/plugins.txt);; libdarktable*) f=$w/build/usr/bin/$d;; libtabraw.so) f=$w/rust/aarch64-linux-android/release/$d;; esac
    echo "   $a $d $($S/llvm-symbolizer -Cfe "$f" "0x$c" 2>/dev/null | head -2 | paste -sd' ' | sed 's#/[^ ]*/##' | cut -c1-130)";;
  *) l="$c $d $rest"; case "$l" in *"${1:-}"*) on=1; echo "$l" | cut -c1-60;; *) on=;; esac; n=0;; esac; done
