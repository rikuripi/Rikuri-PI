# Frozen E2 fixture mutation-verification preparation

**Preparation only.** Neither unit fixtures nor ordinary PR CI prove that this
profile admitted or that cargo-mutants ran. Owner adoption of the reviewed manual
workflow precedes its single authorized hosted verification job. This directory
is an experimental verification harness, not a production sandbox or a second
acceptance procedure; [AGENTS.md](../../AGENTS.md) and
[the verifier definition](../../.claude/agents/verifier.md) remain authoritative.

## Question and bounds

Can the required complete changed-line mutation check for the exact merged PR #58
run offline in one admitted, credential-free standard hosted worker within two
hours, preserving its real baseline, outcomes, logs and diffs?

The frozen source is `5fc803a9b632995f4ec3cfed2676672de2477229`, against original
base `428cc7a80d185d6dadd32bf11cdf3f493f936323`. The controller validates the merged
PR identity and requires merge `13fc89e5bd6a3a9acbdc4c5448ee65d442e63699` to be an
ancestor of the adopted workflow checkout. It does not mutate today's main or
infer verification of subsequent changes from this historical source check.

Profile `e2-mutation-rust-v1` uses the exact image/config and cargo-mutants
archive/ELF hashes in [protocol.py](protocol.py) and
[the static review inventory](preparation-review.json). The reviewed GNU binary
requires GLIBC 2.39: the initial Bookworm candidate was rejected before execution;
the digest-pinned Trixie package database identifies libc 2.41 and Python 3.13.
This is static prerequisite evidence, not runtime admission or full OS/SBOM
certification. The release workflow uses floating build actions; no signed
attestation or reproducible source-to-binary build proof is claimed.

The unadopted serial prototype was resized before review because every full
workspace test includes the real 45-second lifetime regression. Four mutation
jobs retain that test and the complete workspace scope; none are skipped.
The single standard public Ubuntu job is capped at 120 minutes. The worker has
4 CPUs, 12 GiB memory with no swap, a bounded 10 GiB executable work tmpfs,
512 PIDs and nofile 1024. `/tmp` is a bounded 64 MiB noexec tmpfs. Resource demand
is not proof of capacity: the host must be public/hosted and report at least four
CPUs, 14 GiB total and 13 GiB available memory, or refuse without a fallback.
A capacity failure does not authorize a paid or larger runner.

## Execution and evidence boundary

1. The ordinary-host entry refuses before network, container or tool operations.
   Only owner/main/manual/attempt-one context with the exact authorization value
   proceeds. Checkout credentials are not persisted.
2. The host verifies source identity, fetches only public locked dependency data
   using an existing hosted Cargo binary (no installer or package build scripts),
   and validates the exact downloaded release bytes. No user home, repository
   credential, daemon socket or provider secret is mounted into the worker.
3. Before starting the tool, exact Docker inspection and first-party parent/child
   checks must pass. Read-only root/binds, UID/GID 65532, capabilities dropped,
   no-new-privileges, enforcing AppArmor/seccomp, separate namespaces, enforced
   cgroups and actual network/metadata/host-loopback denial are checked. A separate
   bound host grant is required; ambiguous delivery records unknown start state.
4. The worker copies source/cache into tmpfs and runs the pinned tool with
   `--in-diff`, `--test-workspace=true`, `--baseline run`, 600-second build/test
   timeouts, four jobs, both `rikurid/e2-fixture` and `rikurid/crash-injection`, and
   offline Cargo. Tool wall time is bounded to 6300 seconds; the host reserves
   cleanup time inside the workflow limit.
5. Docker documents that `docker cp` cannot export tmpfs. Instead the host stops
   the owned init process with SIGSTOP; a first-party exec exporter rechecks the
   envelope and requires stopped PID 1 and no other descendants. The image's
   `/bin/tar` then streams the snapshot. No writable host report bind is exposed.
6. The host imports only bounded regular text reports into a fresh private
   directory, refusing links, sparse files and traversal. Missing baseline,
   mutants, phase evidence, logs/diffs, version, counters or completion times
   refuse validation. OOM/PID exhaustion, near-full scratch or resource-failure
   logs are not accepted as functional mutant detection.
7. Raw reports are hash-framed in native job logs, including when semantic
   validation fails. The exact owned container is removed and its absence read
   back; every client pipe is closed even on cleanup failure. No upload action
   or extra dependency is added.

A green manual job means complete tool evidence was collected, **not approval**.
Every survivor, timeout and unviable outcome remains visible; unviable outcomes
require inspection. All-unviable output is unusable. Shared-UID first-party
harness evidence is not tamper-proof attestation against arbitrary hostile code.
An independent correction review and follow-up evidence PR remain necessary for
#58. E2/S00.12, Pi integration and Stage 00 remain open.

## First-party preparation checks

```sh
python3 -I -B -m unittest discover -s spikes/mutation-runner -p 'test_*.py' -v
```

These exercise fixtures, data validation and real ordinary-host refusal only.
They do not install or invoke cargo-mutants, Docker or Pi on this VPS. To recover
reports after the authorized hosted job, first verify its exact API identity and
retrieve the complete job log, then decode into a fresh task-owned directory:

```sh
python3 -I -B spikes/mutation-runner/report_transport.py JOB-LOG FRESH-REPORT-DIR
```

Truncated, duplicate, oversized or hash-mismatched frames are refused. Raw logs
and the decoded source hashes must be retained with the future run receipt.
Do not dispatch from this README: execution authority and closeout live in the
[Build Record](../../docs/build-records/2026-12-04-isolated-mutation-ci.md).

## Primary static references

- [Pinned cargo-mutants source](https://github.com/sourcefrog/cargo-mutants/tree/8ab1dc786a1f61a4e370416cc6c68b81a704e917)
- [Official public runner specifications](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
- [Docker cp corner cases](https://docs.docker.com/reference/cli/docker/container/cp/#corner-cases)
- [Docker tmpfs lifecycle and memory accounting](https://docs.docker.com/engine/storage/tmpfs/)

Disposition: proposed KEEP as preparation, pending independent review and owner
adoption. Any admission, capacity or evidence failure is a stopped job, not
permission to retry or weaken a check.
