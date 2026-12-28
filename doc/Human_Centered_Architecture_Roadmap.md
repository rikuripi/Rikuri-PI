# Rikuri Pi | Human-centered intelligence, knowledge and creative work

**Architecture roadmap and agent handoff · Revision 1 · Planning proposal**

**Recommendation at the baseline** — Continue the approved Ownership Core work. Keep Stage 00 on its existing sandbox track. Review how evidence points back to a source before committing to new storage formats. No gap found so far warrants reopening kernel design.

**Authority** — This document adds no gate, permission, work item, dependency or implementation approval. “Formal” below means the repository already directs the work. “Proposed” means a recommendation to consider within an authorized review. “Research” means an open question. A date, stage heading or example never promotes a proposal into approved work.

## 1. Using this reference during a handoff

1. Read [agent rules](../AGENTS.md), the [live Foundation plan](../doc/Rikuri_Pi_Foundation0_Rebaselined_Stage_Plan_v2.1.md), applicable accepted decisions and the latest relevant Build Record. Use the [Master Build Sequence](../doc/Rikuri_Pi_Master_Build_Sequence_v1.1.md) for later product stages. Foundation **01** and product **1** are different milestones.
2. Check the worktree, current branch, fetched main commit, active PRs and assigned item. Preserve other sessions’ changes. Distinguish merged, under review, partial and formally accepted. If this snapshot is stale, follow the live plan. If another agent owns the item, leave it to that agent.
3. For authorized implementation, write the five-part Task Contract in the Build Record before editing. State outcome, scope and risk, evidence for completion, authority and limits. Follow repository review, safety and merge rules. A planning request ends with the plan.
4. At the next relevant checkpoint in §4, compare actual evidence with the expected outcome. Record the decision in the existing handoff. Continue approved work under AGENTS §6. Ask for a decision only at a real boundary described in §5.

### Historical snapshot of [main 4b6d6ac](https://github.com/rikuripi/Rikuri-PI/commit/4b6d6ac9dc8e8e47a3104872f98c97bd797e5973)

- [Stage 00 gate](../docs/stage-gates/foundation0/00-bootstrap-kernel.md) remains open. S00.13 admitted the first sandbox candidate on December 25, 2026 ([result](../docs/build-records/2026-12-25-s00-13-admission-result.md)); closing the stage awaits the owner. This roadmap provides no reason to resume that probe or close the stage.
- Stage 01 is active. S01.03–07 are checked through scoped FTS5 search. S01.01, .02 and .14 have implementation but remain unchecked. S01.08 step 1 merged in PR #123. The [Build Record](../docs/build-records/2026-12-25-s01-08-markdown-projection.md) assigns chats and notes as pages to a separate step 2. The overall item remains open. Consult the live plan for subsequent merges. Verify the live sequence before selecting another item.
- Evidence here is repository inspection. No runtime, retrieval quality or recovery result is inferred from a checkbox. The next useful planning output is a short trace showing how a claim leads back to an exact source version and what happens when that source changes or is forgotten.

## 2. Design purpose and boundaries

Help a person think more broadly, examine evidence more deeply and create work they recognize as their own. A useful test is whether the person can reopen the evidence, disagree with the analysis, revise it and use the result independently.

**Formal direction.** [Paideia ADR 0008](../docs/architecture/adr/0008-proposed-paideia-skills-and-intellectual-continuity.md) places learning in skills, uses existing task-local planning and profile mechanisms, and keeps saved evidence voluntary under existing knowledge ownership. D1–D3 establish direction. They do not demonstrate learning efficacy or change Foundation sequencing.

**Proposed behavior.** Let the user choose between a hint, a challenge, a demonstration and delegation. Preserve their words, choices and uncertainty. Distinguish source statements, measurements, interpretations, fictional premises and unresolved questions. Keep a brainstorm separate from accepted story canon. Explore character motivations as hypotheses. Never turn those hypotheses or a user's explorations into a hidden psychological profile. A saved reflection should be voluntary, inspectable, correctable and removable.

| Placement | What belongs here | Decision rule |
|---|---|---|
| Existing core | Identity, ownership, transactions, content lifecycle, source versions, claims, relationships, project scope and retrieval boundaries | Keep one authoritative path for access, correction, forgetting and recovery. |
| Proposed shared capabilities | Evidence references across formats, comparative study, consolidation, model adapters and retrieval evaluation | Start in the first authorized consumer. Extract a shared capability when another consumer needs the same behavior and lifecycle. |
| Optional extensions | Writer’s studio, literary analysis, philosophy collections, art and photography tools, 3D viewers and specialized notebooks | Keep domain vocabulary, visualization and specialized operations with the extension. Use governed services for persistence. |
| Research | Longitudinal learning outcomes, autonomous inquiry, cross-domain pattern quality, spatial retrieval and new index backends beyond approved trials | State a question, baseline, cost limit, failure condition and decision before an experiment. No standing background job. |

## 3. Storage review before adding anything

**Formal baseline.** [Storage](../crates/rikuri-storage/README.md) owns SQLite transactions, one writer and checked migrations. Content owns protected bytes. Sources own versions and passages. [Knowledge](../crates/rikuri-knowledge/README.md) owns scoped concepts, claims and typed relations under [ADR 0017](../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md). Projects resolve resources. Search returns scoped evidence under [ADR 0018](../docs/architecture/adr/0018-proposed-retrieval-index-boundary-and-backend-experiment.md). Models, tools, indexes and viewers use governed interfaces. Only validated promotion changes canonical state.

**Proposed review.** Trace the following cases against actual callers and tests. Mark each supported, unproven or deferred with an evidence link. These are design questions, not extra Stage 01 exit tests.

| Question | Smallest useful evidence | If missing |
|---|---|---|
| Can a citation survive an edit? | Import two versions of one paragraph. Resolve the old passage to its original version or show it is unavailable. | Inspect version identity and resolution before changing storage. |
| Can a new format coexist with text? | Sketch a video time interval and an image region alongside the current character range. | Keep [SourceSpan](../crates/rikuri-sources/src/model.rs) text-specific. Consider a companion locator only with a concrete consumer. |
| Can one work have several representations? | Trace an original, a thumbnail and a note to their owners, versions and retention decisions. | Reuse source and artifact relations first. Defer a new object family pending evidence. |
| Can competing interpretations coexist? | Trace two attributed claims about one passage, their stance and a correction. | Check relation targets and attribution. Document any missing evidence link without inventing a truth score. |
| Can derived data be replaced? | Trace a search result back to canonical IDs after rebuilding an index. | Keep index identity and model version separate from source identity. Never mix incompatible vector spaces. |
| Can access and deletion be enforced? | Trace scoped reads, forgetting, old-snapshot restore and regenerated derivatives. | Flag any leak or resurrection immediately. Distinguish stale references from retained protected content. |

For future media, prefer a permitted reference plus selected observations. A video reference could carry provider ID, version evidence if available, start and end in milliseconds, and a coverage note. If the source changes or disappears, show that uncertainty. Do not imply a full viewing from captions or sampled frames. Save authorized excerpts or files only when useful. A literary reference should identify edition and translation alongside chapter or verse. Preserve the differences between these coordinates.

**Decision to defer** — No universal locator schema, new database, mandatory embedding provider, full-media archive or persistent learner profile follows from this review. If a later format needs only an adapter, leave the kernel unchanged.

## 4. When to pause and reflect

A checkpoint is a short evidence review at a natural handoff. Use existing Build Records. Do not suspend unrelated work or wait for an extra sign-off just to record a deferral.

| When | Formal work | Proposed reflection and next action |
|---|---|---|
| S01.08 handoff | Preserve edited generated Markdown and base references under the two one-way flows. | Check whether the source, revision and user edits remain distinguishable. Reuse the evidence for §3. Leave media support out. |
| S01.09 corpus freeze | Freeze at least 20 known-answer questions from real imported history under the approved handling rules. | Identify provenance and ambiguity failures. Keep synthetic future examples separate from the measured baseline. |
| S01.01/.02/.14 completion or next relevant contract change | Finish the approved content, object and knowledge scope. | Trace one source → passage → attributed claim → correction. If a link is missing, decide whether an existing acceptance criterion requires it. Otherwise defer. |
| S01.10–13 and .15 | Follow backup, revocation, restore, ADR, E3 and inert grant requirements. | Check stale derived data and forgotten evidence. Grants remain inert. Escalate an actual privacy failure immediately. |
| S01.16 / E7 | Compare FTS5, sqlite-vec and LanceDB as prescribed, including local image retrieval. Record recall, p50/p95, recovery, isolation, forgetting and rebuild. | Disqualify isolation or forget failures. If FTS5 meets the current floor, ship it with the vector interface unused. Record evidence that would justify revisiting. |
| Stage 01 exit | Verify F2/F6 from clean checkout, retrieval floor, E3/E7 outcomes, required ADRs and module contracts against the live checklist. Owner decides closure after the drill. | Summarize supported cases, actual blockers and deferred work separately. Avoid adding speculative exit criteria. |
| Foundation 02–05 | Follow trust and money, execution boundary, harness and freeze gates in order. | At 02 review consent, cost and Local Only. At 03 verify inspection cannot execute content. At 04 keep model choices in adapters. At 05 review one text case and one hypothetical media case for irreversible coupling. |
| First real extension and subsequent reuse | Follow the accepted product scope at that point. | Compare the user outcome with the simpler workflow. Keep, simplify, share or retire the feature. Record why. |

## 5. How agents decide whether to continue

- **Continue** when the current contract covers the work and evidence meets the existing criteria. Report S/T/E identifiers, commit, checks and remaining uncertainty. Apply §6 of the agent rules to the next approved item.
- **Defer** when the gap affects only a future use case. Record the first consumer and the event that would justify reopening it. Continue current work. No speculative migration.
- **BLOCKED** when a required outcome cannot be met within scope or limits. Record the exact failing check, evidence and smallest proposed next task. Follow all formal stop-the-line rules, including critical safety failures.
- **NEEDS_OWNER_DECISION** when scope, authority, material conflicts, risk, review limits or stage closure require the owner. Stop affected work. Present the smallest decision, alternatives, cost of deferral and recommendation. Do not silently amend an accepted decision.

**Promotion from research to implementation.** Identify a real user task and a reproducible failure of the existing approach. Present the smallest remedy and a no-change option. For a material invariant or scope change, obtain an owner decision and record it in the governing ADR or plan through the normal process. Identify the responsible stage, caller, test, rollback and budget. Start implementation only under the resulting authority and a fresh Task Contract. Routine choices already covered by an approved item use the normal process.

**Copy into an existing handoff**

> Reviewed commit / branch / active owner — …
> Approved item and evidence — …
> What the user can now do — …
> What failed or remains uncertain — …
> Disposition and reason — continue / defer / blocked / owner decision
> Next authorized item or reopening trigger — …
> Owner question, if needed — …

## 6. Later product roadmap

The stage names below identify existing homes. The examples are proposals for those stages, with no new commitment or resequencing.

| Product stage | Candidate first use and evidence to review |
|---|---|
| 1 · Capture continuity | Reopen a saved observation at the correct edition or source version. Check the unavailable-source experience. |
| 2 · Creative Studio | Let a writer compare two interpretations, try a revision and choose what becomes canon. Confirm a rejected suggestion stays out of canon. |
| 3 · Rikuri Link | Capture a reference away from the desk. Verify identity, ownership and duplicate handling on return. |
| 4 · Model Lab | Compare local and hosted models on the same permitted evidence. Measure citation quality, latency and cost. Enforce Local Only before building requests. |
| 5 · Creative research | Conduct a bounded study of authorized literature or video. Preserve exact references, coverage, counterexamples and separate interpretation. |
| 6 · Agent governance and Project Graph | Review proposed relationships across projects with attribution. Test that a restricted source cannot leak into another space. |
| 7 · Personal Mesh | Consider recurring research only with explicit scope, budget, cancellation and a useful change report. |
| 8 · Rich domains | Pilot one optional art or 3D viewer. Reopen a saved region and handle changed geometry visibly. Keep viewer-specific state in the extension. |
| 9 · Team readiness | Exercise sharing and revocation before exposing collaborative evidence. Keep personal reflections private by default. |
| 10 · Inquiry and Discovery | Compare perspectives across literature, philosophy and other disciplines. Label analogy, contradictory evidence and open questions. Evaluate whether users can independently defend or revise the synthesis. |

### Threads and tapestries

A thread is a question with its sources, earlier interpretations and unresolved doubts. A tapestry is one possible answer woven from several threads. These are ways to view existing records. A passage can support competing readings without changing the original.

- **Stage 2.** A writer asks why an ending feels predictable. Offer one question if invited. “What did the reader assume that the scene never actually said?” Let the author try or reject a different reading, keep both drafts or pause without saving a lesson.
- **Stages 4 and 6.** Measure how reliably a method cites the supplied passage. Review proposed relationships under current permissions before using them across projects. Keep generated summaries separate from independent evidence.
- **Stage 10.** In an authorized inquiry, try the same question on a design brief. Does “fast text entry” imply a physical keyboard? A tactile accessibility need could make the keyboard essential. The analogy suggests a test of input methods with the intended users. It supplies no evidence about their preferences. Show the shared assumption, where the comparison breaks and which decision the test could change.

For proposed comparisons and failure cases, see [Test Strategy §22](Rikuri_Pi_Foundation0_Test_Replay_and_Acceptance_Strategy_v1.2.md#22-paideia-direction-and-future-acceptance). These examples preserve the stage order and require no new store.

## 7. First proposed study after the relevant approvals

**Can a writer find and challenge a pattern in a classic?** Use an authorized edition and a writer-selected question such as whether interruptions increase during conflict. Begin with ordinary text search and manual notes. Define an interruption, inspect matched passages and counterexamples, and distinguish counts from interpretations. Link each observation to its edition and passage. Let the writer save a technique, reject an inference and apply an idea to an original scene.

Review whether the writer can retrieve the evidence later, explain the pattern in their own words, correct a citation and remove the saved study. Compare effort and accuracy with the simple baseline. If ordinary search and notes suffice, keep that workflow. Try a video demonstration only when a real need for time-based evidence appears. Revisit shared storage only if the second case exposes a concrete limitation.

**Example handoff at S01.08** — At the relevant review, reuse one example of an edited projection to assess provenance. Compare the step 1 evidence with the chat and note cases in step 2. Carry forward one question: can the user return from an interpretation to the exact evidence they saw, even after edits, while respecting subsequent forgetting?
