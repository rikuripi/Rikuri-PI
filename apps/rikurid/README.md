# rikurid — Module Contract

Template C, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md#template-c--module-contract). Stage Plan item S00.07.

## Purpose

The trusted Rikuri daemon: the only process that changes canonical state (Architecture §6.2). It opens the canonical store under a Rikuri home directory, serves the versioned envelope of `rikuri-api` over a local socket and in-process, and runs every command through one kernel (`Kernel::handle`), so both adapters share all kernel code (T00.09).

## Owns

- The kernel: the Stage 00 commands (`system.init`, `system.health`, `task.create`, `task.start`, `task.step`, `task.complete`, `state.show`, `ledger.tail`) and their validation. A client idempotency key on a command that takes none (`system.init`, which has its own built-in key, and the read-only commands) is refused, not ignored.
- The one-transaction path for every consequential command (Architecture §8): idempotency check → state change → event append → idempotency record → candidate check → commit. A retry with the same key returns the stored response and changes nothing; the same key with a changed request is `idempotency_conflict`. The candidate check is Transactional State Evolution's "validate candidate" step (Architecture §43; ADR 0005 and its 2026-10-10 clarification, E1). It validates what the command wrote and appended (`candidate::check_writes`), read from the transaction itself: the store's write list `Tx::written`, and the ledger's events after its newest sequence number when the command began (`rikuri_ledger::after`), so a write or append that the plan does not list is checked too. Every event appended is about a task (and, except `task.created`, a run) the command wrote, and no two carry the same type and idempotency key; every existing task or run written is named by one of those events, and every new one has exactly its creation or start event; each change moves by what its events say (a new task or run starts empty, step and run counts move by the step and start events, a completion records what its completion and verification events say, a completed run does not change); a task that leaves its current run ends that run in the same command; each written task holds the task ↔ run pointer invariants after the change, and a written run that is still running has no completion link, outcome or verification; and each written task's counts match the ledger, counted through the ledger's `(task_id, event_type)` index without reading event rows. On top of these general rules, each task command has an exact spec (`src/candidate/spec.rs`; owner decision 2026-10-10 after verifier round 3): the event types it appends, in order and how many; each event by the owner, succeeded, under the command's key, with exactly the command's references and metadata; exactly the task and run it writes; and every field of them equal to the before-state with only that command's changes applied (the frame rule), so a title, privacy class, deletion unit, project, attempt, status or last run that no rule names cannot change unnoticed. A command with no spec is refused. A step or completion must name the task's own running current run, and a new task's deletion unit must be its own (`rikuri_storage::deletion_unit_size`, an index lookup). With idempotency enforced, the record the command wrote must be its own, under that command and request, pointing at its first event (`candidate::check_recorded`; without it a retry would run again, and under another command a retry would be refused). The records written are read from the ledger by rowid from a mark taken when the command began: with idempotency enforced exactly one, under the command's key, storing exactly the response it returns, so a retry answers as the first call did; with it off, none (`candidate::check_record_written`). Both are chosen by the idempotency mode, never by the kernel's own note that it wrote a record. The answer the command returns (and records for every retry) must name exactly what it wrote: its task, run, version and events, and the steps, outcome and verification it reports; `system.init`'s its owner, Inbox and event (`candidate::check_answer`). Every event appended carries the ledger's current schema version (`rikuri_ledger::EVENT_SCHEMA`). The check's cost grows with the written task's history through the index-only count: roughly 0.1 to 0.2 ms per 1,000 events on the task (from within noise to +0.7 ms per command after 1,000 steps, +0.5 to +1.0 ms after 6,000, +1.9 ms after 20,000), against +2.4 ms at 6,000 without the index (E1 record). A run's step count is checked as a change, not against the ledger's total for that run (owner decision 2026-10-10). `system.init`, which writes the owner and project into an empty store, gets the full replay instead, and its own spec (`candidate::check_init`: exactly one new owner and one new Inbox project with default trust and intent, so no project starts trusted for execution, and its `system.initialized` event by the owner); every other command goes through the write-set rules, which refuse any object kind or event type they do not cover, so a new command fails closed until it has rules of its own. A disagreement refuses the command before promotion (`internal`, "candidate refused before promotion …"), and the store counts it as a failed write. Drift in objects the command did not write is the full replay's to find, at open and on `system.health`. One SQLite transaction is the whole of TSE for a kernel command; explicit candidate/promotion is for multi-store work (ADR 0005).
- The Knowledge Service (Stage Plan S01.14, [ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md)): the writes `space.create`, `concept.create`, `concept.accept`, `concept.alias`, `concept.merge`, `concept.unmerge`, `claim.create`, `claim.supersede`, `relation.create`, `relation.review` and `relation.correct`, and the reads `space.show`, `concept.show`, `concept.find`, `concept.list`, `claim.show`, `claim.list`, `relation.show` and `relation.list` (`src/kernel/knowledge.rs`).
  - Every call runs in the owner's `SpaceScope`, built by the kernel from stored ownership. The author is always the owner; a caller cannot name an author or a space. Writes before `space.create` are refused with what to do; reads are empty.
  - A write uses the same one-transaction path and crash points as a task command, and appends one event (`space.created`, `concept.created`, `concept.accepted`, `concept.alias_added`, `concept.merged`, `concept.unmerged`, `claim.created`, `claim.superseded`, `relation.created`, `relation.reviewed`, `relation.corrected`). Events hold IDs, a space and a status, never a name, label, alias or claim text.
  - `relation.correct` rejects the relation and stores the person's version beside it (owner, 2026-12-22). Strength and dates not mentioned are kept; `clear` removes them. `relation.show` names the correction in `corrected_by`.
  - A privacy class not given is inherited: the strictest of the rows the new one is about. A lower one is refused. Each concept, claim and relation gets a deletion unit of its own.
  - Candidate check (`src/candidate/knowledge.rs`): these rows are not in `Tx::written`, so the kernel reads the rows the command names before the plan runs, and after it requires the one exact event, each named row equal to its before-state with only this command's change, the exact answer, and exactly as many rows changed in the whole transaction as those account for.
  - Replay (`src/health/knowledge.rs`), part of `ledger_consistency`: the ledger's knowledge events are followed in order and compared with every stored row, in both directions. What the ledger cannot contradict, because it must not hold it (words, privacy class, confidence, periods), it does not check. The schema's triggers refuse an update of those columns, but not a row deleted and written again with other words.
- Encrypted content (Stage Plan S01.01, [ADR 0020](../../docs/architecture/adr/0020-content-encryption-and-crypto-shredding.md)): the writes `content.put` and `content.forget` and the read `content.show` (`src/kernel/content.rs`), over `rikuri-content`.
  - A write uses the same one-transaction path and crash points, and appends one event (`content.stored`, `content.forgotten`). No event, answer or idempotency record of a write holds the text or a hash of it. The request hash of `content.put` leaves the text out; a retry's text is compared with the stored content instead, and once that is forgotten there is nothing to compare, so any text under the key gets the first answer.
  - Each text gets a deletion unit of its own, in the owner's space. Content given no class is `local_only`. `content.forget` takes only a unit that holds content, so it cannot seem to forget a task or a concept.
  - The master key is `keys/master.key`, made the first time a home is opened that protects nothing. A problem with the key or its folders stops content only: each content command says why, health is Critical and the start prints a warning. The file is checked again before each `content.put` and on `system.health`: a problem that arises while the daemon runs stops new content, while reading and forgetting go on with the key in memory, so the owner can still save what is stored.
  - Forgetting commits first; then `purge` erases the key and the file. It runs after each forget (also a repeated one) and at each start, never while quarantined. The answer's `erased` says whether it has finished.
  - Candidate check (`src/candidate/content.rs`): as for knowledge, and a stored text is also read back through its keys and file before the commit. Replay (`src/health/content.rs`): content events against content rows, both ways.
- Sources, conversations, messages and spans (Stage Plan S01.02, ADR 0017 §7): the writes `source.capture`, `source.update`, `message.add` and `span.create`, and the reads `source.list`, `source.show`, `source.read`, `message.list`, `message.show` and `span.show` (`src/kernel/sources.rs`), over `rikuri-sources`.
  - A write uses the same one-transaction path and crash points, and appends one event (`source.captured`, `source.updated`, `message.added`, `span.created`). Events hold IDs, kind, class, role, times, counts, positions and the importer's tag, never a text or a title. Both are left out of the request hash, and a retry's words are compared with what is stored, as for `content.put`.
  - Capturing a chat makes its conversation too. `content.forget` of the source's deletion unit forgets every version, title, message and passage of it; the rows and events stay.
  - New text needs the master key's file, checked as for `content.put`. Lists carry no message text. A title that cannot be read is reported as `title_problem` beside the rest.
  - A text read back (`source.read`, `message.show`, `span.show`) carries its provenance, whose instruction authority is always `none`. A title in `source.list` and `source.show` is imported text too, but comes without that label.
  - Candidate check (`src/candidate/sources.rs`): as for content, for each new row and text. Replay (`src/health/sources.rs`): source events against source rows and the encrypted items they stored, both ways.
- Read-only quarantine (owner decision 2026-10-08): when the ledger-consistency check fails, because current state and history disagree or because the check could not run, at open or on any later check, the daemon keeps serving reads and `system.health` (with a Critical `writes` component and a `quarantined` field naming the problem, so health is never green while writes are refused, even after the cause has cleared) and refuses every write with `quarantined` until the owner repairs the store and restarts the daemon. A retry of a request already committed still gets its stored response (owner decision 2026-10-08: a replay only reads). The quarantine lasts for the daemon's lifetime.
- The Stage 00 entities in the object registry: `Owner`, `Project` (untrusted for execution), `Task` (its title is owner content, with a privacy class and its own deletion unit, never copied into an event), `Run` (completion and verification recorded separately). `state.show` lists at most 1000 tasks and sets `tasks_truncated` when there are more.
- Crash points 1, 2, 3 and 6 (Test Strategy §5): before the transaction, after the state write, after commit, before the response. Production uses `NoCrash`; `crash-injection` builds can hang at a point for a SIGKILL harness (its stop marker prints the command's `Progress`), and in-process tests use `rikuri-testkit`'s `CrashInjector`. The vocabulary (`CrashPoint`, `Crashed`, `Progress`, `CrashHook`) lives in `rikuri-domain` and is re-exported here. The kernel tells every hook what the command has done so far (`Progress`: transaction open, state written, events appended, idempotency recorded, committed), read from facts when the point is reached (the store's `in_transaction`, SQLite's change count, the ledger's newest event, the idempotency write), so tests pin where each point sits. `RIKURI_CRASH_AT` must name a known point and a command that writes (only those reach a crash point).
- Health on evidence (Architecture §27.8, §53.7): components `build`, `store`, `ledger_consistency` and `content`; a component that has never succeeded is not Healthy. The store is judged on reads and writes separately, so a successful read (including health's own consistency replay) cannot hide a failing write, and a refused request is not a store failure. The ledger-consistency check replays history against current state at open and on `system.health`, in both directions: each task's and run's links into the ledger, and each ledger event about a task or run back to state (an unlinked completion, an outcome or verification that differs from the ledger, a step count that differs), state's own task ↔ run pointers (a running task has a current run that is a running run of it, every running run is its task's current run, a task's last run exists and is its own), and the owner and project against `system.initialized`. It is also the crash matrix's no-duplicate-effect check (W1).
- The local socket server: one request line per connection, one response line, `REQUEST_TIMEOUT` per read, `MAX_REQUEST_BYTES`. Every request, including one refused before it parses, is logged by command and outcome only, never by parameters; the command name is escaped and bounded so it cannot forge a log line. A stale socket left by a dead daemon is replaced; anything else at the socket path (a regular file, a directory, a symlink) is refused and never deleted.
- The home directory layout: `state/rikuri.db` (via `rikuri-storage`, whose writer lock makes it one daemon per home), `keys/master.key` and `content/encrypted-blobs/` (via `rikuri-content`), and `run/rikurid.sock`. Home defaults to `$RIKURI_HOME`, then `~/.local/share/rikuri`.

- The spare key commands `rikurid key save|check|restore FILE` (`src/keys.rs`, ADR 0020 §8), which run instead of the daemon and need it stopped. They are not socket commands: whatever can reach the socket could ask for the key. The key is never printed. Health and the start say when content is stored and no spare was ever saved.

## Must not own

- Storage mechanics, migrations or the ledger's tables (`rikuri-storage`, `rikuri-ledger`).
- The envelope's shape or error vocabulary (`rikuri-api`).
- Production models, tools, network access and policy beyond Stage 00 commands: later stages. The owner-approved December 4 E2-only fixture executable below is a narrowly isolated test exception, not a production service.

## Trust level / boundary

Trusted. Every request is untrusted input: envelope version, request ID length, command name, parameters and idempotency keys are validated, unknown fields are refused, and error text quoting the request is bounded. The socket and its directory are owner-only: an existing socket directory that group or others can access is refused, because the socket briefly has the umask's mode between `bind` and its `chmod 0600`.

## Canonical data touched

`objects` (owner, project, tasks, runs), the knowledge tables (`space`, `concept`, `concept_alias`, `claim`, `claim_subject`, `rel`, only through `rikuri-knowledge`), the content tables and files (only through `rikuri-content`), the source tables (`source`, `source_version`, `conversation`, `message`, `source_span`, only through `rikuri-sources`) and, through the ledger, `events` and `idempotency`.

## Public contracts / interfaces

Binary `rikurid [--home DIR] [--socket PATH]`, and `rikurid [--home DIR] key save|check|restore FILE` (`--help` prints the usage and exits 0). Library: `Kernel::{open, handle, check_consistency, quarantined, store}`, `KernelConfig`, `KernelError`, `Idempotency`; `Kernel::{content_problem, needs_spare_key}`; `keys::{KeyCommand, run}`; `kernel::{database_path, master_key_path, blob_dir}`; `server::{bind, serve, socket_path, REQUEST_TIMEOUT, MAX_SOCKET_PATH_BYTES}`; `crash::{NoCrash, HangAtPoint}`, and the crash vocabulary `crash::{CrashPoint, CrashHook, Progress, Crashed}` re-exported from `rikuri_domain::crash`; `health::{ComponentHealth, HealthState, report, ConsistencyReport}`; `entities`.

## Allowed dependencies

`rikuri-api`, `rikuri-content`, `rikuri-domain`, `rikuri-knowledge`, `rikuri-ledger`, `rikuri-sources`, `rikuri-storage`, `serde`, `serde_json`, `thiserror`. Test-only: `blake3`, `proptest`, `tempfile`, `rikuri-testkit`.

## Forbidden dependencies

Any network, async runtime, provider or model crate in Stage 00.

## Failure and degraded behavior

A command fails with a typed `ApiError`; storage failures map to `storage_failure`. A crash at any point leaves either no change or the whole change, and the retry with the same key returns the original outcome. A candidate whose writes or events break a general rule or its command's spec is refused with `internal` ("candidate refused before promotion …") while the last known-good state stays authoritative, and counts as a failed write in the store's health; nothing is quarantined for it. Disagreeing state and history found by the full replay, at open or on `system.health`, quarantine writes (above). A second daemon on the same home fails to open (`rikuri-storage`'s writer lock). A build with `crash-injection` reports itself Degraded, and with idempotency off, Critical. A production build that sees the test variables warns that it ignores them.

## Health / last-success signal

`system.health` returns the worst component state, then each component, and `quarantined` when writes are refused:

```text
state / last_attempt / last_success / last_error / consecutive_failures / work_completed:
  build               — Healthy only in the production configuration
  store               — from rikuri-storage's StoreHealth: Degraded after 1–2 failed reads or
                        writes in a row, Critical after 3; reads and writes judged separately.
                        Covers the whole write path: an internal kernel fault inside a write
                        transaction counts here too, and the detail names the cause
  ledger_consistency  — last replay of history against current state
  content             — Critical when content is unavailable (key or folder), or a stored item's
                        file is gone; Degraded while something forgotten is not yet erased
                        from disk, with the reason; files no row names are counted, not deleted
  writes              — only while quarantined: Critical, naming why writes are refused
```

## Architecture / ADR links

- Architecture §6.2, §8, §25.4, §27.8, §42, §53.7; Test Strategy §5 (crash points).
- ADRs: 0001 (IDs), 0002 (store), 0003 (ledger), 0004 (threat model assumptions, Proposed).

## Threat / control links

- Threat: a retried or crash-replayed command applies twice. Control: one transaction with the idempotency record. Tests: `replay_and_conflict`; T00.06 `tests/t00_06_no_duplicate_effects.rs`; T00.07 and T00.08 `tests/crash_matrix.rs`.
- Threat: the daemon keeps writing on top of state it cannot trust. Control: read-only quarantine, sticky, with health Critical throughout. Tests: `disagreeing_state_quarantines_writes`, `quarantine_keeps_health_critical_after_the_cause_clears`, `a_quarantined_daemon_still_replays_committed_requests`.
- Threat: owner content leaks into logs or the audit trail. Control: requests logged by command and outcome only; task titles never copied into events.
- Threat: the owner's knowledge leaks into history that cannot be edited, or into the log. Control: events and answers of knowledge writes carry IDs and statuses only. Tests: `the_owners_words_stay_out_of_history`, `s01_14_kill_9_at_every_point_of_every_knowledge_write_then_one_effect`.
- Threat: a stored text, or a hash that confirms a guess at it, is left where forgetting cannot reach. Control: neither is written outside the encrypted file. Tests: `no_text_or_hash_of_it_is_stored_anywhere`, `s01_01_kill_9_at_every_point_of_every_content_write_then_one_effect`.
- Threat: a new key silently replaces the one that protects content. Control: a missing or wrong key is reported, never remade. Tests: `a_key_problem_stops_content_only_and_says_why`, `a_key_problem_that_arises_while_running_is_noticed_before_anything_is_lost`.
- Threat: the key file is lost. Control: a spare that is proven to open the content when it is saved, checked and used. Tests: `tests/spare_key.rs`.
- Threat: another person's knowledge on the same node is seen, counted or linked. Control: the owner's scope on every call; foreign and missing look alike. Test: `another_owners_space_is_invisible_through_the_service`.
- Threat: a kernel defect writes something other than what was asked. Control: the exact candidate spec. Tests: `src/kernel/knowledge_check_tests.rs`, `src/kernel/content_check_tests.rs`, `src/kernel/sources_check_tests.rs`.
- Threat: health reports green while writes fail, or on liveness alone. Control: reads and writes judged separately; never-succeeded is not Healthy; refusals are not failures. Tests: `store_health_reports_failed_writes`, `refused_requests_do_not_mark_the_store_failed`, `a_store_without_success_is_not_healthy`.
- Threat: starting the daemon destroys a file at a mistyped socket path. Control: only a socket is ever replaced. Test: `bind_never_deletes_a_file_that_is_not_a_socket`.
- Threat: two daemons write one home. Control: the store's writer lock. Test: `one_kernel_per_home`.

## Required tests

- [x] defect regressions — `tests/s00_07_defects.rs` (round 1), `tests/s00_07_round2.rs` (round 2) and `tests/s00_07_round3.rs` (round 3: quarantine stays Critical and sticky after the cause clears, replays of committed requests while quarantined, internal faults inside writes are not green, one log line per request with no forging and bounded envelope errors), plus round 2: `state.show` answers (deadlock regression, with a deadline), shared socket directory refused, socket owner-only, health under failed writes and refusals, replay and conflict, quarantine, one kernel per home, no file deleted by `bind`, bounded parameter errors, keys refused where none is taken, `state.show` truncation
- [x] T00.09 CLI → kernel → repository → ledger as one real path; socket and in-process adapters give byte-identical envelopes and the same exit codes — `apps/rikuri-cli/tests/t00_09_cli_matches_in_process.rs`
- [x] T00.10 smoke checks content, not liveness: a task title in `state.show`, never in the ledger, health healthy, the task after a restart — `scripts/quality/smoke.sh` (a gate step), with its self-test `scripts/quality/tests/smoke-checks-content.sh`
- [x] consistency replay in both directions — `tests/consistency_replay.rs`. Each comparison and condition below has a test that fails when it alone is removed, in a hand-enumerated set of 132 mutants, and `cargo mutants` (27.1.0, default features) on `src/health.rs` and the kernel's W1-path functions reports 0 missed (crash matrix record; the kernel filter was corrected 2026-10-09 to include whole-function replacements, [W1 placement record](../../docs/build-records/2026-10-09-w1-crash-point-placement.md)). The replay reports: a ledger it cannot read ("could not run", which quarantines); per-task created (none or several), stepped and started counts in both directions, and ledger events for a task that does not exist; each run link (start, completion, verification), each with its own test, that is missing from the ledger, of the wrong type, about another run or about another task; a running run with either completion link, a completed run without either, a verification not caused by its completion (caused by nothing or by the start); a second completion or verification with the same outcome, an unlinked start, a changed or dropped outcome or verification, a per-run step count that differs either way (including events missing their task or run ID), ledger events for a run that does not exist, each way task ↔ run pointers can disagree (a created or finished task with a current run, a running task without one, a current run that is missing, not running or another task's, a last run that is missing or another task's, runs without a last run, a running run its task does not point at, a run of a missing task), an owner whose actor or project differs from `system.initialized`, an owner or task row it cannot decode, a missing owner project, a second initialization, a duplicate of any event type under one idempotency key, and owners ≠ one per `system.initialized` are each reported by a test of their own; a legitimate multi-run history (failed, cancelled, a run left running, steps in several runs) is not
- [x] T00.06 no duplicate effect: a property test over random create/start/step/complete sequences with in-process crashes at random points, retries with the same key and duplicate deliveries; every point of every consequential command (`system.init` included) deterministically; and the twin that fails with idempotency off — `tests/t00_06_no_duplicate_effects.rs`
- [x] T00.07 crash matrix (W1): a real `crash-injection` daemon stopped at points 1, 2, 3 and 6 of each consequential command (`system.init` through `task.complete`, 20 cells) and killed with SIGKILL; after an unarmed restart, no change (points 1, 2) or the whole change (3, 6), a clean replay, and one effect after the retry (fresh before commit, replayed after) — `tests/crash_matrix.rs`, the gate's `crash-matrix` step
- [x] health evidence counts consecutive failures and resets them on success (recording this success and the work it covered), judges reads apart from writes (writes first when both fail), turns Degraded after one or two failures in a row and Critical from the third, and a check that cannot run quarantines writes — `tests/health_components.rs`
- [x] crash-point placement (W1): every point of every consequential command sees the progress Test Strategy §5 defines (nothing before the transaction; state written, no event, inside it at point 2; committed with events and the idempotency record at 3 and 6), with idempotency on and off, and a replay reports no write — `tests/crash_point_placement.rs`; the real daemon's stop marker is checked the same way in every crash-matrix cell
- [x] candidate check before the commit (ADR 0005, write-set clarification 2026-10-10): each rule, and each field of a new task and run, has an inline unit test that builds a transaction breaking only that rule (`src/candidate.rs`, 33 tests, including the verifier's round-2 defects D4–D8 as unit cases, a ledger that cannot be read reported as a storage failure, the shared ledger-error mapping pinned on both arms, the idempotency record checked for N6 and N9, and the records written checked for X2, X3, X4 and idempotency off); each command's spec has tests built as the kernel builds each command (`src/candidate/spec.rs`, 17 tests). They plant changes to every event field the kernel sets (eleven on a step's event, plus `task_id` and `run_id` on a completion's second event) and to the schema version the ledger stamps (below the kernel, on a step's and `system.init`'s event); the ledger's own sequence, ID and time are taken as appended. They plant changes to each field of the start, step and completion answers, to `task.create`'s `task_id` and an extra field (its `version` and `event_id` are compared but not planted one at a time), and to `system.init`'s project, actor and event in its answer (R1, R3); to seven task fields a step must not change (title, privacy class, deletion unit, project, runs, last run, status); to a run's attempt (step, start) and steps (completion); to a new task's project, emptiness and deletion unit (N5); and to the run a step or completion names, one condition at a time (N1, N2). They also cover `system.init`'s trust, intent, name, owner project, event and extra writes (N8), and round 3's defects V1–V9 and V11. The comparison is whole-value, so an unplanted field (for example `current_run` on a step) is still compared, but only the planted ones are pinned by a test; `cargo mutants` results in the E1 record; through the kernel, a refusal per comparison with state, history and quarantine untouched, drift in an earlier run the command does not write left to the replay (which quarantines on the next `system.health`), drift on another task not blocking this one, `system.init` into stray state refused, and a refusal counted as a failed write — `tests/candidate_check.rs`
- [x] Knowledge Service (S01.14): each command's effect and refusals, privacy inheritance, scope, list limits, words kept out of history, the four in-process crash points of each write with their progress, a property over random sequences with crashes and retries, each kind of drift between rows and events in both directions with quarantine, and an older home gaining the tables — `tests/knowledge_service.rs`; a plan that does something else, a row, event or answer that differs from its spec, and an extra row changed — `src/kernel/knowledge_check_tests.rs`; SIGKILL at each point of each write, 40 cells — `tests/crash_matrix.rs`
- [x] encrypted content (S01.01): effects, refusals, retries, no text or hash left behind, each key problem, a lost file, an unfinished erase, the four in-process crash points, quarantine, each kind of drift between rows and events, and an older home gaining the tables — `tests/content_service.rs`; planted defects — `src/kernel/content_check_tests.rs`; SIGKILL at each point of both writes, 8 cells — `tests/crash_matrix.rs`
- [x] sources (S01.02): effects, refusals, retries, forgetting, no words or hash left behind, a bad key file, another owner, crash points in-process and by SIGKILL, each kind of drift and impossible event, an older home — `tests/source_service.rs`, `tests/crash_matrix.rs`; planted defects — `src/kernel/sources_check_tests.rs`
- [x] the spare key: lost and restored, typed by hand, damaged, of another home, interrupted; nothing overwritten, deleted or printed — `tests/spare_key.rs`
- [x] T00.08 with idempotency off, the same kill and retry duplicate the create and the oracle reports it and quarantines writes — `tests/crash_matrix.rs`
- [x] a `crash-injection` build is never reported as production, even with nothing armed, an armed one says it is armed, and idempotency off is Critical whatever else is set — `tests/crash_matrix.rs` (`an_unarmed_crash_injection_build_is_not_reported_as_production`, `an_armed_crash_injection_build_says_it_is_armed`, `a_crash_injection_build_without_idempotency_is_critical`), `tests/t00_06_no_duplicate_effects.rs` (`a_kernel_without_idempotency_reports_its_build_critical`)
- [x] T00.12 task, run and event IDs in responses are stable across crash and replay and resolve to their typed ledger events, the owner and project match `system.initialized`, run links and four kinds of ending match the ledger, the title stays out of the ledger, and missing task and run references are refused without an effect — `tests/crash_matrix.rs`

## Documentation / help entry points

This file; rustdoc; `rikurid --help`; `rikuri --help`.

## E2-only preparation exception — December 4, 2026

Owner: **“Approve E2-only endpoint preparation.”** The opt-in Linux
`e2-fixture` feature builds a **separate daemon-package executable**,
`rikurid-e2-fixture`. Normal `rikurid` startup/help/kernel/socket code is unchanged,
even when the feature is enabled; the sibling fixture binary can never start the
kernel. Its code is `src/e2_main.rs`, `src/e2_fixture.rs` and the closed, feature-only
wire types in `src/e2_fixture/wire.rs`. It imports no provider/SDK dependency and
opens no Rikuri home, canonical database, ledger or normal command endpoint.

```sh
cargo build -p rikurid --bin rikurid-e2-fixture --features e2-fixture --target-dir target/e2-fixture --locked
```

The fixture requires explicit `--e2-fixture --socket PATH --task-id ID --run-id ID`.
The absolute socket path must be short enough and its existing, non-symlink parent
must be owned by the process user with no group/other permission. It binds a new
`0600` socket and never replaces an existing name, including stale sockets. It
uses owner-only filesystem access, **not cross-UID peer authentication**; do not
chmod it for Pi or mount the canonical socket. Current Pi UID 65532 connectivity
is unproven and requires a separately reviewed integration/authorization channel.

One connection accepts at most one 4096-byte request line, with strict fields
`task`, `run`, `operation`, `value`; duplicate/unknown fields and non-JSON data
are refused. Exact task/run and fixed value/sequence are checked before reserving
a reply. Allowed sequence: `tool`, `result`, `cancel`, `cancel_seen`. Only three
fixed synthetic model responses and one cancellation acknowledgement exist; this
is not `ModelAdapter`, a real tool executor or production privacy/budget policy.
It has a fixed 45-second lifetime, at most 16 connections and three-second client
waits capped by the absolute remaining lifetime (including slow clients). It
removes only the same socket inode it created, checks removal, and refuses
completion if its grant, successful reply delivery or cleanup is incomplete.
The inode check and unlink are not atomic against a malicious same-UID owner
process; this is not a hostile-same-user filesystem isolation guarantee. `READY`/`COMPLETE` machine
records distinguish endpoint activity, counts and cleanup from any Pi result;
`requests_refused` is observable and not itself an experiment PASS.

`FixtureReply`, its argument enums and fixed literal values form a small typed
first-party boundary, with no Pi SDK or arbitrary JSON payload. An external Rust
test consumer deserializes real process replies and rejects Pi-RPC/extra fields.
This proves only the fixture boundary, not the Stage 04 `HarnessAdapter` contract
or actual Pi routing. The normal kernel API and its authority are never passed
through or exposed by this endpoint.

Verification entry points (first-party only, never Pi):

```sh
cargo test -p rikurid --test e2_fixture --locked
cargo test -p rikurid --features e2-fixture --target-dir target/e2-fixture --locked
cargo clippy -p rikurid --all-targets --features e2-fixture --target-dir target/e2-fixture --locked -- -D warnings
```

[Preparation Build Record](../../docs/build-records/2026-12-04-e2-daemon-fixture-preparation.md).
This exception does not change the [placement ADR](../../docs/architecture/adr/0016-e2-pi-inside-envelope.md),
permit another hosted run, qualify a production/reference backend or close E2.

## Known limitations / explicit debt

- Fixed 2026-10-08, tests-first ([S00.07 record](../../docs/build-records/2026-10-08-s00-07-rikurid.md)): `state.show` deadlocked the daemon; an existing socket directory was not checked; health showed the store healthy while writes failed; `bind` deleted any non-socket file at the socket path; and the smaller items listed in that record.
- One connection at a time with a per-read timeout: a slow or non-reading client can stall the daemon for others. Acceptable while the socket is owner-only (ADR 0004); must change before any caller other than the owner can reach a socket (for example the Pi harness's mounted socket, ADR 0000 September 28 decision 3).
- Fixed 2026-10-08, tests-first ([crash matrix record](../../docs/build-records/2026-10-08-stage-00-crash-matrix.md)): the consistency replay followed only the links state pointed at, so a completion that state forgot or an outcome that differed from the ledger passed; then (verifier round 1) task ↔ run pointers and the owner were not compared at all. Also (verifier round 2): an unarmed `crash-injection` build reported "production configuration"; it is now Degraded, and the gate builds it in `target/crash-injection` so it never replaces `target/debug/rikurid`.
- The crash matrix covers Stage 00's points 1, 2, 3 and 6. Tool, budget and backup points (4, 5, 7, 8) arrive with those systems, and all eight rerun at release (Stage Plan T00.07). Points 3 and 6 differ only for `content.forget`, whose purge runs between them; for every other command nothing runs between the commit and the response inside the kernel. Each point's position is pinned too: the hook receives `Progress` read from facts when the point is reached (the store's `in_transaction`, SQLite's change count, the ledger's newest event, the idempotency write), and the placement tests fail if a point moves ([W1 placement record](../../docs/build-records/2026-10-09-w1-crash-point-placement.md)).
- The pre-commit candidate check covers what a command writes. Drift already in state that the command does not write (an earlier run's outcome, another task) is found by the full replay at open and on `system.health`, after which writes are quarantined; until then commands on other objects keep committing (owner decision 2026-10-10, ADR 0005 clarification).
- The candidate check sees the writes the repository lists (`Tx::written`) and every event and idempotency record added after the marks taken when the command began (read from the ledger, so an append outside the plan is covered). It runs once, after the plan, the events and the record. Writes outside its window are refused, not checked: the kernel seals the transaction with the same three marks (SQLite's change count, the newest event, the newest idempotency record), so a replay answered from a stored record must leave every mark where the command found it, and nothing may move a mark between the check and the commit; either refuses the command with `internal` and rolls it back (E1 M1; closes when PR #87 merges; [record](../../docs/build-records/2026-12-20-e1-m1-post-check-tripwire.md)). The kernel writes objects only through `SqliteRepository` (no SQL on `objects` in `src/`); an object write made any other way would not be checked before the commit. The replay afterwards sees only what the ledger can contradict (counts, links, pointers, outcomes); a change to a title, privacy class, deletion unit or project made that way would go unnoticed (verifier round 3, V10).
- `src/candidate.rs` (1754 lines: 572 of code, 1182 of inline unit tests, 33 tests) and `src/candidate/spec.rs` (1719 lines: 535 of code, 1184 of tests, 17 tests) are both over the 1200 that needs a reason. Each file's code is well under the 800-line review mark; the length is tests, kept inline as every unit-test module in the workspace is. Moving each file's tests to their own file is a reasonable later tidy-up.
- The replay reads every knowledge row and event at open and on `system.health`, so both grow with the store. Measured under T01.20.
- Opening a home with this build moves its knowledge schema to version 2. An earlier build then refuses to open it, so going back needs a copy of the home made before.
- Opening a home with this build adds the content tables and the key file. The build before it still opens that home; it leaves stored content alone and cannot read it.
- **Losing `keys/master.key` and its spare loses the stored content**, and a copy of the whole home holds both the lock and the key. A backup that leaves `keys/` out comes with S01.10.
- A key file lost while the daemon runs cannot be saved from its memory: read out what matters, or restore the spare after stopping it.
- A source's text, title and message must each fit one request (64 KiB), and a chat is stored one message at a time: importers (S01.03) bring more. Whoever captures the same chat twice gets two sources.
- `source.show` gives every version at once, and `source.list` reads every version of each source it lists, so both grow with the number of versions.
- Once a source is captured, an earlier build refuses to write in that home (quarantine): it does not know the events. It can still read what it knows.
- The text of a request passes through memory (the request line, its JSON) that is not wiped, unlike keys and what `rikuri-content` reads.
- Health says a stored item's file is there, not that it is intact: a damaged one is found when it is read.
- `content.put` texts have no list (sources do), and `content.forget` reaches only the content itself, not a claim or concept made from it (S01.10).
- Nothing imports or derives relations yet, so none is waiting for review.
- Unix only (local socket); Windows arrives with Windows support (product Stage 9).
