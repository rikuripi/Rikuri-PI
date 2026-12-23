# Build Record — S01.02 sources, conversations and messages, second slice (`rikurid`)

| Field | Value |
| --- | --- |
| Change | `rikurid` and `rikuri` can capture a chat or note, add versions and messages, point at a passage, and list and read them |
| Date | 2026-12-23 |
| Author / agent session | Claude Code project session "Build Rikuri's conversation and message records" |
| Branch | `claude/s01-02-sources-service-179806214111732` |
| Base | `4fc2c07` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.02. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §7, [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md), ADR 0003, ADR 0005; [first slice](2026-12-23-s01-02-sources-and-messages.md) |
| Risk tier | **High-risk**: canonical state, private data, a migration that existing homes receive |
| Status | In progress |

## 1. Plan — Task Contract

1. **Outcome:** The owner can put a chat or a note into Rikuri through the running program, read it back, point at an exact passage, and forget it as a whole.
2. **Scope:** Stage Plan S01.02, **second slice**. High-risk.
   - `rikurid` registers migration `sources` v1. From then on version 1 is frozen.
   - Four writes: `source.capture` (with its conversation, for a chat), `source.update` (a new version), `message.add`, `span.create`. Six reads: `source.list`, `source.show`, `source.read`, `message.list`, `message.show`, `span.show`. Forgetting is the existing `content.forget` on the source's deletion unit.
   - Each write: one event, its exact-effect check before the commit, and its part of the ledger replay.
   - `rikuri-sources`: the reads the daemon needs to check itself (every row, a conversation's message count).
   - `rikuri`: `source`, `message` and `span` subcommands.
   - Not included: importers, anything over the 64 KiB request, a whole chat in one write, and recognising a repeated import (S01.03); `idea`, `artifact`, span-to-claim relations; search; backup.
3. **Done when:**
   - Through the real `rikuri` and `rikurid`, a chat with a title, branches and a later version reads back exactly after a restart; a span gives its passage; nothing read back carries instruction authority.
   - After `content.forget` of its unit no text or title of it can be read or found in the home, nothing can be added to it, its rows stay, and other sources are untouched.
   - Neither text nor title, nor a hash of either, reaches the database, ledger, idempotency record or log. A retry with another text or title is a conflict.
   - SIGKILL at each crash point of each write leaves no change or the whole change; the retry gives one effect.
   - A write whose rows, event or answer differ from its spec is refused before the commit; source rows that disagree with the ledger, in either direction, quarantine writes.
   - A problem with the master key stops new source text, as it does for `content.put`.
   - A home made before this change opens, gains the tables and stays healthy.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.02 under AGENTS.md §6, "Continuing work", after the owner merged the first slice (PR 111, 2026-12-23). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party dependency. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.
