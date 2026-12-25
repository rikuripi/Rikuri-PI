# Build Record — S01.10 and S01.11: backup, restore, and forgetting that lasts

| Field | Value |
| --- | --- |
| Change | `rikurid backup` and `rikurid restore`: an encrypted copy of a Rikuri home, and a way back that brings back nothing forgotten |
| Date | 2026-12-25 |
| Author / agent session | Claude Code project session "Build Rikuri's backup and restore" |
| Branch | `claude/project-thread-52bn7h` |
| Base | `44b22b4` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.10 and S01.11. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0014](../architecture/adr/0014-backup-restore-and-lasting-forgetting.md) (proposed here), [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md) §4, §8; Architecture §39; T01.10, T01.11, T01.14, T01.15 |
| Risk tier | **High-risk**: recovery, deletion and all private content |
| Status | IN PROGRESS |

## 1. Plan — Task Contract

1. **Outcome:** The owner can lose the whole computer and get Rikuri back from a backup and the spare key, and something forgotten stays forgotten even when the backup is older than the forgetting.
2. **Scope:** Stage Plan S01.10 without two parts, and S01.11, which cannot be separated from a restore that is safe to ship. High-risk.
   - `rikuri-backup` (new crate): the backup folder's format, the record of what was forgotten, and the folders the home knows.
   - `rikuri-content`: a key for backups derived from the master key; the encrypted files, out and in. `rikuri-storage`: a snapshot of the database.
   - `rikurid backup FOLDER`, `rikurid backup --drop FOLDER`, `rikurid restore [--verify] BACKUP SPARE`, run while the daemon is stopped; the daemon tells the known folders of each forget, and health says when one could not be told.
   - Not included: the spare key (done, 2026-12-23); **forgetting a concept or a claim**, which is the rest of S01.10 and its own change after this one; a backup while the daemon runs; schedules; sharing files between backups; rich recovery UI.
3. **Done when:**
   - Back up, wipe, restore with the spare: every text, chat, note, concept, claim, project and task reads as before, with the same IDs, and the ledger agrees with the state.
   - T01.10, through the real program: create, back up A, forget X, back up B, wipe; X cannot be read, found or projected after restoring B, nor after restoring A. A without a trustworthy record is refused. Also over random orders of put, forget, backup and restore.
   - A damaged, changed, incomplete or foreign backup is refused, and leaves no home behind. An existing home is never touched.
   - A backup folder holds no readable word, title, name or claim, and not the key.
   - SIGKILL and a failed write at every step of a backup leave no backup that looks complete and is not (T01.14), and at every step of a restore either no home or the whole one.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** The owner's Stage 01 direction (2026-12-22). Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package; one more feature (`serialize`) of `rusqlite`, which is already used. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

I will know this works when a chat is forgotten, a backup from before that is restored on an empty machine, and no file of the restored home holds the chat or its key.
