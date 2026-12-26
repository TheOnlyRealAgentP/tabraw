#!/usr/bin/env bash
# where.sh [crash]: end the running test build on the emulator and show what its darktable thread was doing, with function names.
# With "crash": the last crash instead.
A="adb -s ${SERIAL:-emulator-5586}"; P=io.github.theonlyrealagentp.tabraw; w=~/tablet-ports/darktable/work
S=$(ls -d ~/Android/Sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin)
if [ "${1:-}" != crash ]; then $A logcat -b crash -c; p=$($A shell pidof $P); t=$($A shell ps -T -p $p -o TID,CMD | awk '$2=="darktable"{print $1;exit}'); $A shell su 0 kill -ABRT $t; sleep 4; fi
$A logcat -d -b crash > /tmp/dtcrash.txt; grep -aE "signal |Abort" /tmp/dtcrash.txt | head -3 | cut -c30-250
grep -aE '#[0-9]+ pc .*/lib/arm64/' /tmp/dtcrash.txt | sed -E 's/.*#([0-9]+) pc ([0-9a-f]+).*\/([^\/ ]+\.so) *(.*)/\1 \2 \3 \4/' | awk '$1+0<p{exit}{p=$1+0;print}' | head -${N:-30} | while read -r n a l rest; do
 b=$l; case $l in libdt_*) b=$(awk -v l=$l '$2==l{print $1}' $w/stage/run/plugins.txt); f=$w/build/usr/lib/darktable/$b;; libdarktable*) f=$w/build/usr/bin/$l;; libtabraw.so) f=$w/rust/aarch64-linux-android/release/$l;; *) f=$(ls $w/deps/arm64-android-dt/lib/${l%_*.so}.so $w/deps/arm64-android-dt/lib/$l 2>/dev/null | tail -1);; esac
 echo "#$n $l $($S/llvm-symbolizer -Cfe "$f" 0x$a 2>/dev/null | grep -v '^$' | head -2 | paste -sd' ' | cut -c1-200) ${rest:0:60}"; done
