# Build Record — S01.14 concept layer, third slice (correcting a relation)

| Field | Value |
| --- | --- |
| Change | `relation.correct` and `rikuri relation correct`: a relation that is almost right is crossed out and the owner's version is stored beside it; knowledge schema version 2 |
| Date | 2026-12-23 |
| Author / agent session | Claude Code project session "Add commands to use Rikuri's knowledge" |
| Branch | `claude/project-thread-u0kz4r` |
| Base | `e1d4152` (main at start, the merge of the second slice) |
| Stage Gate | Foundation-0 Stage 01, S01.14. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md); PRD KNOW-012; Stage Plan S01.14, T01.18 ("regenerating derived relations keeps human-corrected and rejected rows") |
| Risk tier | **High-risk**: canonical state, a migration of existing homes |
| Status | IN PROGRESS |

## 1. Plan — Task Contract

1. **Outcome:** The owner can fix a link's strength or dates without losing what was there before.
2. **Scope:** Stage Plan S01.14, **third slice**. High-risk.
   - `rikuri-knowledge`: migration 2 (a `corrects` pointer on `rel`), `correct_relation`, `correction_of`.
   - `rikuri-api`, `rikurid`, `rikuri-cli`: the `relation.correct` command, its event `relation.corrected`, candidate spec, replay; `relation.show` says what corrected a relation.
   - Not included: changing a relation's type or ends (that is a different relation: reject one, create the other); correcting claims (supersession does that) or concepts; importers and extractors; the deferred items of the [second slice](2026-12-22-s01-14-knowledge-service.md).
3. **Done when:**
   - Correcting a derived, imported or own relation leaves the earlier row readable, rejected and otherwise unchanged, and stores the owner's version beside it, accepted and pointing at it.
   - A rebuild never proposes a corrected edge again, and at most one relation per edge counts at any time, enforced by the schema.
   - The command works through the real `rikuri` binary with the in-process adapter's exact envelope; SIGKILL at each crash point leaves no change or the whole change, and a retry gives one effect.
   - A correction whose rows, event or answer differ from its spec is refused before the commit; drift of the pointer from the ledger is found by the replay and quarantines writes.
   - A home at knowledge schema version 1 with relations in it upgrades with every row unchanged and stays healthy.
   - Targeted tests, the full gate, no surviving mutant in a check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Owner, 2026-12-22, decision card "Choose how you fix a link Rikuri guessed almost right": **"Cross out, write beside it"** ("Rikuri's guess stays visible but crossed out, with your corrected strength or dates next to it. Nothing is lost, and Rikuri won't suggest the old one again."). AGENTS.md §6, "Continuing work". Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party dependency. One independent check. **The owner merges this change.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

### Design decisions (agent choices, for the owner to confirm by merging)

- **Any relation can be corrected, not only a guess.** A relation's strength and dates never change in place, so without this the owner could not fix a slip in their own correction. Each relation is corrected at most once; to fix a correction, correct the correction. The newest one is the one that counts.
- **A corrected relation stays crossed out.** It cannot be accepted again while its correction exists. The correction itself can be rejected.
- **What is not mentioned is kept.** `relation.correct` takes only what changes; `clear` removes a strength or date. A correction that changes nothing is refused.
- **The correction keeps the privacy class** of the relation it corrects, and gets a deletion unit of its own.
- **The ledger event holds the two IDs only**, not the numbers, like the other knowledge events.
