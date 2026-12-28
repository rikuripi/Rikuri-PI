# E7a — retrieval index backends behind `VectorIndex`

Throwaway harness of experiment E7 ([plan](../../doc/research/retrieval-backend-experiment/README.md), Stage Plan S01.16). It is its own Cargo workspace with its own lock file: nothing here is built, tested or shipped with Rikuri, and no result here chooses a backend. What it found is in the [Build Record](../../docs/build-records/2026-12-28-s01-16-e7a-retrieval-backends.md).

- `src/generations.rs` — what both candidates share: generations, promotion, one store for each space.
- `src/sqlite_vec.rs`, `src/lance.rs` — the candidates.
- `src/data.rs` — made-up vectors, and exact search in plain Rust: the baseline for recall, and the control that needs no package.
- `src/main.rs`, `src/fuse.rs` — the measurements.
- `embed.py` — chooses public text and embeds it.
- `sealed.sh`, `sealed-check.sh` — the box everything third-party runs in: no network, no secrets, another user, only these folders. Needs `bwrap`.

## Running it

`protoc` must be installed. Set `E7_WORK` to an empty scratch folder outside the repository.

```sh
CARGO_HOME=$E7_WORK/cargo cargo fetch --locked   # the only step with network; runs no package's code
chmod -R a+rX "$E7_WORK/cargo"
./sealed.sh ./sealed-check.sh                    # every line must say "refused"
./sealed.sh cargo build --release --locked
./sealed.sh /work/target/release/e7-retrieval contract sqlite-vec
```

`$E7_WORK/target`, `out` and `tmp` must be writable for user 65534. The real text needs the three public files named in the Build Record, unpacked in `$E7_WORK/data/raw`, and `onnxruntime`, `tokenizers` and `numpy` in `$E7_WORK/py`; run `embed.py texts` and `embed.py vectors` in the box and move the results from `out` to `data`.

| Command | Measures (plan §5) |
| --- | --- |
| `contract BACKEND` | the contract suite of `crates/rikuri-search/tests/vector_contract/` |
| `measure BACKEND real\|clusters N` | 1, 2, 3: recall, latency, build, insert, forget and purge times |
| `flat real\|clusters N` | 2, for exact search in memory without a package |
| `kill BACKEND N` | 4: 41 kills during build, promote, insert, forget and purge |
| `spaces BACKEND N` | 5: ten people of unequal size, and the leaky control |
| `forget BACKEND real\|clusters N` | 6: what of a forgotten unit is left in the files |
| `rebuild BACKEND real\|clusters N` | 7: whether two builds answer the same |
| `words N` | 2, for FTS5 in memory, the control |
| `fuse` | 9: words, vectors and both, on SciFact |

`BACKEND` is `sqlite-vec` or `lancedb`. Settings: `E7_LANCE_INDEX`, `E7_LANCE_PURGE`, `E7_PROBES`, `E7_REFINE`, `E7_SECURE_DELETE`, `E7_SQLITE_L2`; see where they are read. `N` of `kill sqlite-vec` must be under 3,900, since sqlite-vec gives at most 4,096 hits, and `N` of `kill` a multiple of 500.
