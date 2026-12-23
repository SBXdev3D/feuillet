#!/bin/bash
# Runs the app (debug build) in one of the scripted smoke modes of
# src/lib/smoke.ts and prints its "[smoke]" lines.
#
#   scripts/smoke.sh <mode[:arg]> <file.pdf> [log] [seconds]
#
# The run gets a throwaway settings folder, so recent files, the saved
# signature and digital IDs stay untouched. It stops when the mode prints
# "done" or "FAILED", or after `seconds` (default 180), and then stops every
# process it started, even if the app hangs. Exit status: 0 when the mode
# finished, 1 when it failed, 2 on a time-out, 3 when it could not start.
set -u
mode=${1:?mode}
pdf=${2:?pdf}
log=${3:-$(mktemp -t feuillet-smoke).log}
limit=${4:-180}
cd "$(dirname "$0")/.."

# FEUILLET_SMOKE_PORT: the dev server's port, so a run can go beside a
# Feuillet already running from `npm run tauri dev` (default 1420).
port=${FEUILLET_SMOKE_PORT:-1420}
if lsof -nP -iTCP:"$port" -sTCP:LISTEN >/dev/null 2>&1; then
  echo "smoke: port $port is in use (another dev server is running); stop it or set FEUILLET_SMOKE_PORT" >&2
  exit 3
fi

config=$(mktemp -d -t feuillet-smoke-config)
set -m # the app runs in its own process group, so it can be stopped whole
# FEUILLET_SMOKE_CONFIG: extra Tauri configuration (JSON) for this run, such
# as a local update endpoint for the "updates" mode.
extra=()
[[ -n ${FEUILLET_SMOKE_CONFIG:-} ]] && extra=(--config "$FEUILLET_SMOKE_CONFIG")
if [[ $port != 1420 ]]; then
  extra+=(--config "{\"build\":{\"devUrl\":\"http://localhost:$port\",\"beforeDevCommand\":\"npm run dev -- --port $port --bypass-lock\"}}")
fi
FEUILLET_SMOKE="$mode" FEUILLET_CONFIG_DIR="$config" npm run tauri dev -- ${extra[@]+"${extra[@]}"} -- "$pdf" >"$log" 2>&1 &
group=$!
set +m

stop() {
  kill -TERM -- "-$group" 2>/dev/null
  for _ in 1 2 3 4 5; do kill -0 -- "-$group" 2>/dev/null || break; sleep 1; done
  kill -KILL -- "-$group" 2>/dev/null
  rm -rf "$config"
}
trap stop EXIT INT TERM

status=2
end=$((SECONDS + limit))
while ((SECONDS < end)); do
  sleep 1
  if grep -q "\[smoke\].*FAILED" "$log"; then status=1; break; fi
  if grep -q "\[smoke\]: [0-9.]*s done" "$log"; then status=0; break; fi
  if ! kill -0 "$group" 2>/dev/null; then status=3; break; fi
done

grep "\[smoke\]" "$log"
case $status in
  2) echo "smoke: timed out after ${limit}s; last step: $(grep "\[smoke\]" "$log" | tail -1 | sed 's/.*\[smoke\]: //')" ;;
  3) echo "smoke: the app stopped before finishing; see $log" ;;
esac
exit $status
