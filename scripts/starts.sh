#!/usr/bin/env bash
# starts.sh [N]: end and start the installed test build N times and count the starts that failed
A="adb -s ${SERIAL:-emulator-5586}"; P=io.github.theonlyrealagentp.tabraw; bad=0
for i in $(seq "${1:-6}"); do $A shell am force-stop $P; $A shell am start -n $P/.SetupActivity >/dev/null; sleep "${2:-10}"; [ -n "$($A shell pidof $P)" ] || { bad=$((bad+1)); echo "start $i failed"; }; done
echo "$bad of ${1:-6} starts failed"
