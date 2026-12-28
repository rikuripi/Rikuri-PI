# ADR-0018: Retrieval index boundary and backend experiment

Status: Accepted (boundary rules, section 1) by the owner on 2026-12-09, Hermes chat: "I accept ADR0018's rules." The same day the owner approved the experiment, its two candidate dependencies (for the experiment only), the latency target and a local image-embedding model for the image test. The backend choice is deliberately **not** made here; it is decided by the experiment in section 2 (E7) and recorded as a dated clarification. Clarified 2026-12-24 at the end: the full-text index is in memory only.
Date: 2026-12-09
Owners: Henry Chen (product owner, accepts, and approves any new third-party dependency); Stage 01 implementer
Related requirements/tests: Architecture §4 invariant 4, §20.6, §22, §23; PRD KNOW-009, MEM-006, SEC-023; Stage Plan S01.07, S01.09; [ADR 0002](0002-sqlite-current-state-model.md), [ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md); [knowledge storage review](../../build-records/2026-12-09-knowledge-adrs.md)

The [Foundation-0 ADR starter pack](../../../doc/Rikuri_Pi_Foundation0_ADR_Starter_Pack_v1.0.md) reserved "ADR 0007 — FTS5 baseline + VectorIndex boundary". Number 0007 is now [RIEMS](0007-riems-outcome-driven-execution.md), so this ADR takes that decision under the next free number. The queue in the starter pack should be updated to say so.

## Context / problem

Search is a core product problem (Architecture §23). The plan is FTS5 as the baseline and a `VectorIndex` contract for semantic retrieval, with the implementation left open. Since then the owner has set three requirements that change the question:

- The corpus should be planned to pass **1 million items**, and keep growing.
- Material includes **images** and later audio and video, not only text.
- More than one person or agent will use a node, and others will share selected material. Each person's private boundary must hold ([ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md)).

Embeddings are derived data (locked), but they are made from private content, can be partly inverted back to it, and live in index files. They must obey the same privacy, deletion and isolation rules as their sources. The backend candidates differ most in exactly those properties, not only in speed.

## Decision drivers

- Deleting every index must never destroy knowledge; a rebuild from canonical data must work.
- A person's `forget` must remove their vectors, not only their rows, with proof.
- One person's query must not be able to see, rank against, or count another person's vectors.
- Works embedded, on macOS and Ubuntu, without a server, for one owner at first.
- Few moving parts, a maintained project, a license compatible with the product, and no new dependency without owner approval.
- 1 million items must stay interactive on the reference installation. Proposed target, adjustable by the owner: search p95 under 300 ms at 1 million vectors.

## Options considered

1. **FTS5 only** (the control, always present): exact words, no new dependency. Weak on paraphrase and cannot serve images.
2. **sqlite-vec** (SQLite extension): fits the SQLite stack. It is exact brute-force search without an approximate-neighbor index, so latency grows with the corpus. The project went quiet, then shipped v0.1.9 on 2026-03-31 (latest stable at the December 9, 2026 check; an earlier draft of this ADR wrongly said v0.1.7); the repository was last pushed 2026-05-18. Its health must be re-checked at pin time.
3. **LanceDB** (embedded, Lance columnar format): approximate-neighbor indexes, native storage for images and other large binary data, versioned datasets, runs in-process. Candidate concerns to verify: older dataset versions may keep deleted vectors until cleanup, which interacts directly with the forget contract; its on-disk files need an encryption plan.
4. **pgvector on Postgres**: the likely answer if Rikuri becomes a hosted multi-user service. Not run in Foundation-0. Recorded as the named alternative so a later move is a planned migration, not a rediscovery.
5. **Dedicated vector servers** (Qdrant, Weaviate, Chroma, Pinecone): rejected for Foundation-0. They add a server and a second data store, and the PRD forbids treating a vector database as the brain.
6. **Other embedded ANN libraries** (for example HNSW libraries): only tried if options 2 and 3 both fail the experiment.

## Decision (proposed)

### 1. The `VectorIndex` boundary

Any backend must meet these rules; they are the acceptance test for the interface (S01.07 declares it, this ADR fixes what it must guarantee):

1. **Scope inside the index.** `search` takes a `SpaceScope` ([ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md)). Vectors are partitioned by space (one index per space, or a mandatory pre-filter that keeps `k` results inside the scope). A post-filter over a global top-k is refused: it leaks, and returns too few results.
2. **Provenance per vector.** Each vector records `space_id`, the item and span IDs, modality, embedding model ID and version, dimension, distance metric, privacy class and deletion unit. An index holds one model generation per space and modality. A new model builds a new generation beside the old one and swaps atomically; the old generation is then purged.
3. **Rebuildable.** All vectors can be regenerated from canonical data, deterministically per model version. A rebuild never changes a canonical row.
4. **Forget removes vectors physically.** `forget` deletes the vectors of a deletion unit and the backend purges the bytes (compaction, vacuum or version cleanup) on a defined schedule. The experiment must show where the bytes remain, and for how long, in the index files and in a backup.
5. **Encrypted at rest, or inside an encrypted volume.** Index files contain content-derived data and obey the source's privacy class. The experiment reports how each candidate meets this.
6. **Privacy admission applies to embedding itself.** Content that is Local Only is embedded only by a local model in a proven no-network envelope; Secret is never embedded.
7. **Index files live in `indexes/`, outside `rikuri.db`.** Keeping them out of the canonical database avoids bloating it and its backups, and keeps "delete the index, keep the knowledge" literally true.
8. **Multimodal.** The interface carries a modality. Text and image vectors share an index only if one model embeds both into the same space; otherwise they are separate generations.
9. **Embeddings are never shared between nodes.** A recipient embeds a shared snapshot itself, with its own model and policy.
10. **Visible failure.** An unavailable or stale index degrades to FTS5 and says so, with last-success evidence; a failed vector build cannot hide a stored original or disable baseline search.

### 2. Backend experiment (to run as its own authorized task)

One question: *which backend, if any, should serve Foundation-0 vector retrieval and be the planned path to 1 million items?* Time budget: five working days. Ends in keep, simplify or drop; it does not become production code by itself.

- **Candidates:** FTS5-only (control), sqlite-vec in a separate SQLite file, LanceDB embedded. Pinned versions and licenses recorded at run time. Adopting either dependency needs owner approval first.
- **Data:** the S01.09 known-answer set; a synthetic corpus at 10 thousand, 100 thousand and 1 million chunks, with an optional 5 million point if it is cheap; a small image set for one image-retrieval case using a pinned multimodal embedding model, only if that model is admitted locally. Synthetic or specifically authorized data only; no private vault export, cloud call, or new dependency just to run it (the rule of ADR 0008's research section).
- **Measure for each candidate:**
  - known-answer hit rate against the FTS5 control;
  - recall against an exact brute-force baseline for approximate indexes;
  - search p50 and p95, build time, incremental insert cost, memory and disk at each size;
  - kill-during-write recovery (the index opens, nothing in canonical state is affected);
  - scope isolation, including a `k` larger than the scope's content;
  - the forget test from rule 4, and what a backup of the index contains afterward;
  - rebuild determinism and rebuild time at 1 million;
  - build and runtime on macOS and Ubuntu, and release cadence and open issues at pin time.
- **Decision rule:** the simplest option that passes. If FTS5 alone meets the known-answer threshold at current scale, Foundation-0 ships with FTS5 and the `VectorIndex` stays declared and unused, which matches the Architecture's "optional" wording. If a vector backend is needed, the experiment says which, with its measured limit and the trigger for moving to the next one. A failed forget test or isolation test disqualifies a candidate regardless of speed.
- Claims about LanceDB and sqlite-vec in this ADR are from their public documentation and release notes, **not locally verified**. The experiment is where they become evidence or are struck.

## Consequences

- The interface is fixed by privacy and isolation, so changing backend later moves files, not meaning.
- Per-space indexes cost more storage and build time than one global index; this is the price of isolation and clean per-person forget.
- Choosing no vector backend in Foundation-0 is an allowed outcome.
- Hosted multi-user deployments may need pgvector; rule 1–10 are written so that backend can satisfy them too.

## Security / privacy impact

Vectors are private data. The rules above carry source restrictions into indexes (PRD SEC-023), prevent cross-space reads, and make deletion testable. Residual risks: embeddings can leak approximate content, so index files must be protected like their sources; a version-keeping store may retain deleted vectors until cleanup; the node's hosting provider can read an unencrypted index.

## Data / migration impact

None. No index exists. A new index generation is created and swapped, not migrated in place.

## Rollback or reversal path

Revert this ADR with a reviewed PR. After a backend is adopted, replacing it is: build the new generation from canonical data, verify it against the retrieval set, swap, purge the old one.

## Follow-up tests

- The experiment's measurements, recorded as a Build Record with commands, revisions and outputs.
- A contract test suite that every `VectorIndex` backend must pass (scope, provenance, rebuild, forget, failure fallback).
- An image-retrieval case in the frozen retrieval set, even if the capability lands later.
- Re-run the suite on every chunking, embedding or fusion change (Architecture §23.2).

## Owner decisions (2026-12-09, Hermes chat)

| # | Question | Disposition |
|---|---|---|
| 1 | Latency target (p95 under 300 ms at 1 million vectors) | **Approved.** The owner had no independent target and wants it fast and efficient; the proposed number stands and can be revised from measurements. |
| 2 | The five-day experiment | **Approved** as a bounded task, registered as E7 in the Stage Plan (S01.16). Its stage placement and start are set when the Stage Plan is reconciled; it needs the frozen retrieval set (S01.09) for the known-answer part. |
| 3 | sqlite-vec and LanceDB as dependencies | **Approved for the experiment only.** Adoption into Foundation-0 is a separate owner decision after the results. Pinned versions, licenses and dependency trees are recorded first (AGENTS.md §2, untrusted content), and the experiment runs in a disposable environment. |
| 4 | Local image-embedding model for the image test | **Approved for the experiment.** The model's identity, license, provenance and hash are recorded before use; it runs with the network denied. Keeping it afterward is a separate decision. |

Rules 1–10 in section 1: **accepted** by the owner, 2026-12-09. Adopting a backend (a dependency) remains a separate owner decision after the E7 results.

## Clarification: where the full-text index is (2026-12-24, S01.07)

This ADR fixes where a vector index lives; the full-text index was left open. FTS5 keeps the words of a text and their places, from which the text can largely be read back, and it has no encryption. A file of it in `indexes/` would put in the clear what [ADR 0020](0020-content-encryption-and-crypto-shredding.md) encrypts.

- **The FTS5 index is in the daemon's memory only.** It is built from canonical data at the first search and brought up to date before every answer. Deleting it is what happens at every stop.
- **One index per space**, as in rule 1: with a shared one, another space's words would change the ranking.
- A `forget` removes the unit's words from it before the command answers, so no file or backup that Rikuri makes can hold them. The operating system may still write memory to its swap space, as for any text Rikuri has open.

The price is time and memory: the first search after a start reads every text. The [Build Record](../../build-records/2026-12-24-s01-07-full-text-search.md) has the measurements. If that becomes too slow, the alternatives are an encrypted index file, which needs a new dependency, or a file on a volume the owner has encrypted. Either replaces this section and changes no canonical data.

## What E7a found (2026-12-28, S01.16)

The part of the experiment that needs no real questions was run. **It chooses no backend.** Measurements and limits are in the [Build Record](../../build-records/2026-12-28-s01-16-e7a-retrieval-backends.md). For what this ADR said of the candidates from their documentation:

- **sqlite-vec**, "latency grows with the corpus": confirmed. At 1 million vectors p95 was 521 ms as the package builds it, and 293 ms tuned. Forgetting leaves no bytes with SQLite's `secure_delete` on; without it, IDs stay until `VACUUM`.
- **LanceDB**, "older dataset versions may keep deleted vectors until cleanup": confirmed, and its own `optimize` does not remove them. A stricter purge does; it took 196 s at 1 million. It is fast: p95 6 ms at 1 million made-up vectors, with the files in the system's cache. It does not pass this repository's dependency policy today.
- **Neither encrypts its files** (rule 5).
- Every backend must pass the suite in `crates/rikuri-search/tests/vector_contract/`.
