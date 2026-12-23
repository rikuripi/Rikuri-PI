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
| Status | In progress |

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
