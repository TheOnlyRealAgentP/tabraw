#!/bin/bash
# Builds what changed, and starts it on the test tablet.  turn.sh [server]: the display server too
set -eo pipefail; cd "$(dirname "$0")"
log=$(mktemp); trap 'rm -f "$log" "$log.server"' EXIT
server=; if [ "$1" = server ]; then ./build-server.sh > "$log.server" 2>&1 & server=$!; fi
JOBS=${JOBS:-6} MEM=${MEM:-8G} ./build-darktable.sh build > "$log" 2>&1 || { grep -E "error|warning: unused" "$log" | cut -c1-400; exit 1; }
[ -z "$server" ] || wait $server || { grep -A6 -E "^error" "$log.server"; exit 1; }
DEBUGGABLE=true ./package.sh 2>&1 | tail -1; ./try.sh 3 2>&1 | grep pid
