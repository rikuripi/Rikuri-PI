#!/usr/bin/env bash
# Runs one command of experiment E7 in a sealed box (AGENTS.md §2, untrusted
# content): no network, no secrets, another user, and only these folders:
#   the product's crates and this spike, read-only;
#   $E7_WORK, writable: build output, data and results;
#   $E7_WORK/cargo, read-only: the packages fetched before.
# Usage: E7_WORK=/scratch/e7 ./sealed.sh COMMAND...
# `./sealed.sh ./sealed-check.sh` shows that the box holds.
set -euo pipefail
repo="$(cd "$(dirname "$0")/../.." && pwd)"
work="${E7_WORK:?a scratch folder outside the repository}"
toolchain="$(cd "$repo" && rustc --print sysroot)"
mkdir -p "$work"/{target,data,out,tmp}
exec bwrap --unshare-all --die-with-parent --new-session --uid 65534 --gid 65534 \
  --clearenv \
  --ro-bind /usr /usr --symlink usr/bin /bin --symlink usr/lib /lib --symlink usr/lib64 /lib64 \
  --ro-bind /etc/alternatives /etc/alternatives --ro-bind-try /etc/ld.so.cache /etc/ld.so.cache \
  --proc /proc --dev /dev --tmpfs /tmp \
  --ro-bind "$toolchain" /toolchain \
  --ro-bind "$repo/Cargo.toml" /repo/Cargo.toml --ro-bind "$repo/crates" /repo/crates --ro-bind "$repo/apps" /repo/apps \
  --ro-bind "$repo/spikes/e7-retrieval" /repo/spikes/e7-retrieval \
  --ro-bind "$work/cargo" /work/cargo \
  --bind "$work/target" /work/target --ro-bind "$work/data" /work/data --bind "$work/out" /work/out --bind "$work/tmp" /work/tmp \
  --ro-bind-try "$work/py" /work/py \
  --setenv PATH /toolchain/bin:/usr/local/bin:/usr/bin --setenv HOME /work/tmp --setenv TMPDIR /work/tmp \
  --setenv CARGO_HOME /work/cargo --setenv CARGO_TARGET_DIR /work/target --setenv CARGO_NET_OFFLINE true \
  --chdir /repo/spikes/e7-retrieval -- "$@"
