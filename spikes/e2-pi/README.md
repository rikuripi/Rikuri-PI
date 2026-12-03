# Pinned standalone Pi E2 preparation

## Verdict: PARTIAL — live execution not authorized

Can the exact reviewed Linux standalone be driven headlessly through a
controller-owned, credential-free synthetic model route to inject one real tool,
consume its result and propagate cancellation, with Pi and all children inside
an admitted no-network envelope?

This directory prepares that experiment. **Pi has not run.** Local fixtures are
not Pi evidence; the earlier Python smoke does not admit this different profile.
E2, production placement, reference-host admission and S00.13 remain open.
The [current Build Record](../../docs/build-records/2026-12-03-e2-pi-standalone-preparation.md)
governs scope and evidence, not this README as a second roadmap.

## Candidate and authority

- Pi `v1.8.0`, source `867444aa64f64a5dd69efe74a620530fa5fd37ea`.
- Archive SHA-256: `acb943e33e71fe6f4db786f869724d3f43fa20dccac5d6b6b7e0d7461831a2f0`.
- The owner authorized **preparation only** after merging the
  [artifact-specific assessment](../../docs/build-records/2026-12-03-pi-ws-reachability.md).
  That static assessment is not a complete SBOM, dynamic exploit test,
  native-memory-safety guarantee or clearance for arbitrary extensions/artifacts.
- The affected Node/npm distribution remains held. No installer, dependency override,
  provider credential, paid generation, host-security relaxation, existing CI/control
  edit, deployment or stage closure is included.
- The new manual workflow is independent of required CI. Preparation is not adoption,
  owner merge or dispatch authority. The owner merges this high-risk PR.

## Future real path

1. `controller.py --run` refuses an ordinary host before scratch, download, sockets
   or engine use. The positive path requires the owner's manual main-branch hosted
   Linux x64 workflow and explicit execution choice. Environment checks prevent
   accidents; they do not authenticate against a malicious host user.
2. `artifact.py` validates the pinned compressed archive, bounds expanded data,
   refuses links/traversal/special entries and checks ELF identity. Extraction is
   static data handling, never execution or installation.
3. `runtime_profile.py` creates and inspects the exact restrictive profile before
   startup: pinned Python OCI image/config; UID/GID 65532; no network; read-only
   root, release, source and socket mounts; dropped capabilities; no-new-privileges;
   default seccomp/AppArmor; private namespaces; 512 MiB memory without swap; one
   CPU; 64 PIDs; nofile 128; no container log driver; bounded noexec scratch tmpfs;
   and an exact public/synthetic environment. No engine socket enters the worker.
4. `worker.py` runs first-party `probe.py` checks in parent and a real child. It
   emits admission and waits for host validation of every check plus matching
   task/run permission. Only then can `/pi/pi` start. A failed check stops execution.
5. Pi uses offline RPC, fresh in-memory session/agent state, no discovered resources
   or MCP, our sole explicit extension and named synthetic tool. These flags are
   defense in depth, **not isolation**; the envelope remains mandatory.
6. The extension registers the pinned native provider/auth API without a credential.
   `wire-client.mjs` uses an owned Unix socket, not an HTTP/provider API. The host
   broker validates peer UID, exact task/run/input shape, sequence and budget before
   releasing three synthetic model responses: normal tool, result-dependent text,
   cancellable tool. A fourth bounded acknowledgement requires the tool's abort
   signal handler. Canonical response framing rejects duplicate model fields.
7. `rpc.py` bounds command/line/total bytes, records, diagnostics and waits; rejects
   duplicate/non-finite/non-object JSON; correlates command/ID; preserves early
   events; and bounds shutdown. The worker checks normal tool/result/message
   records, abort propagation, an error-ended cancellable tool, idle state and Pi EOF
   shutdown. The host independently requires the broker receipts and a zero-exit,
   non-OOM container shutdown.
8. A future successful machine receipt includes the sanitized actual five-event
   tool/abort trace, source/archive/image/revision/run/attempt identities and cleanup
   readback. It leaves `e2_complete` and `reference_host_admitted` false. There is
   no worker-data artifact/cache upload and no fabricated live receipt here.

Pi and the worker share a UID. Pi could forge worker output through `/proc`; this
is a driveability probe, **not tamper-resistant measurement**. Host broker receipts
and container state are independent checks, not proof of honest Pi internals.

## Local verification only

```sh
python3 -I -B spikes/e2-pi/test_e2.py -v
node --test spikes/e2-pi/test-wire.mjs
```

Tests use first-party Python/Node subprocesses and owned Unix sockets. The scripted
RPC child exists only in test code: it exercises the real transport/driver, never
replaces Pi or establishes Pi behavior. Local tests do not import the extension's
Pi dependencies; `node --check` parses syntax only. SDK compatibility, actual Pi
shutdown and exact-profile admission remain unproven until authorized execution.

The real ordinary-host entry point can be checked safely:

```sh
python3 -I -B spikes/e2-pi/controller.py --run
```

Expected: exit 1, JSON `REFUSED`, no fallback. Do not forge a positive GitHub context
on the VPS. Its namespace refusal remains binding.

## Preserved historical review inputs

The [original preparation/hold record](../../docs/build-records/2026-12-03-e2-pi-runtime-preparation.md)
remains intact. At that time unfinished prototypes were quarantined and there was
no committed controller/workflow. These files still describe that historical review,
not current execution permission:

- `upstream-install-lock.json`: exact checksum-verified public release asset for
  inspection only, never used to install packages.
- `component-review.json`: original source/release/archive provenance, complete
  recorded advisory-query inventory, limitations and owner hold decision.
- `UPSTREAM-LICENSE`: exact upstream MIT attribution, not certification of all
  bundled/native component obligations.

## Recommendation

Owner-review and merge preparation first. After a separate execution decision,
dispatch one reviewed hosted run. Stop on failed admission, missing libraries/API
incompatibility, timeout or cleanup failure; never relax restrictions, switch
runtimes or substitute fixture output. A real run can inform the remaining placement
decision; it cannot close E2 or Stage 00 by itself.
