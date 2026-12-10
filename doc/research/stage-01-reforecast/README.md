# Stage 01 reforecast after the concept-layer decision — note

| Field | Value |
| --- | --- |
| Status | **Estimate and recommendation, not a plan change.** Uses the Stage Plan's reforecast rule; the owner decides |
| Date | 2026-12-09 |
| Raised by | Owner request, after ADR 0017 and ADR 0018 added Stage 01 scope |
| Builds on | [Stage Plan v2.1](../../Rikuri_Pi_Foundation0_Rebaselined_Stage_Plan_v2.1.md) Stage 00 and Stage 01; [ADR 0017](../../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md); [ADR 0018](../../../docs/architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md); [Stage 00 gate record](../../../docs/stage-gates/foundation0/00-bootstrap-kernel.md) |

## 1. Short answer

- The Stage Plan's Stage 01 window ("mid-Nov 2026 → mid-Jan 2027, about 8 weeks") **no longer describes reality**, before any added scope: Stage 00 is still IN PROGRESS, so Stage 01 has not started.
- The December 9 additions are about **5 to 7 working weeks** of one implementer's effort by my bottom-up judgment (range, not measurement). The original 8 weeks plus that is **13 to 15 weeks** if worked serially by one builder.
- Two changes cut the risk more than any date change: build the concept-layer **schema first** (so importers write to the right shape from their first row), and **split E7** so most of it runs without the real corpus.
- The estimate rests on my judgment and one data point of past speed. Treat it as a planning range and re-measure after the first Stage 01 slice.

## 2. Where the schedule stands

From the Stage 00 gate record and the Git history:

| Fact | Evidence |
| --- | --- |
| Stage 00 planned Oct 1 → mid-Nov 2026 | Stage Plan §Stage 00 |
| Stage 00 gate record says IN PROGRESS since 2026-10-05; no Stage 00 build item or test box is ticked | Gate record, checklists |
| Core kernel, storage and ledger code landed Oct 5–15 (about 11 calendar days of commits) | `git log` (S00.05 and S00.06 added 2026-10-05; W1 gate 2026-10-09; E1 2026-10-13) |
| Little repository activity from Oct 16 to Nov 13; since then mostly documentation, E2 and CI work | commit dates by day |
| Open Stage 00 items: S00.12 E2 (placement direction decided, outcome OPEN), S00.13 admission probe, ADR 0004 still Proposed, several evidence and demo boxes | Gate record |

So the plan's calendar is already about three weeks behind for Stage 01's start, and its gates close on evidence, not dates ("dates never close a gate"). The important facts for planning are the **work remaining**, not the month names. I do not propose editing the plan's dates until Stage 00 exits and Stage 01 has a real start.

## 3. What the added scope costs

Bottom-up, one implementer, includes tests and Build Records (the project's own rule). Ranges are judgment.

| Item | What it involves | Estimate |
| --- | --- | --- |
| S01.14 schema: `space`, `concept`, alias, `claim`, `rel`; `space_id` and `created_by` on every knowledge row; migrations; repository contract tests | New migration, typed repositories on the existing `Repository<T>` pattern, ID prefixes `space`, `concept`, `claim`, `rel` | 1 to 1.5 weeks |
| S01.14 service: `SpaceScope` on every read in the Knowledge Service, concept merge with redirects, supersession, CLI commands | Scope applied before ranking; the part with security weight | 1 to 1.5 weeks |
| T01.17, T01.18 (isolation, merge, regeneration, property tests) | Property tests over scope and rebuild; fixtures with two spaces | 1 week |
| S01.15 inert grants and T01.19 | One table, create/list/revoke, ledger events, the "changes nothing" test | 3 to 4 days |
| Reconcile `relation` and `idea` in S01.02 with ADR 0017's `rel` and `claim` | Avoid two overlapping families | 2 to 3 days |
| S01.16 E7, 5 days (owner-approved) and the `VectorIndex` contract suite | See [E7 plan](../retrieval-backend-experiment/README.md) | 1.5 to 2 weeks including the contract suite |
| T01.20 scale record | Reuses the E7 harness data | 2 to 3 days |
| **Total added** | | **about 5 to 7 weeks** |

Not included: any model-driven concept proposal (stays in later distillation work), the sharing engine, DOCX export, multimodal extraction.

## 4. One risk the estimate does not yet include: the ChatGPT export has changed shape

Stage 01's importer (S01.04) is built around a ChatGPT export. Third-party write-ups checked in December 2026, including one that opened a real October 2026 export, report that exports now:

- split conversations across **numbered files** (for example `conversations-000.json` to `-013.json`) with an `export_manifest.json` that lists which files belong together, instead of one `conversations.json`;
- store uploaded and generated images, PDFs and videos as **`file-….dat`** files, with real file names in a separate mapping file;
- can be **large** (one report: 2.5 GB, 2,651 files, mostly attachments), may take up to 7 days to arrive, and the download link expires 24 hours after the email;
- include reasoning summaries and other record types besides messages.

This comes from blog posts, not OpenAI documentation, and has **not** been checked against the owner's export. If it holds, S01.04 needs fixtures for a split export, a manifest reader, and an attachment path into content-addressed encrypted storage (S01.01), which is more than the plan's "minimum + representative + changed-schema fixtures". I would reserve **1 week** until the owner's real export has been inspected. Inspecting it (file names and sizes only, no content read) is a cheap first step.

## 5. Recommended order inside Stage 01

1. **Schema before importers.** Create the S01.14 tables and `space_id`/`created_by` rules first, because S01.02–S01.05 then write the right shape from their first row. Retrofitting ownership onto imported data is the costly mistake ADR 0017 exists to avoid.
2. Importers (S01.03–S01.05) writing sources and spans into the personal space.
3. FTS5 and projection (S01.07, S01.08); then the retrieval set (S01.09).
4. **E7 in two parts** (see the E7 plan): E7a (synthetic scale, isolation, forget, crash recovery) can run **any time after the schema exists**; it does not need the real corpus. E7b (known-answer questions and the image case) needs S01.09.
5. Backup, restore, forget (S01.10, S01.11, E3), then the concept-layer service surface and scale record (T01.20).

This order takes E7a off the critical path.

## 6. Options for the owner

| Option | Effect |
| --- | --- |
| **A. Keep scope, extend Stage 01** (recommended) | Serial estimate 13 to 15 weeks from the real start. Nothing dropped. Dates are set when Stage 00 exits, from measured progress |
| B. Defer E7b and T01.20 to Stage 05 | Saves roughly 2 weeks; vector backend choice and the scale record wait. The `VectorIndex` stays declared and unused (allowed by ADR 0018) |
| C. Parallel builders (schema, importers, E7a) | Shortens calendar time if independent worktrees are used, at the cost of review load. The schema must land before the importers |

## 6a. Owner decision (2026-12-09, Hermes chat)

**Option A**: keep scope and extend Stage 01. Dates are set when Stage 00 exits, from measured progress.

## 7. What I did not do

- No measurement of build speed beyond reading commit dates.
- No change to Stage Plan dates, scope or gates.
- No inspection of the owner's ChatGPT export.
