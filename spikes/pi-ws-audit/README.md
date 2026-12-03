# Pinned Pi ws artifact assessment

This utility reads Pi v1.8.0 archives as data. It never executes Pi, npm package code, an installer, or a provider call. It refuses archive hashes other than the two reviewed pins. It is not a sandbox admission probe and does not lift the owner hold.

```sh
python3 spikes/pi-ws-audit/audit.py "$BINARY_ARCHIVE" "$NPM_ARCHIVE"
PI_WS_BINARY_ARCHIVE="$BINARY_ARCHIVE" \
PI_WS_NPM_ARCHIVE="$NPM_ARCHIVE" \
PI_WS_FIX_ROOT="$UPSTREAM_CHECKOUT" \
python3 -m unittest discover -s spikes/pi-ws-audit -p test_audit.py -v
```

The tests require the pinned archives and the uncommitted upstream proposal applied at its recorded base. They are manual, input-dependent static checks, not part of a claim that upstream runtime tests passed. `PI_WS_FIX_ROOT` must point to a disposable source checkout; the tests only read its JSON files.

## Findings and limits

- The Linux x64 ELF contains three JavaScript modules and one QuickJS WASM file. The application JavaScript has none of the inspected npm ws implementation fingerprints. The Codex path selects Bun's native WebSocket. The embedded SDK imports `ws` as a builtin specifier; pinned Bun 1.4.4 source maps that specifier to its own implementation, whose embedded compatibility code caps automatic pong buffering.
- The Node/npm package is different: a published bundle chunk actually contains the vulnerable unbounded automatic-pong handler. This confirms shipped code inclusion, not exploitability in stock Pi. Changing installed dependency versions cannot change those already-bundled bytes.
- The proposal updates existing ws pins and root/installer overrides to 8.23.1. It needs upstream lock regeneration, build and tests in approved isolation, then a new npm release. No such execution or release happened here.
- Bun builtin bytecode exists; this tool does not disassemble it, prove native-code memory safety, assess arbitrary extensions/preloads, or provide a complete SBOM. Its output is narrow static evidence about the exact release, not a blanket security verdict.

The [Build Record](../../docs/build-records/2026-12-03-pi-ws-reachability.md) contains artifact identity, source references, red/green receipts, proposal status, and the upstream contribution constraints.
