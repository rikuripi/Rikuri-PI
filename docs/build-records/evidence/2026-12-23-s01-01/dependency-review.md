# Dependency review: content encryption (S01.01)

Reviewed 2026-12-23 against crates.io and the RustSec advisory database of that day, for [ADR 0020](../../../architecture/adr/0020-content-encryption-and-crypto-shredding.md). Adding any of these is the owner's decision (AGENTS.md §6).

## Candidates

| | RustCrypto `chacha20poly1305` 0.11.0 | `orion` 0.18.2 | `libsodium-sys-stable` 1.25.0 |
| --- | --- | --- | --- |
| Named in the Stage Plan | Yes, as the example | No | No |
| Language | Rust | Rust | C, with Rust bindings |
| License | Apache-2.0 or MIT | not examined further | not examined further |
| RustSec advisories, this crate | None | 5, of which 4 in October to December 2026. Those 4 concern BLAKE2b, ML-KEM, ML-DSA and X25519, not the cipher needed here; the 2018 one was a streaming reset. All fixed in 0.18.2 | None listed under this name |
| Build | No build script in the crate | not examined further | Build dependencies include an HTTP client and archive tools, so the build can download |
| Outside audit | NCC Group, February 2020, "no significant findings" per the crate's README. **0.11.0 (June 2026) and its building blocks are later versions, which that audit does not cover** | None found | Not examined |

`aws-lc-rs` and `ring` were not compared: their standard interfaces offer the 96-bit nonce cipher, which is a worse fit for random nonces.

## Recommended set

Direct: `chacha20poly1305` 0.11.0 (no default features; `alloc`, `zeroize`), `zeroize` 1.9.2, `getrandom` 0.4.

- **New packages in the build: 13.** `chacha20poly1305`, `aead` 0.6.1, `block-buffer` 0.12.3, `cipher` 0.5.3, `cmov` 0.5.4, `crypto-common` 0.2.2, `ctutils` 0.4.9, `hybrid-array` 0.4.16, `inout` 0.2.6, `poly1305` 0.9.1, `typenum` 1.20.1, `universal-hash` 0.6.1, `zeroize` 1.9.2.
- **Already in the build:** `chacha20` 0.10.2, `getrandom` 0.4, `cpufeatures` 0.3, `cfg-if`, `libc` (through `ulid` and `blake3`).
- **Licenses:** all MIT or Apache-2.0, already allowed by `deny.toml`.
- **Advisories:** none open. `cmov` (RUSTSEC-2026-0003) and `ctutils` (RUSTSEC-2026-0385) each had a constant-time defect; the versions above are the fixed ones.
- **Side effects:** none of the 13 has a build script, and none of their sources uses the file, network, process or environment parts of the standard library. Rikuri's own code stays `unsafe`-free; some of these crates use `unsafe` for processor instructions and memory wiping.

## Trial

A scratch program, compiled and run in a network namespace with no route out (a control request failed), with a cleared environment:

- reproduces the test vector of `draft-irtf-cfrg-xchacha`, appendix A.3.1, ciphertext and tag;
- refuses each of the 130 ciphertext bytes changed alone, and a changed associated-data value;
- encrypts 64 MiB in 64 ms and decrypts it in 67 ms on this cloud container (not the reference machine).

The program was scratch and is not kept. The vector becomes a regression test if the library is approved.

## Not proven

Constant-time behaviour was not measured. No line-by-line source audit was done.
