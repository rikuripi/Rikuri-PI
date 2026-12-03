# Held Pi E2 component review

**Data only — not an installed dependency, runnable Pi experiment or approved execution profile.**

The owner held the proposed Pi `v1.8.0` candidate until upstream supplies a fix or evidence that the standalone binary is unaffected. Its published installation lock resolves `ws@8.21.0`, covered by high-severity [GHSA-37g9-w4hg-h9qr](https://github.com/advisories/GHSA-37g9-w4hg-h9qr); the patched 8.x version is `8.23.0`. The lock is evidence of an affected dependency, not a complete binary SBOM or proof of binary exploitability.

- `upstream-install-lock.json`: exact checksum-verified public release asset, retained for inspection only; not used to install packages.
- `component-review.json`: source/release/archive provenance, complete recorded advisory-query inventory, limitations and the owner's hold decision.
- `UPSTREAM-LICENSE`: exact upstream MIT license for attribution; not a certification of every bundled/native component's obligations.

No `package.json`, Pi executable, installer, E2 controller or workflow is committed here. Unfinished first-party prototypes were moved to task-owned scratch storage, not adopted. Pi did not execute; the earlier Python-only admission pass remains separate and valid.

See the [Build Record](../../docs/build-records/2026-12-03-e2-pi-runtime-preparation.md). S00.12/E2 remains open; no keep/simplify/drop or production-placement verdict is claimed.
