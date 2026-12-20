# Build Record — ADR 0004 accepted (S00.10)

| Field | Value |
| --- | --- |
| Change | ADR 0004 status set to Accepted; Stage 00 "ADR 0001–0004 accepted" box ticked; S00.13 closure item 4 closed |
| Date | 2026-12-20 |
| Author / agent session | Claude Code, project thread "Decide on ADR 0004 threat model" |
| Branch | `claude/project-thread-wy8ll0` |
| Stage Gate | Foundation-0 Stage 00, S00.10 |
| Related ADR / requirement | [ADR 0004](../architecture/adr/0004-foundation-threat-model-assumptions.md); Stage Plan S00.10, S00.13 |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** The owner's acceptance of the Foundation-0 threat-model assumptions is recorded, closing the last open ADR for Stage 00.
2. **Scope:** Documentation only: ADR 0004 status line, the Stage 00 gate record's ADR box, the S00.13 closure table row, this record. ADR text is otherwise unchanged. Tier: **high-risk** by the "when unsure" rule, because ADR 0004 defines the trust and security boundary that later claims are scoped by; the owner merges. Not included: code, the `docker`/`lxd` account choice (S00.13 item 2), S00.12, S00.13, Stage Plan edits.
3. **Done when:** links resolve, `git diff --check` clean, `Full gate (Ubuntu)` green on the PR.
4. **Authority:** Owner, 2026-12-20, project chat decision card "Accept ADR 0004, the Foundation threat-model assumptions?" → "Accept as written", after a plain-English summary of each assumption, its commitments and limits.
5. **Limits:** One task; at most two repair cycles and two review rounds.

## 2. Build

Status changed from `Proposed` to accepted with date and source. No assumption, rule or consequence was changed.

What acceptance commits the project to, as explained to the owner: rule 3 (Rikuri's processes run under accounts outside root-equivalent groups) must be satisfied before any worker is admitted; the owner account is currently in `docker` and `lxd`, and the choice between a separate account and a rootless engine stays open as S00.13 item 2. Any later widening of these assumptions is a new dated decision.

## 3. Debug

N/A.

## 4. Verify

Relative links in the changed files checked to resolve; `git diff --check` clean. CI runs the full gate on the PR. Acceptance proves no protection: every control named in ADR 0004 remains Not yet proven until its owning test passes.
