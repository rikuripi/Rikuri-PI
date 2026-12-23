# Build Record — S01.01 encrypted content, second slice (`rikurid` and the key file)

| Field | Value |
| --- | --- |
| Change | `rikurid` keeps the master key in a file and can store, read and forget encrypted content; `rikuri content` |
| Date | 2026-12-23 |
| Author / agent session | Claude Code project session "Encrypt Rikuri's stored content" |
| Branch | `claude/s01-01-content-service-179801769231548` |
| Base | `a6d35eb` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.01. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md), ADR 0003, ADR 0005; Stage Plan S01.01, T01.09 (the part without search and projection) |
| Risk tier | **High-risk**: encryption keys, private data, canonical state, a migration that existing homes receive |
| Status | Merged by the owner as [PR 106](https://github.com/rikuripi/Rikuri-PI/pull/106) before the independent review, then [PR 107](https://github.com/rikuripi/Rikuri-PI/pull/107) with the review's repair. Review round 2 passed. S01.01 is not complete: see "Not yet proven" |

## 1. Plan — Task Contract

1. **Outcome:** The owner can store a private text in Rikuri, read it back and make it unreadable for good, with the key made and kept by Rikuri itself.
2. **Scope:** Stage Plan S01.01, **second slice**. High-risk.
   - `rikuri-content`: refuse a zero or negative key slot (first slice's backlog); the master key file (create once, read, refuse if unsafe or missing); the reads the daemon needs to check itself (one unit and its items, every row for the replay, missing files).
   - `rikuri-api`: `content.put`, `content.show`, `content.forget` and their parameters. Its client answers `invalid_request`, not `daemon_unavailable`, for a request over the size limit, which it never sends: storing text makes that likely.
   - `rikurid`: registers the `content` migration; the three commands; one event for each write; each write's candidate spec; content in the ledger-consistency replay; `purge` after a forget and at start; a `content` health component.
   - `rikuri-cli`: `rikuri content put|show|forget`, with the text read from standard input.
   - ADR 0020 §7 records the owner's choice.
   - Not included: a passphrase or keychain; changing or copying the master key (S01.10); forgetting a task, concept or claim, and `rikuri forget <id>` across everything (S01.10); importers and items over the request limit (S01.03); a list of content (S01.02 sources); search, projection, backup.
3. **Done when:**
   - Text put through the real `rikuri` and `rikurid` reads back after a restart, and after `forget` cannot be read, its key is in neither the database nor its log, and its file is gone.
   - SIGKILL at each Stage 00 crash point of each content write leaves no change or the whole change; the retry gives one effect; an interrupted purge finishes at the next start.
   - Neither the text nor a hash of it reaches the database, ledger, idempotency record or daemon log.
   - The key file is made once, owner-only, before any content; it is never replaced, and a missing, wrong, damaged or shared one stops content, not the rest of Rikuri, and shows in health.
   - A write whose rows, event or answer differ from its spec is refused before the commit; content rows that disagree with the ledger, in either direction, quarantine writes.
   - A home made before this change opens, gains the tables and stays healthy.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** ADR 0020 and Stage Plan S01.01 (AGENTS.md §6, "Continuing work"); the owner's choice of a private key file (decision card, 2026-12-23). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party dependency. One independent check. **The owner merges this change.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured; usage is reported at the end.

### Design decisions (agent choices, for the owner to confirm by merging)

- **The key file is `HOME/keys/master.key`**, apart from the database and the content. One line of text, so the owner can copy it to paper or a password manager. Rikuri makes it the first time it opens a home with no protected content, and never makes a second one for a home that has some.
- **A key problem stops content only.** Tasks and knowledge keep working; health is Critical and says why.
- **No hash of the text in the idempotency record.** Other commands record a hash of the whole request. For `content.put` that would survive forgetting and confirm a guess (ADR 0020 §2), so the text is left out of the hash, and a retry's text is compared with the stored content instead.
- **Content nobody classified is `local_only`**, the domain's rule for unclassified content.
- **`content.forget` names a deletion unit that holds content.** Other IDs are refused, so it cannot seem to forget a task or a concept.
- **"Forgotten" and "erased" are separate answers.** The recorded answer says forgotten; `erased` says whether the purge has finished at the time of the answer.

## 2. Build

- `rikuri-content`: `key_file.rs` (the master key's file), `rows.rs` (rows without keys or hashes, for the daemon's checks), `missing` and `check_keys`; the key table refuses a slot below 1.
- `rikuri-api`, `rikuri-cli`: three commands. A request over 64 KiB is `invalid_request`, before anything is sent.
- `rikurid`: `kernel/content.rs` (commands, purge, health), `candidate/content.rs` (exact effect), `health/content.rs` (replay). The shared part of the knowledge check, `Effect::compare`, moved to a function that both use; its rules did not change.
- One path for all writes: `Kernel::consequential` takes knowledge and content writes through the same steps, and content adds only the text comparison on a retry and the purge after a commit.
- Dependencies: no new third-party package. `serde` joins `rikuri-content` and `blake3` joins `rikurid`'s tests; both were in the workspace.

**Rollback:** revert the merge. The home keeps its content tables, key file and encrypted files; the build before this one opens it, runs healthy and leaves them alone, and a later build reads the content again (tried with both builds, section 4).

## 3. Debug

- **Red first:** the zero or negative key slot, `9cbba47` then `be11bcd`. The other tests were written after the code; the mutants show whether they notice a break.
- **Found while building, before any review:**
  - A key file with extra bytes after 256 was accepted, because only the first 256 were read. The length is now checked.
  - Content's health check first ran in a read of its own, which succeeded where the replay had failed and hid that from the store's health. An existing test caught it. It now runs inside the replay's read.
  - The start warning cut off its reason after 64 bytes, before the useful part. A new test caught it.

### Review round 1: one Important finding (repair cycle 1 of 2)

**The key file was checked only at start.** If it was lost, damaged, replaced or shared while `rikurid` ran, health stayed Healthy and `content.put` went on succeeding with the key in memory. After the next stop that content could never be read again. This was in merged code; no real data is known to have been stored with it.

- **Red first:** the test `a_key_problem_that_arises_while_running_is_noticed_before_anything_is_lost`, then the fix.
- **Fix:** the file, its folder and the content folder are checked before each `content.put` and on `system.health`. A problem refuses new content, and health is Critical at once.
- **Clarified "Done when":** a problem found *at start* stops all content commands, because there is no key. One that arises *while running* stops new content only. Reading and forgetting go on with the key in memory: that is the owner's last chance to save what is stored.
- **What stays:** a file lost in the instant between the check and the commit is seen by the next check.
- **Class:** a condition checked once at start and assumed afterwards. The content folder's permissions were the other case, fixed with it.
- **Test change after the red commit:** one expected message says "not the key in use" instead of "not the key"; a type alias for Clippy.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence |
| --- | --- | --- |
| Reads back after a restart; after a forget the key, the file and the text are gone | Pass | `a_text_reads_back_until_it_is_forgotten_and_is_then_gone`; the real `rikuri` and `rikurid`, by hand |
| Kill at each crash point leaves none or all; one effect; an interrupted purge finishes at the next start | Pass | `s01_01_kill_9_at_every_point_of_every_content_write_then_one_effect` (8 cells, SIGKILL), `every_crash_point_of_every_write_recovers_with_one_effect` |
| No text or hash of it in the database, ledger, idempotency record or log | Pass | `no_text_or_hash_of_it_is_stored_anywhere`; the SIGKILL cells search every file of the home and the log |
| The key file: once, owner-only, never replaced; a problem stops content only | Pass | `crates/rikuri-content/tests/master_key.rs`, `a_key_problem_stops_content_only_and_says_why` |
| A wrong effect is refused; drift quarantines | Pass | `src/kernel/content_check_tests.rs`, `the_replay_finds_every_kind_of_drift`, `the_replay_finds_events_that_cannot_have_happened`, `quarantine_stops_content_writes_and_erasing` |
| An older home gains the tables and stays healthy | Pass | `an_older_home_gains_content_and_stays_healthy` |

- **By hand, real `rikuri` and `rikurid`:** put, restart, show, search of the home for the text (none), then the build at `a6d35eb` on the same home (opens, healthy, creates a task, does not know `content.show`), then this build again: show, forget, `erased: true`, refused, no file left. With `keys/` moved away: the warning and refusals name the missing file, and tasks still read.
- **Mutants** on the changed lines (`cargo mutants --in-diff`, tests of the four changed packages): 170, 127 caught, 38 unviable, 5 missed. Three are now closed with tests: printing a `content.put` never shows its text, a key path that cannot be looked at is not called missing, and the key file's size limit. Two stay: `|` for `^` on bits that never overlap is the same function, and which directories are synced shows only in a power cut.
- **Test changes:** those three additions. No existing test was loosened.
- **CI `Full gate (Ubuntu)`** on `14ce233`, before those three tests: [success](https://github.com/rikuripi/Rikuri-PI/actions/runs/51300121875/job/158472774102).
- **Not yet proven:** power loss; the macOS run; timing side channels; speed with much content; T01.09 and T01.10 in full.
- **Independent verifier, round 1** at `b05c083`: **FAIL**, the finding above. Everything else in "Done when" held against the real programs, including 60 random SIGKILLs during forgets, 12 rounds of SIGKILL under six concurrent puts, 260 puts with 121 forgets searched for leftover keys, and four daemons racing to make one key. Its gate passed 15 of 15; its mutation run missed only the two above.
- **After the fix**, at `f261712`: `scripts/quality/full-gate.sh` `RESULT: PASS (15 steps)`; CI `Full gate (Ubuntu)` [success](https://github.com/rikuripi/Rikuri-PI/actions/runs/51364698160/job/158693735442); 9 mutants on the fix's lines, 5 caught, 4 unviable, none missed.
- **Independent verifier, round 2** at `f261712`: **PASS**, no Important finding open. It repeated each way of losing or spoiling the key file with the real programs, confirmed that the red commit fails for the right reason, and found the clarified "Done when" sound. The owner merged PR 107 while this pass was running; what was merged is what it checked.

## 5. Close Out

- **Outcome:** the owner can store a private text in Rikuri, read it back, and make it unreadable for good.
- **Limits used:** one repair cycle of two, two review rounds of two.
- **Safety:** existing homes gain the content tables and a key file when first opened by this build. No live node was involved. Losing `keys/master.key` still loses the content, so real data waits for the recovery copy (S01.10).
- **Artifacts:** scratch clones, homes and mutation output were outside the repository.
- **Next:** the recovery copy of the master key (S01.10) before any real import; S01.02 sources can go on beside it.

## Skipped / Deferred — visible, never silent

| Item | Disposition | Reason | Reactivation |
| --- | --- | --- | --- |
| Recovery copy of the master key; backup without `keys/` | Deferred | S01.10 | Before real data is imported |
| Health checks that a stored file exists, not that it is intact | Backlog (review nit) | Reading every file on each health call grows with the content. A damaged file is refused when read | S01.10 or T01.20 |
| With `content_space_key` rows deleted by hand and the key file gone, a new key is made | Backlog (review nit) | Only hand-written SQL reaches it, and that content was already lost | With the next change to `key_file.rs` |
| A named pipe put in place of a content file makes the daemon wait | Backlog (review nit) | Needs the owner's own account | With the next change to `files.rs` |
| Forgetting needs some free disk space | Backlog (review nit) | It is reported, and nothing is lost | When space is managed |
| A retry of a stored `content.put` is refused while the key file is bad | Backlog (review nit) | It is marked retryable, and gives the first answer once the file is back | With the next change to `kernel/content.rs` |
| On a home with no content, a lost key file is reported as if content needed it | Backlog (review nit) | Wording only; a restart makes a new key | Same |
