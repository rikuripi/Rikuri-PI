# Build Record — S01.03 importer contract, second slice (`rikurid`)

| Field | Value |
| --- | --- |
| Change | `import.run`: `rikuri` sends an export of any size, `rikurid` reads it with a named importer and stores it, all or nothing |
| Date | 2026-12-24 |
| Author / agent session | Claude Code project session "Build Rikuri's chat importer groundwork" |
| Branch | `claude/import-command-179808573612534` |
| Base | `c26e929` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.03. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0021](../architecture/adr/0021-import-identity-and-repeated-imports.md) (section 5 added here); Architecture §7.3, §20.1, §41.7; F2; [first slice](2026-12-23-s01-03-importer-contract.md) |
| Risk tier | **High-risk**: canonical state, private data, a migration that existing homes receive, a change to the ledger's replay |
| Status | In progress |

## 1. Plan — Task Contract

1. **Outcome:** The owner can hand a whole export to the running program in one command, and every rule of the library slice holds there too, through crashes and retries.
2. **Scope:** Stage Plan S01.03, **second slice**. High-risk.
   - `rikuri-api`: `import.run`, and a payload: bytes that follow the request line, up to 512 MiB.
   - `rikurid`: registers `imports` v1 (frozen from then on); the command, its events, its exact-effect check and its part of the ledger replay; the importer's code and place in the log when it refuses an export.
   - `rikuri import IMPORTER FILE`.
   - `rikuri-testkit`: the two small test importers move here, so the crash tests can use them.
   - Not included: any real importer (S01.04, S01.05). **A released `rikurid` knows no importer yet and says so.** Folders and zip files, speed on a real export, erasing files that a crash left without a row.
3. **Done when:**
   - Through the real socket, an export larger than 64 KiB is stored and reads back exactly after a restart; the same export again adds no row but the event and record of the command.
   - A damaged, unknown, cut or oversized export, a wrong name to bring back, or a payload on another command changes nothing, and the answer has a stable code. Nothing of the file is in the error or the log.
   - What was forgotten is skipped and listed with the title the export gives it, and comes back only when named.
   - No text, title, external ID or hash of one is in the database, ledger, idempotency record or log.
   - A retry gives the first answer; another export under the same key is a conflict.
   - SIGKILL at every crash point leaves no change or the whole change; the retry gives one effect.
   - A plan whose rows, events or answer differ from the request is refused before the commit. Rows and history that disagree, in either direction, quarantine writes, including one event more or fewer than the import says.
   - A home made before this change opens, gains the table and stays healthy.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.03 under AGENTS.md §6, "Continuing work", after the owner merged the first slice (PR 114, PR 116). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.
