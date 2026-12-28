# Build Record — S01.16: E7a, which retrieval index backend passes without the real questions

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-28
- **Stage item:** S01.16, the first of the two parts of experiment E7 ([plan](../../doc/research/retrieval-backend-experiment/README.md) §3), and the `VectorIndex` contract suite
- **Risk tier:** routine: tests, a spike outside the workspace, and documents. Nothing shipped changes.

## 1. Plan — Task Contract

1. **Outcome:** The owner learns which search-by-meaning engines keep the ten rules of [ADR 0018](../architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md) and stay fast at 1 million items, so that the real questions are the only thing the choice still waits for.
2. **Scope:** a reusable contract suite for `VectorIndex` in `crates/rikuri-search/tests/`; the throwaway harness `spikes/e7-retrieval/` with sqlite-vec and LanceDB behind that trait; the measurements 1 to 9 and 12 of the plan's §5; their record. Not included: E7b (known answers from the owner's history, S01.09; the image case, which the owner placed on the reference machine), the choice of a backend, any change to what `rikurid` does, T01.20 (a record about the canonical database, not about vectors).
3. **Done when:** the suite passes for an exact index kept in the test, and fails for that index with each planted defect; both candidates have run it; recall, latency, build, insert, kill, isolation, forget and rebuild are recorded with commands, versions and hashes, and what could not be run is named; the full gate passes; one independent check has no Important finding.
4. **Authority:** the owner approved E7, its five days, sqlite-vec and LanceDB for the experiment only, and its evidence plan (ADR 0018, Owner decisions; plan §8a). Repository tools, own branch, commits, push, pull request. Network only to fetch pinned packages and public data; candidates and what they pull in are built and run with the network denied, without secrets, seeing only the spike's folders.
5. **Limits:** one task; two repair cycles; two review rounds. The plan gives E7a 3.5 days.

**Kill criterion, from the register, unchanged:** a candidate that fails the isolation or forget test is disqualified; if FTS5 alone meets the known-answer floor at current scale, FTS5 ships and `VectorIndex` stays declared and unused.

I will know this works when the suite tells a good index from each planted bad one, and says the same thing about a candidate each time it runs.

**Documents read first** (owner, 2026-12-26), at `d96e26a`: `AGENTS.md`, `REVIEW.md`, the Stage Plan (Stage 01, Experiment register), the PRD (KNOW-009, MEM-006, SEC-023), Test Strategy where it speaks of `VectorIndex`, ADR 0018, the E7 plan and the Stage 01 reforecast.

**Why this item, when three earlier records say it waits for S01.09.** They are right about the choice and not about the experiment. The E7 plan (§3, §8) and the reforecast (§5) split it: E7a needs only the schema of S01.14, which is finished, and synthetic data; E7b needs S01.09. The packages were approved on December 9, 2026.

## 2. Design

- **The suite** (`crates/rikuri-search/tests/vector_contract/`) has 18 rules, each named after its number in ADR 0018 §1. A backend's test gives it a function that opens an index in a folder. It judges what an index can break by itself: rules 1, 2, 3, 4, 6, 8 and 10. Rules 5, 7 and 9, and how near an approximate index comes, are not for it.
- **It is tried on an exact index with 23 defects planted,** one at a time, that lives only in the test. Each defect must be noticed by the rule it belongs to, and each rule has at least one.
- **Three sentences were added to the contract** in `src/vector.rs`, where it was silent and the suite had to decide: a number that is not finite is refused; a refused batch leaves nothing behind; a space without a promoted index is an error and never an empty answer.
- **Both candidates sit behind the same code** for generations and promotion, with one store for each space, so what differs in the results is the candidate.
- **A third contender was not in the plan:** all vectors in memory, compared one by one in plain Rust. It was needed as the exact answer for recall, and its times say what a package has to beat.
- **My reading of the approved plan:** embedding real text needs a program that runs the model. `onnxruntime` and its helpers were used for that in the box, and are in no lock file.

## 3. Implement

- New: the suite, `tests/vector_index.rs`, `spikes/e7-retrieval/` ([README](../../spikes/e7-retrieval/README.md)). `spikes/` is outside the workspace; the product's `Cargo.toml`, `Cargo.lock` and `deny.toml` are unchanged.
- Changed: comments in `crates/rikuri-search/src/vector.rs` and the Module Contract. No behaviour.

### What was pinned

| What | Version | License | SHA-256 |
| --- | --- | --- | --- |
| sqlite-vec | 0.1.9 (March 31, 2026) | MIT / Apache-2.0 | `d0ba424237a9…` in the spike's lock file |
| LanceDB, with Lance 15.0.0 | 0.42.1 (November 30, 2026) | Apache-2.0 | `b058a057ef59…` in the spike's lock file |
| all-MiniLM-L6-v2, ONNX, 384 dimensions, from Chroma's public bucket | file of March 30, 2023 | Apache-2.0, as known; the archive carries no license text | `913d7300ceae3b2dbc2c50d1de4baacab4be7b9380491c27fab7418616a16ec3` |
| WikiText-103, from fast.ai's public bucket | file of October 8, 2018 | CC BY-SA, as known; the archive carries no license text | `27b89e94d98a9f9db74588a2e75b04378ee21569ce55d329d3e73e27d0952551` |
| SciFact, from its authors' public bucket | file of January 26, 2021 | CC BY 4.0 and ODC-By, as known; the archive carries no license text | `11c621288d41ac144d29b13b0f8503b3820b7d6e8b1f6ff24dff335c196d76be` |
| onnxruntime, tokenizers, numpy | 1.32.0, 0.23.3, 2.6.0 | MIT, Apache-2.0, BSD-3-Clause and others, as their packages say | `02ea12a2…`, `376851d2…`, `f70aa880…` |

None of the texts or the model is in the repository.

**The box** (`sealed.sh`): packages were fetched first, which runs none of their code, then built and run without network or secrets, as another user. `sealed-check.sh` tries eight forbidden things; all were refused.

- The contract, the suite and the harness reached `main` with [PR 146](https://github.com/rikuripi/Rikuri-PI/pull/146), which the owner opened and merged while the measurements ran; its Ubuntu gate was green, and the macOS tests on `main` after it. The results came after it, with a tuned setting for sqlite-vec and the timing of the word search, in [PR 147](https://github.com/rikuripi/Rikuri-PI/pull/147), which was merged before the independent check had ended. Its corrections are in the pull request after that.

## 4. Verify

Cloud container, 4 cores, 15 GB of memory, Ubuntu, Rust 1.98.1. No other work ran during the timings, except where said.

### The rules

| | sqlite-vec | LanceDB |
| --- | --- | --- |
| Contract suite | 18 of 18 | 18 of 18, with the strict purge below; also with each approximate index forced on, which the suite's sizes do not reach by themselves (run by the verifier) |
| Ten people, 100,000 vectors, one with nine tenths and one with none | nothing of another person, no answer changed by the others, none too short | the same |
| Forget, then search | not found | not found |
| … bytes in the files before the purge | none left (with `secure_delete`; without it the IDs stay until `VACUUM`) | **all left**, in the files and in a copy made then |
| … bytes after the purge | none | none with the strict purge; **all left with LanceDB's own `optimize`** |
| 41 kills, at times spread over build, promote, insert, forget and purge | whole each time (3,000 vectors) | whole each time (3,000 vectors, and 5,000 with an approximate index; at 5,000 none came during an insert) |
| Built twice, 100,000 real / 1 million made-up | the same answer to 300 / 300 of 300 questions | to 292 / 299 of 300 |

- **Control for the ten people:** choosing everybody's ten nearest first and filtering afterwards left a small person 0.14 of 10 hits.
- **LanceDB's own `optimize`** keeps files with under a tenth deleted, and old versions for a week. The strict purge sets the first to zero and removes every old version at once, which LanceDB allows only while nothing else uses the table.
- **What the scan for bytes cannot see:** LanceDB packs text, so at 20,000 vectors IDs were not visible before the forget either, and their absence later proves nothing there; in the suite's smaller files they were visible, and gone after. Its usual index keeps codes instead of vectors. The same test with an index that keeps the vectors as they are (`ivf_hnsw_flat`) showed none after the purge.
- **Damage:** the suite overwrites or halves whole files, and both refuse those. Single changed bytes are another matter: with the signs of one stored vector flipped, both answered wrongly without an error (tried by the verifier). Neither checks what it stored.
- **An early kill run looked broken and was not:** at 6,000 LanceDB vectors the harness asked for only 4,000 and then missed the rest. Corrected, it is whole after 41 of 41 kills (run by the verifier).
- **Encryption (rule 5):** neither encrypts its files. Either would need an encrypted volume, or encryption of our own.

### Speed and recall

Ten nearest of 384 dimensions. Times in milliseconds, p50 / p95, with the files in the system's cache; 300 questions. The owner's target is a p95 under 300 at 1 million.

| | 10,000 real | 100,000 real | 1 million made-up | … four at once |
| --- | --- | --- | --- | --- |
| In memory, plain Rust, 1 thread | 0.6 / 0.8 | 15.6 / 16.4 | 153 / **165** | not measured |
| … 4 threads | 0.3 / 0.3 | 3.8 / 4.2 | 39 / **41** | not measured |
| sqlite-vec, as the package builds it | 4.4 / 4.5 | 52 / 53 | 516 / **521** | 532 / 591 |
| sqlite-vec, built with `-DSQLITE_VEC_ENABLE_AVX -mavx`, unit vectors by distance | not measured | 29 / 30 | 280 / **293** | 307 / 340 |
| LanceDB, `ivf_hnsw_sq` | 3.1 / 3.5 | 4.0 / 4.5 | 5.8 / **6.3** | 13 / 17 |

| At 1 million, made-up | sqlite-vec | LanceDB, `ivf_hnsw_sq` | In memory |
| --- | --- | --- | --- |
| Build | 19 s | 207 s | 9 s, most of it making the vectors up |
| Disk | 1.7 GB | 2.2 GB | none |
| Peak memory: build / whole run | 0.3 / 1.8 GB | 2.8 / 5.3 GB | 1.5 GB |
| First question after opening, files not in cache, p50 / p95 | 1,531 / 1,664 ms | 780 / 803 ms | not measured |
| 10 more vectors, p50 | 0.7 ms | 51 ms | not measured |
| Forget 100, then purge | 0.2 s, 5.5 s | 0.02 s, 196 s | not measured |

**The control, today's word search** (FTS5 in memory, the tokenizer of `rikuri-search`), on the same Wikipedia passages; the questions are first sentences of other articles. Beyond 100,000 the passages come again.

| p50 / p95, ms | 10,000 | 100,000 | 1 million |
| --- | --- | --- | --- |
| All words of a sentence, as today | 0.5 / 1.0 | 1.6 / 3.6 | 5.6 / 20 |
| Any word of a sentence | 16 / 41 | 154 / **395** | 1,587 / 4,169 |
| Any of its first 5 words | 5.0 / 6.7 | 50 / 68 | 547 / 744 |

For the first minutes of the 1 million run a second copy of it ran beside it.

- **Recall at 10, 100,000 real:** sqlite-vec and LanceDB without an index 1.000; LanceDB `ivf_hnsw_sq` 0.997; `ivf_pq` 0.805, with its default settings, 20 probes and refine 5. Made-up vectors support no claim about recall (plan §4).
- "Whole run" includes the exact answers the harness computes for recall, about 1.5 GB of it.
- The contract suite fails for the AVX setting on one rule, the metric: it is right only for vectors of length 1, which the caller would have to ensure. During the 1 million run of that setting a contract check of a few seconds ran beside it.
- 5 million was not run. The plan has it as optional, and LanceDB took 5.3 GB at 1 million, the harness's own share included.

### Do vectors find what words do not?

SciFact: 693 claims, 5,183 abstracts, and people's marks of which abstract answers which claim. A public stand-in, not the owner's questions.

| An answer among the first | 1 | 5 | 10 |
| --- | --- | --- | --- |
| Words, all of them must be there, as Rikuri searches today | 0.081 | 0.081 | 0.081 |
| Words, any of them | 0.772 | 0.902 | 0.951 |
| Vectors | 0.671 | 0.898 | 0.929 |
| Any word and vectors, fused | 0.772 | 0.922 | 0.960 |

**Today's word search is what fails here, and either change alone recovers most answers.** Any word is a little ahead of vectors, mostly in first place, and vectors on top of it add 0.009 at 10. Vectors on top of today's search give 0.690, 0.902 and 0.932 (measured by the verifier). These claims share many words with their abstracts, and are English and scientific; the owner's questions to old chats may not be like that. The Module Contract already leaves this question to S01.09. **It is not free:** a sentence whose every word may match is slow (the control above), so common words would have to be left out.

### What adopting one would mean here

| | sqlite-vec | LanceDB |
| --- | --- | --- |
| Packages in the lock file | 24, with SQLite | about 560 |
| The product's `cargo deny` policy | passes | **fails:** 3 licenses that are not allowed (MPL-2.0, CC0-1.0, BSL-1.0) and 5 unmaintained packages |
| Releases | latest stable March 31, 2026; an alpha on May 18, nothing since | 9 since July, the last on November 30, 2026 |
| Other | registering it takes `unsafe`, which the workspace forbids; at most 4,096 hits | first build 18 minutes here; needs `protoc` |

### Not proven

| Item of the plan's §5 | Why |
| --- | --- |
| 10, known answers | Waits for the owner's questions (S01.09) |
| 11, the image case | The owner placed it on the reference machine; the model's host is also blocked here |
| 12, macOS | Not built or run. The Mac runner is the owner's machine and no place for unreviewed packages |
| 12, open issues of the candidates | Not looked up: other repositories are outside this task's GitHub access |
| Power loss | SIGKILL only, as in the crash matrix |

### Recommendation, for the owner to decide after E7b

1. **Add no vector package now.** The register's rule stands: if word search meets the floor on the real questions, it ships alone. The public stand-in points that way, once a question no longer needs every word. How to loosen that without the slowness above is for S01.09, with the real questions.
2. **If vectors turn out to be needed, begin with exact search in our own code.** It met the target at 1 million here without a package. It needs 1.5 GB of memory at that size, and a place to keep the vectors encrypted, which is not designed.
3. **LanceDB is the way beyond that,** when memory or time no longer suffices. It needs the strict purge and a decision on its licenses first. **sqlite-vec is not recommended:** it is slower than the plain Rust beside it at every size measured.

Neither candidate is disqualified by the isolation or forget test. The choice is **not made** here.

### Risk note: protected paths

- **Stage Plan:** a dated note on S01.16, which stays unticked, and a partial Outcome for E7. The claim, method, kill criterion and order are unchanged.
- **ADR 0018:** a dated section with what E7a found; the rules and the owner's decisions are unchanged.
- **Not touched:** the guard, its policy, CI, the quality scripts, `REVIEW.md`, `AGENTS.md`.

### Independent verifier, round 1, at `bc8c5dd`, with PR 146: PASS, no Important finding

It read the gate's result (15 steps, pass; [CI](https://github.com/rikuripi/Rikuri-PI/pull/147) green), ran the suite and kills again, and compared the numbers with the raw logs. Nits, all corrected in the text above, the Stage Plan, ADR 0018, the suite's comments and the spike's README: loosening the word search was said to help "far more" than vectors, which the table does not show; the Stage Plan did not say that macOS is owed; what the suite does not see (small damage, an index that begins above its sizes); how the kills were spread; and seven small ones.

## 5. Close Out

- **Outcome:** both candidates keep the rules an index can break by itself, LanceDB with a strict purge; one of them, and exact search without a package, stay under 300 ms at 1 million as built, and sqlite-vec only when tuned. No backend is chosen.
- **Evidence:** §4.
- **Safety:** no product behaviour changed; no package was added to the product; public and made-up data only; third-party code ran without network. The scratch folder is on a disposable container.
- **Limits used:** no repair cycle; one review round.
- **Status:** E7a done, except what "Not proven" names. S01.16 stays open.
- **Next:** S01.09, which needs at least 20 real questions from the owner; then E7b.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Known answers, image case, macOS, open issues of the candidates | Not proven | See the table in §4 | E7b |
| Letting a question match without all its words | Backlog | Needs the real questions, and a way to stay fast | S01.09 |
| A check that notices small damage in a vector index | Backlog | No backend is chosen | With the first backend |
