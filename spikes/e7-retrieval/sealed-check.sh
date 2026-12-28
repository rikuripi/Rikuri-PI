#!/usr/bin/env bash
# Run through sealed.sh: each thing the box forbids is tried and must fail.
bad=0
refused() { local what="$1"; shift; if "$@" >/dev/null 2>&1; then echo "OPEN    $what"; bad=1; else echo "refused $what"; fi; }
refused "reach the internet by address" timeout 5 bash -c 'exec 3<>/dev/tcp/1.1.1.1/443'
refused "reach the host's own ports" timeout 5 bash -c 'exec 3<>/dev/tcp/127.0.0.1/22'
refused "resolve a name" timeout 5 getent hosts index.crates.io
refused "see the owner's home" ls /root
refused "see the repository's history" ls /repo/.git
refused "write into the repository" touch /repo/crates/x
refused "write into the packages" touch /work/cargo/x
refused "see the host's processes" bash -c '[ "$(ls -d /proc/[0-9]* | wc -l)" -gt 12 ]'
echo "user $(id -u), network devices: $(tail -n +3 /proc/net/dev | cut -d: -f1 | xargs), environment: $(env | cut -d= -f1 | sort | xargs)"
exit $bad
