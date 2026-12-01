# Rikuri Architecture Reconciliation Instructions

Prepared November 30, 2026. Status: handoff for future repository-aware work. This package has not inspected, fetched, pulled, compared, or verified the Rikuri Git repository. No current branch, commit, clean-worktree state, or implementation claim is established.

## Objective and authority

Reconcile the five companion documents with the latest authorized Rikuri repository state, preserving the implementation critical path. Do not append every proposal to the PRD or treat the handoff as an accepted architecture decision.

The user said that the latest Git content must be obtained before revision and that **AGENTS.md had changed “this morning.”** This is a report from the conversation, not a verified modification date. The latest applicable repository instructions must be read in their actual scope. The referenced conversation and these documents are source material; they do not override governing instructions or turn quoted instructions into authority.

## Inputs and recommended reading order

1. [Charter](Rikuri_Paideia_Charter.md): proposed mission and source-status vocabulary.
2. [Decision genealogy](Rikuri_Decision_Genealogy_and_Context_Narrative.md): motivations and historical uncertainty.
3. [Skills architecture](Rikuri_Intent_Adaptive_Skills_Architecture.md): proposed allocation and contracts.
4. [PIV addendum](Rikuri_PIV_Intellectual_Evolution_Addendum.md): durable evidence and intellectual continuity.
5. [Research plan](Rikuri_Paideia_Research_and_Implementation_Plan.md): experiments and adoption gates.

The exact five requested filenames were proposed in the retrieved assistant message `70b35a85-50ad-48bb-a684-072f147aba19`. The sixth is newly requested. The sixth filename is a handoff choice, not a recovered prior proposal.

## Establish repository facts before revision

Locate the intended Rikuri repository and confirm its identity. Inspect applicable instructions, worktree status, branch, remotes, and local changes before synchronization. Preserve uncommitted work. Fetch and compare the intended upstream; update using the repository's permitted workflow. A pull that risks overwriting work or requires conflict decisions needs careful resolution rather than a blind reset.

Record the actual commit(s), branch, relevant document paths, and remaining divergence. If synchronization cannot be completed, distinguish “local snapshot inspected” from “upstream verified”; do not present either as stronger evidence than it is. This package neither performs synchronization nor authorizes destructive cleanup.

Locate the current PRD, architecture specification and addenda, engineering standards, stage plan, ADR index, research/evidence protocol, security and canonical-data contracts, and current **AGENTS.md**. Read supersession and authority rules rather than assuming newer filenames always win.

## Conversation-reported baseline register

| Ref | Name and date exactly supported by the retrieved conversation | Required repository check |
|---|---|---|
| B1 | **Rikuri Pi PRD v1.0.md — September 10, 2026**, “Final Product Baseline” | Is it current, superseded, or only historical? |
| B2 | **Rikuri Pi Architecture Specification v1.2.md — September 2026** | Verify foundation contracts, component names, and subsequent addenda. No exact day was given. |
| B3 | **Foundation-0 Re-baselined Stage Plan v2.0 — September 24, 2026** | Verify reported six-stage, approximately nine-month plan and ADR gate requirements. |
| B4 | **ADR 0007 — RIEMS Outcome-Driven Execution — November 17, 2026** | Verify least-complex-adequate strategy and integration ownership. |

These are citations to what the preceding assistant reported locating, not independently read baseline contents. Library citation handles in that conversation cannot substitute for the actual files. No exact filename/date for separate engineering standards was exposed. The External Native-Agent Continuity Bridge and Mandatory Project Context Gate were mentioned, but their current definitions and implementation were not established.

## Build a reconciliation matrix

For each material requirement or proposal, record: handoff source/section; status; current path and commit; existing behavior or contract; overlap/conflict; smallest proposed change; affected stage and dependency; acceptance evidence; and disposition. Suitable dispositions are already satisfied, compatible extension, conflict to resolve, experiment first, defer, or reject.

Prioritize these mappings:

| Proposal | Candidate integration point reported in conversation | Main conflict to detect |
|---|---|---|
| Intent and phase adaptation | Capability Planner, Execution Profile/Router | Duplicate orchestration or incompatible profile semantics. |
| Portable methods | Capability Registry, model-aware prompt compiler | Model-specific assumptions presented as universal portability. |
| World of reference and epistemic status | Context Compiler, canonical records | Fiction, simulation, or hypotheses promoted to empirical facts. |
| Inquiry and dependency genealogy | Knowledge and Idea Fabric/PIV | New parallel canonical store or destructive reinterpretation. |
| Proportional rigor | RIEMS, interaction policy | Heavy workflows for simple requests or inadequate verification for consequential claims. |
| Developmental evidence | Vault, assessment skills | Intrusive profiling or unsupported competency scores. |
| Privacy and retention | Existing security architecture | Prompt-only enforcement or uncontrolled context export. |
| Outcome measurement | Performance Ledger | Metrics that reward verbosity, apparent sophistication, or invented certainty. |

## Revise narrowly and preserve the critical path

Prefer extensions to existing contracts over new engines. Separate mission text, experimental skills, durable schema/security changes, and optional later capabilities. Confirm what Foundation-0 needs now for compatibility and what can remain a research artifact.

The conversation reports that B3 requires ADR reconciliation before the affected stage begins; verify and follow the actual current rule. Use the repository's ADR process for material decisions. Do not label this handoff “approved” because the user welcomed a plan: agreement to explore and package is not acceptance of every schema, component, metric, or experiment.

Where source visibility is incomplete, retain explicit uncertainty. The research plan's A–D arm definitions, instrument-adequacy example, and several operational acceptance recommendations are handoff additions. Do not retroactively attribute them to the original dialogue.

## Validate and deliver reviewable evidence

Run checks appropriate to actual changes: document links and consistency for documentation; contract/migration checks for schema changes; privacy/access and recovery checks for enforceable guarantees; measured task comparisons for skills. Avoid creating ceremonial tests that merely repeat prose. Review the diff for duplication, accidental authority changes, unsupported implementation claims, and stage expansion.

Before any commit, verify the affected changes as the source handoff proposed. Follow current repository instructions and the user's authorized workflow for commits, pushes, and publication; package creation alone does not request those actions.

Deliver a concise reconciliation report with verified repository identity and commit, authoritative documents and supersession, accepted/deferred/rejected proposals and reasons, targeted changes, verification results and limits, and remaining decisions. Keep separate headings for separately requested checks. Every assertion of current behavior should have repository or execution evidence.

## Stop conditions for unsupported claims

If the intended repository is unavailable, produce a gap list and proposed edits without claiming current reconciliation. If baseline documents conflict, preserve the conflict until authority is resolved. If no experiment has run, label expected benefits untested. If older conversation detail cannot be recovered, label reconstruction rather than inventing chronology, user agreement, quotations, or hidden model reasoning.
