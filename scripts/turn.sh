#!/bin/bash
# Builds what changed, and starts it on the test tablet.  turn.sh [server]: the display server too
set -eo pipefail; cd "$(dirname "$0")"
if [ "$1" = server ]; then ./build-server.sh 2>&1 | tail -1 & fi
JOBS=${JOBS:-9} MEM=${MEM:-9G} ./build-darktable.sh build 2>&1 | grep -E "error|FAILED|warning: unused" || true; wait
DEBUGGABLE=true ./package.sh 2>&1 | tail -1; ./try.sh 3 2>&1 | grep pid
