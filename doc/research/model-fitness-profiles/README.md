# Model fitness profiles — proposal

| Field | Value |
| --- | --- |
| Status | **Proposal for owner review. Not scheduled, not run, authorizes no work.** Parked in the [parking lot](../../../docs/PARKING_LOT.md) |
| Date | 2026-12-19 |
| Raised by | Owner, 2026-12-19, from the October 2026 small-model experiments |
| Question | Can Rikuri measure a local model before trusting it, then steer it, route around its weaknesses, or refuse it, so users get better results than blind trust would give them? |
| Builds on | [Architecture §11.2](../../Rikuri_Pi_Architecture_Spec_v1.7.md#112-evidence-directed-task-classification-and-small-model-profiles) (small-model profiles), [PRD §8.4](../../Rikuri_Pi_PRD_v1.2.md#84-evaluation-and-continuous-improvement) (Rikuri may adapt model profiles and bounded harness settings), [PRD HAR-002](../../Rikuri_Pi_PRD_v1.2.md#harness-intent-and-evidence-refinement--october-2-2026) |
| Earliest fit | Product Stage 1 (single-worker baselines) and Stage 4 (routing), per the PRD sequence. Not Foundation-0 |

## 1. The idea

Many Rikuri Pi users will load a small local model and trust whatever it says. They will not know that a 4B model can get the facts right and still break the output format, drop a correction, or run out of time. Rikuri can know this before the user is affected.

When a user adds a model, Rikuri tests it on the jobs Rikuri actually gives models. From the results it builds a **model fitness profile**: what the model is good at, what it is weak at, which settings bring out its best, and which jobs it should not be given at all. The harness then uses the profile to:

- **steer** the model with the settings that measured best for it;
- **route** each job to this model, another model, or deterministic code;
- **check** its output with the strictness its weaknesses call for;
- **tell the user** plainly what the model can and cannot be relied on for.

The promise is honest: Rikuri gets the best this model can give and keeps it away from work it does badly. It cannot make a weak model strong.

## 2. Evidence that it works: October 2026

The owner ran a series of bounded experiments from 2026-10-20 to 2026-11-06 on a small Qwen3 model (CPU-only, llama.cpp, offline in an Ubuntu VM). The job was narrow: from a few short notices about one event, extract date, start time, duration, capacity and venue, each with its source and an exact quote. Four fixed cases were used: **base** (all facts present), **missing** (one fact absent), **conflict** (sources disagree) and **corrected** (a later notice corrects an earlier one).

| Experiment | Change, everything else fixed | Usable answers |
| --- | --- | --- |
| Schema comparison | Prompt only vs. schema-constrained output | **0/4 → 3/4** |
| Sampling | Greedy vs. temperature 0.7 | 2/4 vs. 1/4 |
| Prompt length | 1,208-byte vs. 945-byte prompt | 1/4 vs. 2/4 |
| Coverage prompt | Short prompt vs. per-source coverage prompt | 2/4 vs. 3/4 |
| Source isolation | One call vs. one call per source, merged by code | 1/4 vs. 1/4 |

What this showed:

1. **Harness settings changed the result more than anything else.** The same model went from no usable answers to three of four when output was constrained to a schema. That is exactly the kind of gain a profile would capture and apply automatically.
2. **Some weaknesses do not yield to settings.** The *corrected* case failed under every configuration: the model kept dropping the earlier statement it should report as superseded. A profile should record this as "do not use for this job", not keep searching for a better prompt.
3. **When the model finished, its facts were usually right.** Failures were format, coverage and time, not invented facts. A profile needs to separate these, because each has a different remedy.
4. **Speed decides what is practical.** Calls took 105–180 s on two CPU threads with about 5.2 GiB of memory, and about half hit the 180 s deadline. A profile must record time and memory, not just accuracy.
5. **The checker needs calibration too.** An exact-quote check rejected every answer, while independent review accepted several as correct quotes of different length.

Limits of this evidence: four cases, one sample each, reused across rounds, AI review only. Results point in a direction; they do not qualify any model. The raw records and evidence (about 230 MB) are untracked in the owner's Mac checkout under `docs/build-records/2026-10-2*` and `docs/research/model-profile-eval-v0.1/`; they are not in the repository. The pilot's own decision was to keep deterministic extraction for that input family and leave Qwen as an unqualified research candidate.

The October work also produced reusable design pieces, held in the same untracked folder: a five-dimension scoring rubric (correctness, completeness, evidence, uncertainty, clarity) with four outcome levels (usable – complete, usable – with limitations, unusable, not established), owner-approved on 2026-10-20; a 60-question corpus covering lookup, synthesis, calculation, conflict and insufficient evidence; and a bounded extraction profile with 16 acceptance cases.

## 3. What a profile can adjust

| Lever | What a test reveals |
| --- | --- |
| Output constraint (schema or grammar) | Whether the model needs it to produce valid structure |
| Decoding (greedy or sampled) | Which gives more usable answers for each job type |
| Prompt style and length | Which wording and length suit this model |
| Task decomposition | Whether splitting a job into smaller calls helps or only costs time |
| Context size and chunking | Where accuracy falls as input grows |
| Output checking | How strict validation must be, and where exact matching is too strict |
| Time and memory limits | Whether a job is practical on this hardware at all |
| Routing | Per job: use, use with extra checks, or do not use |

## 4. Proposed shape

### 4.1 Job types tied to real work

Test the jobs Rikuri gives models, not general intelligence. A starting set, from the October corpus: field extraction, conflict handling, admitting missing information, simple calculation from sources, and following the output contract. Add job types as Rikuri gains features.

### 4.2 Generated test cases

Write templates that generate fictional events, dates, conflicts, corrections and omissions. Because code creates each case, code also knows the correct answer. This gives:

- unlimited fresh cases, so neither the model nor the harness tuning can learn the test;
- automatic scoring against the generated key, without a human per answer;
- control over difficulty, such as more sources or subtler corrections.

Keep a small hand-written set as a sanity check that the generator is not testing only its own patterns.

### 4.3 Two tiers

- **Quick screen** when a user adds a model, minutes long: does it load, how fast, how much memory, does it follow the output contract, does it admit missing information, any obvious failures. Enough to set first settings and warnings.
- **Full qualification**, run in the background or overnight for jobs that matter: dozens of cases per job type, repeated runs, paired comparisons of two or three setting combinations. On the October hardware, 120 calls would take three to six hours, so this cannot block first use.

Tune on one set of cases and measure on a separate fresh set, so the chosen settings do not merely fit the test.

### 4.4 The profile record

Bound to the exact model identity: model file hash, quantization, runtime and version, context size and hardware class. A change to any of these makes the profile stale. The record holds, per job type: the outcome-level rates with uncertainty, serious-error counts, time and memory, the best settings found, and a verdict (**use**, **use with checks**, **do not use**). It keeps the evidence it was built from.

A profile is learned, derived state. Changes go through Rikuri's normal path: validate, write durably, read back, promote atomically, keep the last known-good, and support rollback.

### 4.5 Watching real use

A test is a starting point. Rikuri should also count, per model and job type, how often outputs are rejected by validation or corrected by the user, and lower a verdict when real use disagrees with the test. It should not raise a verdict without a new qualification run.

### 4.6 What the user sees

In plain words, for example: "This model is good at pulling dates and places from messages. It often misses corrections, so Rikuri checks those with a rule instead." When Rikuri routes a job away from the user's chosen model, or refuses it, it says so and why. The user can still override, and the override is visible in the result.

## 5. Risks and limits

- **Small samples mislead.** A one-case difference is not a result. Verdicts need enough cases to state uncertainty.
- **Cost on small hardware.** Full qualification is slow on a Pi; the quick screen must be useful on its own.
- **Overfitting.** Fixed test sets get learned. Generated cases and a separate measurement set address this.
- **Generator blind spots.** Cases from templates share the templates' assumptions; the hand-written set and real-use monitoring are the counterweight.
- **Automatic scoring is not semantic proof.** Field matching against a generated key works for extraction; open-ended jobs still need human-sampled review.
- **A wrong profile.** Because models only propose and Rikuri's code validates and decides, a mistaken profile produces rejected outputs, not corrupted state. That is what makes automatic adaptation acceptable here.
- **Model output is data.** Nothing a model emits during testing can change its own profile, settings or permissions (Instruction authority, [AGENTS.md §7](../../../AGENTS.md#7-what-the-code-must-preserve)).

## 6. Questions for the owner, when this is picked up

1. Which job types come first? Extraction is the natural start because the October work already covers it.
2. Should the quick screen run automatically when a model is added, or only when the user asks?
3. How much may a full qualification cost in time and energy on the reference hardware?
4. When the user's chosen model is rated "do not use" for a job, should Rikuri route elsewhere silently with a notice, ask first, or refuse?
5. Should profiles be shareable between nodes for the same model identity and hardware class, or always measured locally?
6. What happens to the untracked October evidence: archive outside the repository, commit a summary, or both?

## 7. What this note does not do

It changes no requirement, invariant, stage or gate, and starts no experiment. Admission follows the parking-lot rule: the Master Build Sequence deferral and resequencing protocol names the stage, predecessor gates, owner and acceptance.
