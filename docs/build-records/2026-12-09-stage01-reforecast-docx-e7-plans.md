# Build Record — Stage 01 reforecast, DOCX exchange design, E7 harness plan

| Field | Value |
| --- | --- |
| Change | Three research notes under `doc/research/` and one factual correction in ADR 0018 |
| Date | 2026-12-09 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/stage01-reforecast-docx-e7-plans` |
| Stage Gate | None |
| Related ADR / requirement | ADR 0017, 0018, 0019; Stage Plan S01.14–S01.16, E7; PRD SEC-020, SEC-023 |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** The owner has (1) a Stage 01 reforecast after the added scope, (2) a design for exchanging documents with Word and Google Docs users, (3) a plan for the E7 retrieval experiment.
2. **Scope:** Documentation only, routine tier: `doc/research/stage-01-reforecast/`, `doc/research/docx-collaboration-exchange/`, `doc/research/retrieval-backend-experiment/`, one sentence in ADR 0018, this record. Not included: changing Stage Plan dates, running E7, building any exporter or importer, adding dependencies, inspecting the owner's ChatGPT export.
3. **Done when:** links resolve, `git diff --check` clean, `Full gate (Ubuntu)` green. Facts about third-party tools carry their date and say whether they were checked by the agent or taken from a page.
4. **Authority:** Owner, 2026-12-09, Hermes chat: "Proceed to 1, 2 and 3. Let me know how to get ChatGPT export imported."
5. **Limits:** One task; at most two repair cycles and two review rounds.

## 2. Build

- Reforecast from the Stage 00 gate record and Git history; scope costs are judgment ranges, and the note says so.
- DOCX note includes a local probe: a hand-built DOCX with a tracked change, a comment and custom properties, parsed with Pandoc 3.14 (`--track-changes=accept|reject|all`) and the Python standard library. Result in the note, section 5. The probe file lives in the agent's scratch area and is not committed.
- E7 plan with candidate facts measured from GitHub, crates.io and PyPI on 2026-12-09; server capacity measured with `nproc`, `free`, `df`.
- **Correction:** ADR 0018 said sqlite-vec "v0.1.7, March 2026, with later alpha tags". The check showed v0.1.9 (2026-03-31) as latest stable with no activity after 2026-05-18. The sentence now says so.

## 3. Debug

N/A.

## 4. Verify

Link check and `git diff --check`; CI on the PR. The probe outputs are quoted in the DOCX note. Word and Google Docs behaviour is untested.
