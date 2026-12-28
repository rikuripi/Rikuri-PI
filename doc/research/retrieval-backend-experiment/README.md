# E7 retrieval-backend experiment — harness plan

| Field | Value |
| --- | --- |
| Status | **Plan for an owner-approved experiment (E7, Stage Plan S01.16). E7a was run on 2026-12-28 ([Build Record](../../../docs/build-records/2026-12-28-s01-16-e7a-retrieval-backends.md)); E7b was not.** Facts below marked "measured" were checked on 2026-12-09; everything else is a design choice |
| Date | 2026-12-09 |
| Question | Which retrieval index backend, if any, meets the [ADR 0018](../../../docs/architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md) rules and scales to 1 million items? |
| Time box | 5 working days (owner-approved 2026-12-09), split E7a / E7b below |
| Kill / fallback | A candidate failing the isolation or forget test is disqualified. If FTS5 alone meets the known-answer floor at current scale, ship FTS5 and leave `VectorIndex` declared and unused |
| Dependencies | sqlite-vec and LanceDB **for the experiment only**, plus a local image-embedding model for the image case (owner-approved). Adopting any of them is a later owner decision |

## 1. Candidate facts (measured 2026-12-09)

| Candidate | Version | License | Activity | Note |
| --- | --- | --- | --- | --- |
| sqlite-vec | v0.1.9 (released 2026-03-31) | Apache-2.0 / MIT | Repository last pushed 2026-05-18; about 7 months quiet | Latest **stable** is 0.1.9. [ADR 0018](../../../docs/architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md) previously said v0.1.7; corrected by this change. Stays a `0.x` project; exact (brute-force) search |
| LanceDB | 0.42.1 (released 2026-11-30); crate `lancedb` 0.42.1 | Apache-2.0 | Repository pushed 2026-12-09 | Rust crate with about 2.9M downloads |
| Lance format | v15.0.0 (2026-11-30) | Apache-2.0 | Pushed 2026-12-09 | The on-disk format under LanceDB |
| rusqlite | 0.43.0 | (checked at pin time) | Updated 2026-11-15 | The SQLite binding Stage 00 would use for the sqlite-vec side |

Maintenance signal: sqlite-vec is the weaker bet on activity, LanceDB the stronger. That is a risk input, not a result.

## 2. Where it runs

- **Reference hardware candidate:** this agent server has 4 cores, 15 GB of memory and about 99 GB free (measured). That is enough for 1 million vectors of 384 dimensions (about 1.5 GB of floats) plus indexes, so E7a can run here.
- **Image model with the network denied:** the experiment approval requires the model to run with the network denied. This server cannot enforce that (user namespaces are blocked; no administrator rights). Options: run the image step on the owner's reference machine, or run it here offline by configuration with the limitation recorded. The owner chooses; until then the plan assumes the reference machine for the image step.
- **Location in the repository:** `spikes/e7-retrieval/`, outside the Cargo workspace like the other spikes (the workspace members are `crates/*` and `apps/*`), with its own lock file and its own dependency tree, so the experiment cannot change the product's `deny.toml` or `Cargo.lock`. Throwaway by rule: it ends in keep, simplify or drop.

## 3. Split of the five days

| Part | Needs | Days | Covers |
| --- | --- | --- | --- |
| **E7a** | Only the Stage 01 schema (S01.14) and synthetic data | 3.5 | Scale, isolation, forget, crash recovery, rebuild, build and runtime on macOS and Ubuntu |
| **E7b** | The frozen retrieval set (S01.09) and, for the image case, the approved local model | 1.5 | Known-answer hit rate against the FTS5 control, one image-retrieval case |

E7a is independent of the real chat import and can run as soon as the schema exists (see the [reforecast](../stage-01-reforecast/README.md)).

## 4. Data

| Set | Purpose | Source | Notes |
| --- | --- | --- | --- |
| Real-embedding text corpus, 10k and 100k chunks | Realistic vector geometry for recall | Public-domain or permissively licensed text (for example Project Gutenberg or Wikipedia text); license recorded per source | Embedded with a pinned small local text-embedding model (candidates: MiniLM-class, bge-small-class; license and hash recorded at pin) |
| Clustered synthetic vectors, 10k, 100k, 1M (optional 5M) | Scale and latency | Gaussian mixture with a controlled number of clusters and dimension | Embedding 1M chunks for real is slow on 4 cores; synthetic vectors support **latency and scale** claims, not **recall** claims. Report them separately |
| Multi-space layout | Isolation | 10 spaces with skewed sizes (one holds 90 percent, the rest small, one empty) | Tests the case where `k` exceeds a space's content |
| Known-answer set | E7b | S01.09 frozen set (at least 20 questions from real history) | Not available yet |
| Image set | Image case | About 500 images with captions, from a source whose license is recorded (for example public-domain collections) | Queries: text to image and image to image |

No private vault, no real chat history in E7a, no cloud model call, no new dependency outside the approved ones.

## 5. Procedure and measurements

For each candidate (FTS5-only control, sqlite-vec in a **separate** SQLite file, LanceDB embedded), per ADR 0018 section 2 and rules 1 to 10:

1. **Recall** at k=10 against an exact brute-force baseline over the 10k and 100k real-embedding sets.
2. **Latency** p50 and p95 at 10k, 100k, 1M (and 5M if cheap), warm and cold cache, single query and 4 concurrent. Compare with the owner-approved target: **p95 under 300 ms at 1M**.
3. **Build and insert:** full build time, incremental insert cost, memory and disk at each size.
4. **Kill recovery:** kill the writer mid-batch ten times at random points; the index opens, canonical state is untouched, and an interrupted build is detected and redone.
5. **Scope isolation (rule 1):** queries as each space; assert no result, count or score depends on another space's vectors; include `k` larger than the space; include the empty space; compare pre-filter, per-space index and (as a negative control) global top-k with post-filter to show the leak and the shortfall.
6. **Forget (rule 4):** insert vectors with a recognizable marker in metadata, forget one deletion unit, then (a) search for it, (b) read the older dataset versions or the SQLite freelist, (c) scan the on-disk files for the marker and for the deleted vectors, (d) run the backend's compaction or `VACUUM`, repeat (c), (e) take a backup copy and repeat. Record where bytes remain and for how long. A candidate that cannot purge on a defined schedule is disqualified.
7. **Rebuild determinism:** delete the index, rebuild from canonical rows with the pinned model, compare results on the query set; record time at 1M.
8. **Encryption (rule 5):** record how each candidate meets it (encrypted volume, file-level encryption, or not at all).
9. **Fusion check:** FTS5 plus vector, simple rank fusion, on the real-embedding set, to see whether vectors add value over FTS5 for the question types.
10. **E7b known-answer:** hit rate against the S01.09 set for FTS5, vector-only and fused; compare with the CI floor from T01.07.
11. **E7b image case:** text-to-image and image-to-image recall on the image set with the approved model; model name, license, source and file hashes recorded before first use; run offline.
12. **Portability:** build and run on Ubuntu and macOS; release cadence and open issues at pin time.

## 6. Image model shortlist (to be verified at pin time)

The owner approved "a local image-embedding model" for this test, without naming one. Candidates found on 2026-12-09, **licenses as stated on public model pages and not yet checked against the original sources**:

- **SigLIP 2** (Google), base size: pages list Apache-2.0; third-party ONNX exports exist, but the preferred weights are the original Google release with a locally recorded hash.
- **OpenCLIP ViT-B/32** (LAION weights): code MIT; the model card for the LAION-2B weights lists MIT.

Pick one for the test; record identity, license text, download source and SHA-256 before use. A different model is a new generation under ADR 0018 rule 2, not a swap.

## 7. Output

- A Build Record with commands, pinned versions and hashes, raw numbers, the isolation and forget results, and a recommendation: keep one backend, simplify to FTS5 only, or drop vectors. Facts in ADR 0018 about the candidates are confirmed or struck there.
- A reusable contract-test suite for `VectorIndex` (S01.16), which survives the experiment even if the harness is thrown away.
- The 1M-scale record needed by T01.20.

## 8. Risks

| Risk | Handling |
| --- | --- |
| Synthetic vectors flatter or punish ANN recall | Report recall only from the real-embedding sets; use synthetic for latency and scale |
| 1M real embeddings too slow on this server | Not needed for the decision; flagged as a gap if the owner wants it |
| Unmaintained sqlite-vec | Report as a risk; the interface rule (rebuildable, replaceable) limits the cost |
| LanceDB retains deleted data in old versions | The forget test exists for this; compaction and version cleanup schedule must be measured |
| Network-denied image run not enforceable here | Run on the reference machine, or record the limitation with the owner's consent |
| S01.09 not ready | E7b waits; E7a proceeds |

## 8a. Owner decisions (2026-12-09, Hermes chat)

1. The image step runs on the owner's reference machine.
2. Pin **SigLIP 2 base** for the E7 image case, subject to the license and hash check in section 6. The best model for production is a separate research task when the time comes.
3. The synthetic-latency plus 100k-real-recall evidence plan is accepted.

## 9. Open points (answered in 8a)

1. Where to run the image step: reference machine or this server offline by configuration?
2. Which image model to pin: SigLIP 2 base or OpenCLIP ViT-B/32? (I would start with SigLIP 2 base if its license checks out.)
3. Is a recall-only result from 100k real embeddings plus latency-only results from synthetic 1M and 5M acceptable evidence for the decision?
