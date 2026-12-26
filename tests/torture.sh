#!/bin/bash
# torture.sh PKG ACTIVITY [PARTS]: put an app through what real tablets do to it and report every crash, freeze and lost process.
# START_ARGS: more for "am start", such as a file to open
# PARTS (default all): start rotate home split density font dark locale lowmem screenoff back monkey
P=$1; ACT=$2; PARTS=${3:-start rotate home split density font dark locale lowmem screenoff back monkey}
A="adb -s ${SERIAL:?which device: see adb devices}"; D=${OUT:-torture-results}/$P; mkdir -p $D; WAIT=${WAIT:-25}; bad=0
sh_(){ $A shell "$@" 2>/dev/null; }
pid(){ sh_ pidof $P | tr -d '\r'; }
exits(){ sh_ dumpsys activity exit-info $P | grep -cE 'reason=(4|5|6|3) '; }   # crash, native crash, freeze, low memory
start(){ sh_ am start -n $P/$ACT $START_ARGS >/dev/null; sleep ${1:-$WAIT}; }
check(){ local n; n=$(exits); if [ -z "$(pid)" ]; then echo "FAIL $1: the app is gone"; bad=1; sh_ dumpsys activity exit-info $P | grep -m1 -A4 'reason='; $A logcat -d -b crash | grep -vE 'total frames|backtrace:' | head -150 > $D/$1.log; start
  elif [ "$n" != "$E0" ]; then echo "FAIL $1: $((n-E0)) new crash or freeze"; bad=1; $A logcat -d -b crash | grep -vE 'total frames|backtrace:' | head -150 > $D/$1.log; elif ! focus; then sleep 4; focus && echo "ok   $1" || { echo "LOOK $1: running, but something else is in front"; sh_ dumpsys window | grep -m1 mCurrentFocus; start 5; }
  else echo "ok   $1"; fi
  E0=$(exits); $A exec-out screencap -p > $D/$1.png; }
# A swipe from the top would open the notification shade, and the rest of the random touches would miss the app.
sh_ cmd statusbar collapse; sh_ cmd statusbar send-disable-flag statusbar-expansion
focus(){ sh_ dumpsys window | grep -m1 mCurrentFocus | grep -q "$P"; }
for part in $PARTS; do case $part in
start) sh_ am force-stop $P; E0=$(exits); $A logcat -c; start; check start;;
rotate) sh_ settings put system accelerometer_rotation 0; for r in 1 2 3 0 1 0; do sh_ settings put system user_rotation $r; sleep 3; done; check rotate;;
home) for i in 1 2 3 4; do sh_ input keyevent HOME; sleep 2; start 3; done; check home;;
split) for s in 1200x1600 800x1280 2560x1000; do sh_ wm size $s; sleep 4; done; sh_ wm size reset; sleep 5; check split;;
density) O=$(sh_ wm density | grep -oE '[0-9]+' | tail -1); for s in 240 400 213; do sh_ wm density $s; sleep 5; done; sh_ wm density reset; sleep 5; check density;;
font) for s in 1.3 2.0 0.85 1.0; do sh_ settings put system font_scale $s; sleep 4; done; check font;;
dark) for s in yes no yes; do sh_ cmd uimode night $s; sleep 3; done; check dark;;
locale) for s in de-DE ar-EG ja-JP en-US; do sh_ cmd locale set-app-locales $P --user 0 --locales $s; sleep 5; done; check locale;;
lowmem) for l in RUNNING_LOW RUNNING_CRITICAL; do sh_ am send-trim-memory $P $l; sleep 2; done; sh_ input keyevent HOME; sleep 2; for l in BACKGROUND MODERATE COMPLETE; do sh_ am send-trim-memory $P $l; sleep 1; done; start 5; check lowmem;;
screenoff) for i in 1 2 3; do sh_ input keyevent SLEEP; sleep 3; sh_ input keyevent WAKEUP; sleep 1; sh_ wm dismiss-keyguard; sleep 3; done; check screenoff;;
back) for i in 1 2 3; do sh_ input keyevent BACK; sleep 2; done; start 8; check back;;
monkey) for seed in ${SEEDS:-1 2 3}; do [ -z "$(pid)" ] && start
  # Pinned, so that a swipe up or a back key doesn't leave the app and waste the rest of the touches.
  focus || start 5; T=$(sh_ am stack list | grep -oE "taskId=[0-9]+: $P/" | head -1 | grep -oE '[0-9]+' | head -1); sh_ am task lock ${T:-0} >/dev/null; sh_ monkey -p $P -s $seed --throttle ${THROTTLE:-60} --pct-syskeys 0 --pct-appswitch 0 --pct-anyevent 0 --pct-majornav 5 --pct-nav 5 --pct-touch 50 --pct-motion 30 --pct-pinchzoom 10 ${EVENTS:-2500} | grep -E 'CRASH|NOT RESPONDING|aborted' | head -3; sh_ am task lock stop >/dev/null; sleep 3; check monkey$seed; done;;
esac; done
sh_ cmd statusbar send-disable-flag none; sh_ cmd uimode night no; [ $bad = 0 ] && echo "PASS $P" || echo "PROBLEMS $P (logs in $D)"; exit $bad
