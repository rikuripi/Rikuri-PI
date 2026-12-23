# Build Record — S01.02 sources, conversations and messages, first slice (library)

| Field | Value |
| --- | --- |
| Change | New crate `rikuri-sources`: sources with captured versions, conversations, messages, and spans that point at an exact passage. All text encrypted through `rikuri-content` |
| Date | 2026-12-23 |
| Author / agent session | Claude Code project session "Build Rikuri's conversation and message records" |
| Branch | `claude/project-thread-6hwncq` |
| Base | `4390142` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.02. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0017](../architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) §2, §7 (clarified here), [ADR 0020](../architecture/adr/0020-content-encryption-and-crypto-shredding.md); Architecture §19.1, §20.1, §20.3.1, §21–22; PRD KNOW-001 |
| Risk tier | **High-risk**: canonical state, private data, a migration |
| Status | Built; independent check next |

## 1. Plan — Task Contract

1. **Outcome:** Rikuri has a place for imported chats and notes: the original as captured, each message with its order and author role, and a way to point at an exact passage, all encrypted and forgettable together.
2. **Scope:** Stage Plan S01.02, **first slice, library only**. High-risk.
   - `rikuri-sources`: migration `sources` v1 (`source`, `source_version`, `conversation`, `message`, `source_span`), the operations over it, Module Contract.
   - `rikuri-domain`: three ID kinds: `srcver`, `conv`, `msg`.
   - ADR 0017: a dated clarification of what a source is and of the text locator.
   - Not included: `rikurid` commands, ledger events, crash points, audit and CLI (next slice); recognising something already imported (external IDs, keyed hashes) and the importers (S01.03–S01.05); `idea` and `artifact`; relations from a span to a claim; backup and restore (S01.10).
3. **Done when:**
   - A captured original, its title and its messages read back exactly, Unicode included; none of that text is in the database or its log.
   - A second capture is a new version of the same source; the first stays readable.
   - A conversation keeps message order, branches and roles, and the same IDs after a restart.
   - A span returns exactly its passage, and says where it came from; nothing stored here carries instruction authority, whatever its text or role.
   - Forgetting the source's deletion unit makes its versions, titles, messages and spans unreadable, refuses additions, and leaves other sources alone; the rows stay as the record that they existed.
   - Another space's rows look exactly like missing ones, including in lists with a limit.
   - The schema refuses, also by raw SQL: changing or deleting any row; a link between two sources or spaces; content from another unit, space or privacy class.
   - Targeted tests, the full gate, no surviving mutant in a check, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.02 under AGENTS.md §6, "Continuing work"; Owner, 2026-12-22 (Stage 01 in parallel) and 2026-12-23 (S01.02 follows the spare key, which is PR 110). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party dependency. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

### Design decisions (for the owner to confirm by merging)

- **A source is one conversation or one note**, not the whole export file. Each has one deletion unit, so forgetting one conversation removes it everywhere, including from the kept original. **A single message cannot be forgotten alone:** it would survive in the kept original.
- **Titles are encrypted like the text.** ADR 0020 §5 allows them in the clear; a chat title often says what the chat is about, and would outlive a forget.
- **A title belongs to a version**, so a renamed chat or note stays the same source.
- **What stays readable after a forget:** that the source existed, how many versions and messages it had, their roles and times. Never a title or text.
- **A message never changes.** An edited message in a chat export is a new message beside the old one, with the same parent. A message absent from a later export stays.
- **A span stores character positions, not the quoted words.** The original it points into never changes, so the words are looked up; a stored quote would be a readable copy.

## 2. Build

- `rikuri-sources` depends on `rikuri-knowledge` (for `SpaceScope`) and `rikuri-content` (for every byte of text). No new third-party package; `zeroize` was already in the workspace.
- Writes go through `Writer`, text reads through `Reader`; both carry the caller's transaction and scope, so neither can be left out.
- The schema is write-once: every table refuses UPDATE and DELETE, and links are composite foreign keys that carry the source.
- The rest of the S01.02 list: `project` exists (Stage 00) and grows in S01.06; `relation` is ADR 0017's `rel` (S01.14); `tombstone` is the forgotten unit's row (S01.01); `version` is `source_version` here. `idea` and `artifact` are open.

**Rollback:** revert the merge. Nothing registers the migration, so no home has these tables.

**Protected path:** ADR 0017 gains a dated clarification under §7. Risk: it narrows two choices the ADR left open (what a source is, where a quote is kept). No accepted sentence is removed.

## 3. Debug

No defect fix, so no red commit. The tests were written with the code; the mutants show whether they notice a break. Four tests failed on their first run through mistakes in the tests themselves (a miscounted character range, two fixtures that broke another rule first), not in the code.

The schema mutants found rules that repeated other rules (the space of a source's content, a foreign key beside a trigger). They were removed rather than tested twice.

## 4. Verify

Run in this cloud container, which has no live node.

| Done when | Result | Evidence (`crates/rikuri-sources/tests/sources_contract.rs`) |
| --- | --- | --- |
| Reads back exactly; no text on disk | Pass | `a_chat_reads_back_exactly_and_survives_a_restart`, `any_conversation_reads_back` (property), `an_original_need_not_be_text_but_a_span_into_it_must_be`, `no_imported_text_is_in_the_database_or_its_log` |
| A second capture is a version | Pass | `a_later_capture_is_a_new_version_and_the_first_stays` |
| Order, branches, roles, IDs | Pass | `a_conversation_keeps_its_branches_and_pages_in_order`, the restart test above |
| Spans and authority | Pass | `a_span_must_be_a_passage_of_its_text`, `a_span_says_where_its_passage_came_from`, `every_role_keeps_its_name_and_none_has_authority` |
| Forget | Pass | `forgetting_a_source_takes_all_its_text_and_nothing_else`, `a_forgotten_source_gets_no_conversation` |
| Another space | Pass | `another_space_looks_exactly_like_nothing`, `lists_apply_the_scope_before_the_limit_and_page_by_id` |
| Schema refusals | Pass | `no_row_can_be_changed_deleted_or_replaced`, `the_schema_refuses_links_that_do_not_belong_together` |

- **Rust mutants** on the changed lines (`cargo mutants --in-diff`): 99, 54 caught, 43 unviable, 2 missed, both in `Debug` output that leaves text out. The test now looks at each type, and those mutants are caught.
- **Schema mutants:** 48, each trigger, CHECK, UNIQUE, foreign key and trigger clause removed alone: 46 caught. Two stay: the UNIQUE on a version's and a message's number repeats what the numbering trigger refuses, and is kept because it is the index that ordered reads use.
- **Full gate:** `scripts/quality/full-gate.sh` in this container: `RESULT: PASS (15 steps)`, exit 0. Only this record changed afterwards.
- **Not yet proven:** use through `rikurid`, kill -9 and crash points; power loss; the macOS run; speed with a real export; T01.06, T01.13 and T01.17.
