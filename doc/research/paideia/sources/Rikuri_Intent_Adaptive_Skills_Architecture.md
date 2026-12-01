# Rikuri Intent-Adaptive Skills Architecture

Prepared November 30, 2026. Status: proposed architecture, not current implementation. Current Git is unverified. Source labels and dated baselines B1–B4 are defined in [the charter](Rikuri_Paideia_Charter.md#baseline-references--as-reported-in-the-conversation).

## Design objective and direction

**User direction:** capabilities should adapt to creative work, theoretical science, experimentation, investigation, brainstorming, business planning, and entrepreneurship, while enabling crossover methods. The user asked whether this can be systematized effectively; the conversation did not establish that it can.

**Source-supported proposal:** distinguish what software must guarantee from what a model should be taught to do. Use three logical layers: a dependable architectural foundation; adaptive selection of methods and execution; and portable intellectual skills. These need not be separate services.

The proposed rule is to start reasoning methods as skills and place persistent authoritative state, enforceable guarantees, and security boundaries in architecture. Promote a skill's operations to software when measured reliability, reuse, latency, or cost justifies it. B4 is the reported integration anchor for selecting the least complex adequate strategy; verify its actual contract first.

## Responsibility map — proposed

| Capability | Initial home | Boundary |
|---|---|---|
| Question formulation, philosophical adequacy, assumption analysis | Portable skills | Suggest better questions; do not silently replace user intent. |
| Thought experiments, counterfactuals, intellectual lenses | Portable skill collection | Preserve assumptions and domain validity conditions. |
| Breakthrough Mode | Composed workflow | An exploratory name, not a guarantee of discovery. |
| Evidence examination, causal analysis | Skills plus tools | Interpretation is fallible; calculations and source checks need inspectable outputs. |
| Attention management, proportional rigor | Engagement policy and RIEMS | Account for usefulness, cost, interruption, and stakes. |
| Source provenance, epistemic dependencies, version history | Canonical data architecture | Durable, inspectable links and recoverable updates. |
| Intellectual privacy and access boundaries | Vault and security architecture | Enforce independently of prompt compliance. |
| Adaptive apprenticeship | Skills and engagement policy | Voluntary assistance; distinguish supported from independent performance. |
| Competency and development evidence | Vault records plus assessment skills | Preserve evidence and context rather than unexplained scores. |
| Epistemic rebasing | Architecture plus interpretive skills | Locate recorded dependencies; reassess conclusions without rewriting history. |

This is a proposed allocation, not a claim these components exist. Thought Experiment Engine, Question Intelligence Engine, Retrospective Discovery Engine, and Intellectual Lens Library are conceptual capability names, not proof of separately deployed engines.

## Integration with reported existing components

The retrieved conversation maps extensions to B1/B2 and B4 as follows:

| Reported component | Proposed addition |
|---|---|
| Capability Registry | Compact skill descriptions, versions, prerequisites, and profile compatibility. |
| Capability Planner | Select methods using intent, phase, uncertainty, and required outcomes. |
| Execution Profile/Router | Resolve imaginative latitude, reasoning depth, tools, model capability, and validation obligations. |
| Context Compiler | Include relevant assumptions, world of reference, epistemic status, and selected skills. |
| RIEMS/model-aware prompt compiler | Adapt execution strategy and instruction format while preserving canonical methodology. |
| Performance Ledger | Record quality, regressions, time, cost, and user disruption. |
| Workflow Engine | Compose selected methods rather than add competing orchestration. |
| PIV/Knowledge and Idea Fabric | Preserve authorized inquiries, sources, hypotheses, decisions, and developmental evidence. |

Resolve actual names, ownership, and interfaces against current repository documents. “Application/Capability Registry” also appeared in the source; do not create a second registry to accommodate inconsistent naming.

## Intellectual Engagement Profile (IEP)

**Source-supported proposal:** infer a small, dynamic profile from the request, project context, and preferences, asking only when meaningful ambiguity affects the result. An IEP describes an undertaking, not a fixed identity or occupation. It may change within a task.

Illustrative contract; field names are a design sketch, not an accepted schema:

```yaml
intellectual_engagement:
  intent: theoretical_exploration
  world_of_reference: hypothetical
  phase: hypothesis_generation
  objectives: [explore_explanations, develop_testable_hypotheses]
  imagination: expansive
  reasoning_rigor: high
  empirical_verification: deferred
  preferred_skills: [question_intelligence, thought_experiment]
  user_engagement: adaptive
  constraints:
    - label_speculation
    - preserve_competing_explanations
    - do_not_claim_empirical_confirmation
  completion_criteria:
    - coherent_hypotheses
    - explicit_assumptions
    - potential_validation_methods
```

Deferred verification permits exploration; it does not authorize reporting confirmation. Rigorous reasoning and expansive imagination are independent dimensions, not endpoints of one slider. A transition from hypothesis generation to experimental design should change verification obligations. A transition to publication should require evidence appropriate to the asserted claims.

**Handoff elaboration:** make inferred profiles correctable, identify material unresolved ambiguity, and retain a compact account of a consequential profile change. These are recommended acceptance properties, not recovered implementation decisions.

## Profiles and crossover

| Undertaking | Useful approach | Evaluation obligation |
|---|---|---|
| Fiction | Imagination, narrative experimentation, psychology | Artistic value, intended internal consistency; factual research when the author needs it. |
| Theoretical science | Abstraction, mathematics, radical hypotheses | Coherence, explicit assumptions, implications; distinguish proposed theory from empirical confirmation. |
| Scientific experimentation | Controlled observation, falsification | Validity, reproducibility, methods, uncertainty. |
| Investigation | Skepticism, source tracing, causal inquiry | Corroboration, provenance, justified conclusions. |
| Brainstorming | Divergence, analogy, premise inversion | Diversity and usefulness before premature elimination. |
| Business planning | Systems thinking, forecasts, decision theory | Feasibility, sensitivity to assumptions, robustness. |
| Entrepreneurship | Opportunity discovery and experiments | Customer value, validated demand, sustainable economics. |
| Engineering | Decomposition, prototypes, verification | Functionality, reliability, fitness for use. |
| Philosophy and learning | Conceptual analysis, guided discovery | Clear arguments and independent application. |

These are illustrative starting points. A historical novelist can require more source checking than an early speculative scientist. Game theory may help fiction; narrative methods may help communicate a scientific hypothesis without supplying scientific evidence. Transfer methods deliberately without transferring unsupported factual authority.

## Portable skill contract

The conversation proposes core methodology, suitable intents, applicable phases, domain adaptations, prerequisites, validity conditions, failure modes, complementary skills, crossover opportunities, and evaluation criteria. Add explicit activation/skip rules, inputs/outputs, version history, and tool boundaries when consequential. A simple skill may remain a single Markdown file.

Three distinct portability claims must be evaluated:

1. **Instruction portability:** compatible models can read the methodology.
2. **Tool portability:** compatible agents can use structured interfaces and tools.
3. **Context portability:** authorized systems can access relevant accumulated records.

Readable instructions do not prove equivalent performance, tool compatibility, or permission to transfer context. Skills alter contextual guidance, not automatically trained weights. Smaller models may need examples, staged execution, computation, or external verification. No cross-model results were supplied.

## Minimum skill set and composition

Start with a few high-value methods: Question Intelligence; Thought Experiment; Evidence Discernment; and, as needed, assumption analysis and synthesis. Avoid hundreds of unevaluated skill files.

Evidence Discernment, as proposed in the source, identifies the actual claim, separates evidence from inference and rhetoric, finds the most consequential weakness, considers alternatives, decides whether verification is warranted, and makes the minimum useful intervention. It should apply equivalent standards to competing claims and avoid fabricated verification or unnecessary disruption.

Breakthrough Mode can compose reframing, assumption excavation, lens selection, counterfactual exploration, prioritization, evidence review, and synthesis. Omit stages that do not help. Discovery is an untested possible outcome, not a completion guarantee.

Progressive activation should support direct answers, one or two targeted skills, and deeper composed workflows. Quiet assistant, intellectual companion, intellectual mentor, and research collaborator were suggested engagement preferences; they are not requirements to expose four permanent UI modes.

## Decisions awaiting reconciliation

Is IEP a field on Execution Profile, a referenced contract, or another representation already supported? Which metadata is necessary now? Which portable formats do current agents actually accept? How will phase misclassification be detected? Can adaptation outperform a simpler well-written instruction? Does any proposed addition duplicate the current planner or context compiler?

Prefer the smallest compatible extension. Use [the research plan](Rikuri_Paideia_Research_and_Implementation_Plan.md) to test benefits before infrastructure expansion and [reconciliation instructions](Rikuri_Architecture_Reconciliation_Instructions.md) before repository edits.
