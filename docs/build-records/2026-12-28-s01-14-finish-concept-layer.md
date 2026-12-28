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
