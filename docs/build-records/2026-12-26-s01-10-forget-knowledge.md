# Build Record — S01.10: forgetting a concept or a claim

Template A, [Engineering Templates v1.1](../../doc/Rikuri_Pi_Engineering_Templates_v1.1.md).

- **Date:** 2026-12-26
- **Stage item:** S01.10, `forget <id>` for concepts and claims, which [the backup slice](2026-12-25-s01-10-backup-and-restore.md) left open
- **Risk tier:** high-risk (erases the owner's data for good; forgotten content must not come back). The owner merges.

## 1. Plan — Task Contract

1. **Outcome:** The owner can forget a concept or a claim, and its words are then gone from Rikuri, its database file, its pages and its search, and no managed restore brings them back.
2. **Scope:** `rikuri-knowledge`, `rikuri-storage` (erasing), `rikurid` (command, check, replay, pages, search, restore), `rikuri-api`, `rikuri-cli`. Not included: forgetting a task or a project; a relation by itself (rejecting it exists); a whole space.
3. **Done when:** after a forget, no file of the home holds the words, or a hash of them that would confirm a guess; T01.10 passes for a concept and a claim; a crash at every point leaves one effect; the full gate passes; one independent check has no Important finding.
4. **Authority:** the next open part of S01.10. What a forgotten concept takes with it is the owner's choice (asked 2026-12-26). No new package.
5. **Limits:** one task; two repair cycles; two review rounds.

## 2. Design

- **Words are not in the history's request hash.** The records of past commands are never deleted. For a concept, another name and a claim they held a hash of the request with its words, which would confirm a guess after a forget. The words are left out, as for texts (ADR 0020 §2), and a retry is compared with the stored row instead.
- **The database file is written anew after such a forget** (`Store::rewrite`). Names and claims are plain text in the database. `secure_delete` zeroes a deleted row, but a row that SQLite had moved can leave a copy in unused page space (found on 2026-12-23 for keys). Rewriting drops those too. It takes a copy of the file in time and memory. A system-call trace showed no temporary file.
