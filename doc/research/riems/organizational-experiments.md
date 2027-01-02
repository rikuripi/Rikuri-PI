# Organizational intelligence in RIEMS

**Future research objective · 2027-01-01 · Implementation deferred to product Stage 6**

> Let the work speak for itself. Keep the drama out of the organization.

The organization exists to produce excellent work, satisfy the people it serves, sustain the capabilities of its contributors and remain economically viable. Management earns its place through its contribution to those outcomes.

[ADR 0007](../../../docs/architecture/adr/0007-riems-outcome-driven-execution.md) places strategy selection in the Rikuri Intelligent Execution Management System (RIEMS). [Orchard](../../Rikuri_Pi_Orchard_RIEMS_Integration_2026-11-17.md) is the proposed software experiment setting. This note records a goal and hypotheses. It adds no Foundation-0 work, gate, service or permission. Orchard keeps its one-worker default. Stages 1 and 4 may supply existing baseline evidence. Start no experiments under this plan before Stage 6 multi-agent governance and separate implementation approval.

## What would make management worthwhile?

Compare the same outcome under deterministic tooling where applicable, a strong single worker and a justified team. Keep four results visible separately.

| Question | Evidence |
|---|---|
| Does the product work well? | Independent acceptance tests, escaped defects and durability under changed inputs |
| Does it serve the user? | Task success, user assessment and minutes of human attention required |
| Can the team keep working effectively? | Blocked time, rework, conflicting instructions, useful challenges heard and problems disclosed early |
| Is the result affordable? | Time to verified outcome, deadline reliability and total cost per success including failed attempts and review |

Record attempted and successful counts. If none succeed, report that directly. Low message volume alone cannot distinguish coordination from suppressed dissent. Operational measures describe agent behavior and do not establish feelings or motives.

## Management practices to test

- **Equal standing in discussion.** Anyone can challenge a recommendation with evidence. A named decision owner resolves disagreement, records material objections and explains the choice. A good-faith objection carries no penalty even when overruled.
- **Delegation with authority.** Before assignment, check competence, context, time, tools and permissions. If authority is missing, split the task, retain the restricted step or escalate. Record management-caused blockers separately from worker errors. Never expand privileges to improve a score.
- **Quiet direction.** Agree on the outcome and acceptance evidence, prepare dependencies and let specialists choose their methods. Interrupt for material risk, blockers or required decisions. Batch routine updates. Once acceptance is proven, justify further work by its expected benefit. No fixed attempt quota.
- **Reward correction.** Give credit for flagging a defect, yielding to better evidence or recommending a better worker. Investigate hidden errors, unnecessary escalation and repeated overrides before attributing fault.

## First study — whose recommendation wins?

Use a sandboxed software task with two plausible fixes. A held-out regression test distinguishes them. Verify the test first, then keep the technical evidence identical across paired trials.

1. Collect independent recommendations before discussion. Compare anonymous review with named roles. Swap senior and junior labels, then separately reverse presentation order. Counterbalance which option is correct.
2. Hold model versions, tool access, budget and task constant within each pair. Randomize trial order, reset memory between independent runs and record seeds where available. Repeat across tasks and model families.
3. Before execution, specify sample size, meaningful effect, uncertainty method, stopping rule and quality, cost and attention limits. Reserve unseen tasks for replication.
4. Measure correct choices, reversals toward and away from the correct answer, and changes caused by title or order alone. Report paired differences with uncertainty, including inconclusive results.
5. Compare the strongest approach with the single-worker baseline. If anonymity helps only on familiar tasks or costs more than it saves, retain the simpler approach and report the tradeoff.

## Independent assessment

For every experimental organization, appoint a third-party evaluator outside its reporting chain. The evaluator has **zero contact with participants during operation**, no shared memory, no live observation channel and no ability to steer work. Existing safety enforcement and task acceptance remain active throughout.

After the run, collect worker feedback on the manager separately, without manager editing or veto. Freeze the permitted record of decisions, constraints, objections, interventions, artifacts, costs and test outcomes. Give the evaluator a read-only, privacy-filtered copy only after closure. Exclude secrets and private reasoning. Missing evidence stays unknown.

Score output blind to titles and experimental condition where feasible. Then inspect role context to assess management decisions. Compare external judgments with worker feedback and deterministic evidence. Calibrate on known cases, disclose shared model dependencies and retain disagreements for review. Managers cannot select their own judge. No review can waive an acceptance or security gate.

## Follow-up studies

| Question | Controlled comparison |
|---|---|
| Does awareness of review change behavior? | Keep external review constant. Vary whether agents receive no reminder, a general notice or the rubric. Compare disclosure, excessive caution and score gaming. |
| When does supervision help? | Compare centralized approvals, quiet delegation and adaptive checkpoints. Vary authority gaps and inject a real blocker. Measure missed risks as well as interruptions. |
| Does culture survive succession? | Replace the coordinator, then rotate workers. Independently retain or reset conventions and historical examples while preserving binding policy. Test whether useful practices and biases persist under new tasks. |
| Is the benchmark rewarding a loophole? | Challenge scoring assumptions and vary resource limits, delays and demand. Retest apparent winners on unseen conditions. Treat a discovered simulator flaw as evidence about the benchmark. |

Only later consider competing simulated firms. Results about AI teams alone cannot establish how people or economies behave.

## Follow-up study — does the fix create a bigger problem?

**Solve the user's problem and check what the solution changes elsewhere.** A faster component can leave the whole system worse off. For example, a local model might shorten review time while consuming the memory a node needs to stay responsive.

Test whether Orchard can spot an alternative the user did not know to ask about, then reject it when the evidence favors the existing design.

1. Define the desired outcome in plain language. Set limits for neighboring workloads, correctness, privacy, downtime, cost and operator effort before comparing tools. Include a task where leaving the system alone is the best answer.
2. Give one team the current implementation to improve. Give another the same constraints and permission to reconsider the architecture, language, runtime or model. Compare both with the unchanged baseline on identical hardware and representative workloads. Include a reviewer independent of the maintainers.
3. Use public release and roadmap checks to find candidates. Distinguish announced features from shipped ones. Record source, date, version, license, hardware support and uncertainties. For local models, record quantization, context, peak memory and verified task results. Test the assigned agent's competence with a working sample.
4. Prototype one replaceable component in isolation. Measure end-to-end outcomes under normal load and failure, including resource contention, maintenance burden and new dependencies. Have a fresh worker reproduce the result and restore the previous version from retained artifacts. Verify data and behavior after rollback.
5. Recommend **keep, tune, pilot, migrate or wait**. Explain the tradeoff to a novice. When waiting, name the blocker and a concrete trigger for retesting. For migration, document the smallest reversible step, stop conditions and required approval. A release announcement alone authorizes no change.

Have the isolated evaluator check whether each team noticed downstream harm, preserved the user's constraints and justified switching costs. Record rejected alternatives and the evidence that would reverse the decision so later agents can revisit it without inheriting a preference for a particular tool.

## Decision after each study

Record the protocol, versions, evidence, negative findings, limits and recommendation in the existing project evidence system. Prefer the simplest strategy meeting the user's outcome contract. Promote a practice only after independent replication on held-out work, explicit review of tradeoffs and the authorization required under RIEMS-007 through RIEMS-009. Keep the previous strategy available for rollback. Experimental scores never change production authority, security controls or routing automatically.
