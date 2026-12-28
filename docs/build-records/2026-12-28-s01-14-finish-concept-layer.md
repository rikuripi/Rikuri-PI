# Build Record — S01.14 concept layer, last slice (retire a concept, privacy after a merge, other people's spaces)

## 1. Plan — Task Contract

- **Stage item:** S01.14, with its tests T01.17 and T01.18 ([ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §2, §3)
- **Date, branch, base:** 2026-12-28, `claude/project-thread-mjlo3f`, `44699dd`
- **Session:** Claude Code project thread "Finish Rikuri's ideas and claims layer"

1. **Outcome:** the owner can retire a concept without forgetting it, a statement is never less private than the concept it now stands under, and another person's space on the same machine changes nothing the owner sees.
2. **Scope:** high-risk (canonical state, private data). What S01.14 still lacked:
   - `concept.deprecate`: the status `deprecated` of ADR 0017 §3 is in the schema and nothing could set it. `concept.accept` takes it back.
   - A new claim or relation about a concept that was merged into a more private one inherits that class (deferred in the [second slice](2026-12-22-s01-14-knowledge-service.md), "before forgetting or sharing is built").
   - T01.17 and T01.18 through the whole service. Until now T01.17 was tested there for concepts only, before sources, ideas, files, search and pages existed; and what these tests find.
   - Not included: subject tags (`domain_ids`, ADR 0017 §3), which the owner is asked about; storing derived relations through the daemon, which no extractor needs yet; T01.20 (scale); changing the class of claims that exist when a merge happens.
3. **Done when:** a concept can be deprecated and taken back through the real program, each once and with one event, also after SIGKILL at every crash point; a command whose effect differs is refused and drift is found; with a neighbour's space full of the same words, every read, count, search, page and forget answers as without it, and every command answers to the neighbour's IDs as to IDs that do not exist; building everything derived again changes no answer; the full gate passes; one independent check has no Important finding.
4. **Authority:** Stage Plan S01.14 and ADR 0017, accepted by the owner 2026-12-09; owner, 2026-12-26: re-read the documents, then take the next open piece. Cloud container without a live node, made-up data, no new package. One independent check. **The owner merges.**
5. **Limits:** one task; two repair cycles; two review rounds.

**Documents read first,** at `44699dd`: `AGENTS.md`, `REVIEW.md`, the PRD (KNOW-012, KNOW-013), the Stage Plan, Test Strategy §3 to §9 and ADR 0017. `AGENTS.md` last changed on December 24 and the PRD not since December 10. Why this item: S01.01 has no part left to build, only its test T01.09 to settle; S01.09 needs questions from the owner's real history, and S01.16 needs S01.09; S01.12 needs one more ADR.

The contract was written down after the first code of this task, not before it. Its scope did not change.

## 2. Design

- **Deprecated is a status and nothing else.** Nothing is hidden, moved or refused because of it. Whoever looks the concept up sees that it is no longer in use.
- **No command of its own to undo it.** `concept.accept` says what the owner means, and the ledger shows both steps.
- **A merged concept cannot be deprecated,** as it stands for another one. The merge keeps the status from before, which can be `deprecated`.
- **The class of new rows** follows the merges upwards, through every step, as reading does. It does not follow them downwards: what was merged *into* a concept does not make a new claim about it stricter. The check before the commit walks the same way with code of its own.
- **Grants keep the class of what they name.** A grant names one concept and not what it leads to, and does nothing yet.
- **The leaks are closed where the rows are read.** The registry of kept page edits belongs to the whole store, so its one reader for the service now takes the owner's scope.

No schema change and no new package. **It is still one-way for a home that uses it:** an earlier build does not know the event `concept.deprecated` and would stop at it. Going back needs a backup made before the first `concept deprecate`.

## 3. Implement

**Found by the new T01.17 tests, all in code that was already merged.** Rikuri has one user and makes one personal space, so none of this can have happened in a real home; the tests plant the second person's rows.

| Leak | What it did | Fix |
| --- | --- | --- |
| `projection.status` listed and counted kept page edits of everybody | The owner saw that another person had edited a page | The reader takes the scope |
| `content.forget` tripped over another person's kept edit | The owner's own forget failed with `storage_failure` | The same, in the command and in the check before the commit |
| `content.forget` of a unit in another space answered in other words than for one that does not exist | It told that the unit exists | The same answer for both |

Red run at `c5d1ad0`: `another_persons_space_changes_no_answer` and `what_is_another_persons_looks_like_nothing` fail; the first with `stored source row is invalid: source not found in this scope`. Green at `1e558c7`.

**Changes to tests after the red commit:**

- `what_is_another_persons_looks_like_nothing`: `idea.mark` was sent with a field and a value that do not exist (`status`, `accepted`), so it was refused for that and not for the ID. It now sends `state` and `adopted`. `concept.deprecate` was added.
- `KNOWLEDGE` in the crash matrix: one more command, 64 cells for 60.
- `WRITES`, the lifecycle, the drift cases and the property test of `knowledge_service.rs`, and the command-line comparison: the new command joins what they go through.
- Three helper functions of `grant_service.rs` moved, unchanged, into its `support` module: Clippy allows `unwrap` only there.
