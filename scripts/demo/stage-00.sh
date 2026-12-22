#!/usr/bin/env bash
# Stage 00 owner demo (Stage Plan, Stage 00; Stage 00 record, "Receipt"):
#   1. create a sample task, kill rikurid with SIGKILL, restart it, and see
#      exactly the same state;
#   2. see the gate's test command refuse a deliberately broken change.
# Everything happens in one scratch directory, removed on exit. It never
# touches ~/.local/share/rikuri, and it stops only the daemon it started.
# This shows the behaviour; the proof is the crash matrix (T00.07) and the
# CI drills (T00.01) linked in the Stage 00 record.
# Needs the setup in README > Running the full gate (rustup), and python3.
set -euo pipefail
cd "$(dirname "$0")/../.."
repo="$PWD"
target="${CARGO_TARGET_DIR:-$repo/target}"

work="$(mktemp -d /tmp/rikuri-demo.XXXXXX)" # /tmp: a socket path must be short
home="$work/home"
log="$work/rikurid.log"
pid=""
cleanup() {
  if [ -n "$pid" ]; then
    kill -KILL "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -rf -- "$work"
}
trap cleanup EXIT

say() { printf '\n== %s\n' "$*"; }
fail() {
  printf '\nDEMO FAIL: %s\n' "$*"
  if [ -s "$log" ]; then sed 's/^/  daemon: /' "$log"; fi
  exit 1
}
cli() { "$target/debug/rikuri" --home "$home" "$@"; }

start_daemon() {
  "$target/debug/rikurid" --home "$home" >>"$log" 2>&1 &
  pid=$!
  local i
  for i in $(seq 1 100); do
    kill -0 "$pid" 2>/dev/null || fail "rikurid exited during startup"
    cli system health >/dev/null 2>&1 && return 0
    sleep 0.1
  done
  fail "rikurid did not answer within 10 s"
}

say "Building rikurid and the rikuri command (about a minute the first time)"
cargo build --workspace --locked --quiet --target-dir "$target"

say "1. A task survives a forced restart"
start_daemon
cli init >/dev/null || fail "init was refused"
cli task create --title "Water the tomatoes" --idempotency-key "stage-00-demo" >/dev/null \
  || fail "task create was refused"
before="$(cli --pretty state show)" || fail "state show was refused"
grep -qF '"Water the tomatoes"' <<<"$before" || fail "the new task is not in the state"
printf '%s\n' "$before"
echo "Pulling the plug: kill -9 on rikurid (process $pid)"
kill -KILL "$pid"
wait "$pid" 2>/dev/null || true
pid=""
if cli state show >/dev/null 2>&1; then fail "something still answers after the kill"; fi
echo "rikurid is dead; nothing answers. Starting it again."
start_daemon
after="$(cli --pretty state show)" || fail "state show was refused after the restart"
[ "$before" = "$after" ] || fail "the state changed: $after"
health="$(cli system health)" || fail "system health was refused after the restart"
python3 -c 'import json,sys; sys.exit(0 if json.loads(sys.argv[1])["result"]["state"] == "healthy" else 1)' "$health" \
  || fail "not healthy after the restart: $health"
echo "PASS: the state after the restart is identical, and rikurid reports healthy."

say "2. A broken change is refused"
git clone --quiet --no-hardlinks "$repo" "$work/clone"
planted="$work/clone/crates/rikuri-domain/tests/stage_00_demo.rs"
# The gate's own test step (scripts/quality/full-gate.sh), limited to the
# planted file so the demo stays short.
gate_test() {
  (cd "$work/clone" && cargo test --locked --quiet --target-dir "$work/target" \
    -p rikuri-domain --test stage_00_demo) >"$work/test.log" 2>&1
}
printf '#[test]\nfn planted() {\n    assert_eq!(2 + 2, 4);\n}\n' >"$planted"
gate_test || { cat "$work/test.log"; fail "the correct test did not pass"; }
echo "A correct test passes. Now the same test with a mistake in it:"
printf '#[test]\nfn planted() {\n    assert_eq!(2 + 2, 5, "deliberately broken");\n}\n' >"$planted"
if gate_test; then fail "the broken change was accepted"; fi
grep -qF "deliberately broken" "$work/test.log" \
  || { cat "$work/test.log"; fail "the test run failed for another reason"; }
grep -F -A3 "deliberately broken" "$work/test.log" | sed 's/^/  /'
echo "PASS: the broken change is refused."
echo "The same thing on GitHub, where the red check blocked the merge (October 6 drill):"
echo "  https://github.com/rikuripi/Rikuri-PI/actions/runs/37548496990"

say "DEMO PASS"
