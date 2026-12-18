# Interactive books and stories — design note

| Field | Value |
| --- | --- |
| Status | **Design proposal for product Stage 2.** Not a requirement, schedule or gate. Five owner decisions are recorded in §2. Includes local probes, all on Chromium only (§13) |
| Date | 2026-12-17 |
| Raised by | Owner, after using an interactive HTML book prototype in a Hermes chat session |
| Builds on | [Writer IDE Spec](../../Rikuri_Pi_Writer_IDE_Spec_v0.1.md) (WIDE-008 lessons and flashcards, WIDE-010/011 references and portable package, [§7](../../Rikuri_Pi_Writer_IDE_Spec_v0.1.md#7-learning-notebook-and-flashcards), [§9](../../Rikuri_Pi_Writer_IDE_Spec_v0.1.md#9-references-portability-and-engine-selection)); [Writer architecture](../../Rikuri_Pi_Writer_Creative_Authoring_Architecture_v1.4.md); PRD STUDIO-009; [Architecture §35](../../Rikuri_Pi_Architecture_Spec_v1.7.md#35-visual-and-artifact-rendering) and [§36](../../Rikuri_Pi_Architecture_Spec_v1.7.md#36-internationalization-and-multilingual-intelligence); [ADR 0017](../../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) (text locators); [ADR 0019](../../../docs/architecture/adr/0019-proposed-sharing-policy-and-collaboration-paths.md) (export is a permission); [conversation export](../conversation-export/README.md); [DOCX exchange](../docx-collaboration-exchange/README.md); [browser and remote clients](../browser-and-remote-clients/README.md) |
| Experiment | A reader prototype built in the agent session, kept **outside this repository** on the owner's agent server (`/home/hermes/roots_book2.html`). It is a reference for behaviour, not production code |
| Build Record | [2026-12-17-interactive-book-design-note](../../../docs/build-records/2026-12-17-interactive-book-design-note.md) |

"Stage 2" here means **product Stage 2** (Creative Studio), not Foundation Stage 02.

## 1. The idea, and why now

A book or story is published as **one HTML file** that already contains its own reader: live figures, animation, highlights, notes with metadata, flashcards, lookups and an optional "ask AI". The same source also produces DOCX, PDF, EPUB and Markdown. The file can be published as is.

Why this was hard before, from one primary source: the editors of Distill, the best-known journal of interactive articles, paused it in July 2021. They wrote that the main bottleneck to more such articles was "the amount of effort it takes to produce these articles and the unusual combination of scientific and design expertise required". They had given more than 50 hours of help to early articles, and the volunteer editors were burning out ([Distill hiatus note](https://distill.pub/2021/distill-hiatus/), read 2026-12-17). The owner's hypothesis, that authoring cost was a main reason, is supported by that source. It is one source about one venue, not a survey of all attempts.

AI lowers the cost of **producing** a figure. It does not lower the cost of **knowing it is right**, and it makes a wrong figure as cheap as a right one. So this note treats verification (§9) as part of the design, not a later step.

EPUB 3.3 says content that uses scripting "SHOULD remain consumable ... without any information loss or other significant deterioration when scripting is disabled or not available" and that reading systems may render scripted content differently ([EPUB 3.3](https://www.w3.org/TR/epub-33/), read 2026-12-17). The design follows it: every interactive figure has a static fallback.

## 2. Owner decisions (2026-12-17, Hermes chat)

| # | Decision | Consequence |
| --- | --- | --- |
| 1 | **Figures are declarative only.** A figure is data (type, parameters, expressions), drawn by a fixed reader runtime. The generator never writes free-form JavaScript | A new kind of figure needs a runtime release. In return, figures can be validated and tested, and a published book contains no model-written code |
| 2 | **Notes and cards live in a separate notebook file**, not inside the book | The book never changes; a notebook can be synced, merged or handed on. See §7 |
| 3 | **AI by three modes, in this order:** off; the reader's own endpoint; through the reader's Rikuri node once Rikuri Link exists | A published file never carries a key. See §8 |
| 4 | **The HTML book is a product Stage 2 output**, beside DOCX | Same stage as the DOCX export in ADR 0019 |
| 5 | **One reader serves textbooks and stories**, including branching | See §5 |

Proposed in the same conversation, not yet decided: an **author, generator and verifier** workflow for figures, data and facts (§9). The owner asked that illustrations are always checked for accuracy as part of the writing workflow.

## 3. Shape

```text
Writer source (Work, units, paragraphs, sentences: stable IDs)         ← canonical, owned by Rikuri
  + figure specs (declarative) + claims + sources + glossary + metadata
        │
        ├── verification gate (§9) ── report ──┐
        ▼                                      ▼
  build adapters ──► book.html   one file: text + figures + runtime + manifest (no user data)
                 ──► .epub       text + static figures (no scripts)
                 ──► .docx/.pdf  text + static figures; stories as linear or numbered passages
                 ──► .md         text + figure specs as fenced blocks

reader (in a browser) ── reads ── book.html
        └── reads/writes ── notebook file (§7)  ◄── sync tool or export/import ──► other devices
        └── optional ── AI (§8): off | own endpoint | the reader's Rikuri node
```

For a Rikuri user the **node is canonical** for notes and cards (AGENTS.md §7, Architecture §7.4 and the Writer spec: UIs never write canonical state directly). The notebook file is the portable form for people without a node and the import path into one.

## 4. The book file

**Container.** One UTF-8 HTML file:

- The text is **plain semantic HTML** with `data-uid` on units, paragraphs and sentences, so it reads without JavaScript, can be searched, printed and selected.
- A JSON block (`<script type="application/json">`) holds the manifest, figure specs and claims. It is data, never executed.
- The **reader runtime** is one inline script, identical for every book of a runtime version, with its SHA-256 recorded in the manifest.

**Manifest** (candidate fields): schema and runtime version; `book_id` (stable across revisions) and `revision_id`; content hash; title, authors, language (content language is metadata, Architecture §36), licence; generator and model identifiers per AI step; the verification report summary and its hash (§9); minimum reader version.

**Stable IDs and anchors.** Units, paragraphs and sentences use the Writer IDs. A notebook anchor is `{book_id, revision_id, paragraph uid, quote, prefix, suffix}`, the text locator ADR 0017 already uses for the DOCX exchange. This replaces the prototype's global character offsets. On a newer revision the reader finds the paragraph by `uid`, then the quote; when neither matches, the note is shown as **orphaned**, never silently re-attached.

**Declarative figure.** Example, adapted from the prototype's cubic explorer:

```json
{
  "id": "fig-3-1", "type": "function-plot",
  "title": "Depressed cubic explorer",
  "alt": "Graph of t³ + p·t + q with sliders for p and q; real roots marked on the axis",
  "long_description": "…",
  "x": [-6, 6], "y": [-12, 12],
  "params": { "p": {"min": -8, "max": 8, "step": 0.1, "value": -6},
              "q": {"min": -12, "max": 12, "step": 0.1, "value": -9} },
  "curves": [ {"expr": "x^3 + p*x + q"} ],
  "marks": [ {"kind": "real-roots", "curve": 0}, {"kind": "point", "at": ["0", "q"], "label": "y-intercept"} ],
  "claims": [
    {"id": "c1", "text": "With p = -6 and q = -9, t = 3 is a root",
     "check": {"expr": "x^3 + p*x + q", "params": {"p": -6, "q": -9}, "at": 3, "equals": 0, "tol": 1e-9}}
  ],
  "provenance": {"generated_by": "…", "verified": "see report"}
}
```

**Expression language.** Numbers, declared parameters and `x`; `+ - * / ^`, parentheses; an allow-list of functions (`sqrt cbrt abs sin cos tan exp ln min max floor ceil`) and constants (`pi e`). A small hand-written parser and evaluator. **No `eval`, no `Function`, no property access.** Evaluation is total (division by zero or domain errors give "undefined", never an exception) and bounded (maximum expression size, sample count and animation duration).

**Figure vocabulary v0** (each exists in the prototype or is a small step from it; the exact fields are a design to validate with the first slice):

| Type | Covers |
| --- | --- |
| `function-plot` | curves with parameter sliders; marked roots, vertex, points |
| `plane` | points, vectors and rotation on a plane (the complex-plane figure); draggable points |
| `step-reveal` | a derivation or proof revealed step by step, text and math |
| `chart` | bar, line, scatter from an embedded data table (a table alternative is always rendered) |
| `diagram` | nodes and edges, laid out and drawn as SVG at build time |
| `animation` | keyframes over declared parameters; play, pause, step; honours reduced-motion |
| `quiz` | multiple choice or numeric answer with feedback |
| `image` | raster or SVG with alt text, licence and provenance (including AI-generated, labelled as such) |

Every figure must carry: `alt`, `long_description`, bounds on its parameters, a **static fallback** (rendered at build, §10), `claims` where it states anything checkable, and `provenance`.

**Math.** Formulas are written as TeX in the source and converted to **MathML at build time**, so the file needs no runtime math library. Probe (§13): Pandoc 3.14 converted the quadratic formula and a cube root, and Chromium rendered them. MathML is supported in current Chrome, Edge, Firefox and Safari, including their mobile versions (caniuse, read 2026-12-17). Observed flaw: the inline cube-root index renders small and cramped in Chromium, and Pandoc emitted the leading minus as an identifier. Both need a rendering check in the first slice. Alternatives are in §15.

## 5. Stories

The same reader and book file hold branching stories, as the Writer architecture lists "fixed story → interactive branch" among derived adaptations.

- A story has **passages** (tellings, in Writer terms) linked by **choices**. State is a small set of declared variables (flags, counters, text). Conditions and effects use the same bounded expression language as §4, with no scripting.
- **Build checks, all deterministic:** every choice target exists; no passage is unreachable; no dead end unless it is marked an ending; every variable used is declared; a bounded search finds at least one path to each ending; no choice is unavailable in every state.
- **Print and EPUB/DOCX:** a branching story exports either as one chosen path, or as numbered passages with cross-references (gamebook style). The export says which.
- The notebook stores reading position, choices made and named save points, never in the book.
- Reading order, event chronology and what a character knows stay separate in the source (Writer spec §5); the runtime reads only the reading-order and choice projection.

## 6. The reader runtime

**Does:** page turning (edge zones, top bar, keys; a page is one viewport, and the reader hops chapters at the ends); chapters, contents, text size and themes; selection toolbar (highlight, define, ask, research, translate, note, card); notes with title, tags, passage link and search; six-sided flashcards in decks with study mode; export and import of the notebook; print styling.

**Does not:** run any code from the book other than itself; fetch anything from a network unless the reader turns on a lookup or AI feature; persist AI conversations (WIDE-008: asking is not permission to save); run background jobs or reminders.

**Lookups** (dictionary, Wikipedia, translation) send the selected text to a third-party service. The prototype used the Free Dictionary API, Wikipedia and MyMemory. The reader must say so at first use. In the offline profile (§11) they do not exist.

## 6a. Prototype behaviour worth keeping, and its limits

The prototype showed that the interaction model works: a selection toolbar, a lookup panel, notes tied to passages, six-sided cards with simple spaced review, and page turning. Limits that the production design must fix: anchors by character offset (now §4); schedule state stored inside each card, which does not merge across devices (now §7); API key kept in browser storage (now §8).

## 7. The notebook file

A separate JSON file, `*.rikuri-notebook.json` (name provisional), per reader, not per book.

**Records** (each has `id`, `created`, `updated`, `deleted` as a tombstone, and the writing `device`):

| Record | Notes |
| --- | --- |
| `highlight` | anchor (§4), colour |
| `note` | `title`, `tags[]`, Markdown `body`, anchor, quote, `origin`: `user` or `ai-assisted` with model id and date, optional links to concepts (ADR 0017) |
| `deck`, `card` | six sides, per-deck labels, tags, source anchor; content language of each side as metadata |
| `review_event` | append-only: card, time, rating, device |
| `story_state` | position, choices, save points |

**Scheduling is derived.** Due dates and intervals are computed from the review events, not stored on the card. Two devices that reviewed the same card then merge without losing either review.

**Merge rule.** Union by `id`. For the same `id`, the later `updated` wins; a tombstone wins if it is later. Review events are unioned. Wall clocks can be wrong, so the first slice must choose between a hybrid logical clock and per-record version counters (§15, point 5). Merge must be **commutative, associative and idempotent**, so it does not matter in which order devices are combined. This is a high-risk item with property tests (§12).

**Persistence, in order of preference**

1. **Linked file (desktop Chromium).** The reader asks the user to pick the notebook file once; the File System Access API then lets it save to that file. A sync tool (Syncthing, iCloud, Dropbox) carries the file to other devices. Support is Chrome, Edge and Opera on desktop; Firefox and Safari, including iOS, do not support it (caniuse and MDN, read 2026-12-17).
2. **Browser storage as a cache.** IndexedDB, with keys namespaced by `book_id`. In Chromium all local `file://` pages **share one storage origin** (probe, §13), so un-namespaced keys collide, and any local page can read them. The reader shows "changes not yet saved to a file" and prompts to export.
3. **Export and import** of the notebook file: the path that works everywhere, including phones.

**Hygiene.** The notebook never holds an API key. Import treats the file as **untrusted data**: schema validation, size and count limits, no HTML (notes render as escaped text and restricted Markdown), no prototype keys, and a report of what was skipped. For a Rikuri user, importing becomes a governed Knowledge-Service promotion, never a direct write, and only items the user chose.

## 8. AI in the reader

| Mode | What it needs | What leaves the device |
| --- | --- | --- |
| 1 Off | nothing | nothing. Notes, cards and highlights still work |
| 2 Own endpoint | URL, model, key typed by the reader (OpenAI-compatible or Anthropic format) | the selected text, its paragraph and the question, sent straight to that endpoint |
| 3 The reader's Rikuri node | a pairing with the node over Rikuri Link (Architecture §38.1; Stage 3 at the earliest, see the parking lot) | the same, to the node. **The node enforces** budgets, Local Only and privacy class; the key never reaches the page |

**Finding: a key in browser storage is exposed on `file://`.** In the probe (§13), one local page read a key written by another. So mode 2 must not keep the key in `localStorage` by default. The prototype now keeps it in `sessionStorage`, forgotten with the tab, and stores it only on an explicit opt-in with a warning. Mode 3 removes the problem.

**AI output is data.** It renders as escaped text, cannot trigger actions, and cannot change settings, notes or cards without the reader's click (Architecture instruction authority; AGENTS.md §7). Notes and cards written with AI are marked `ai-assisted`.

Tested: requests to a local mock endpoint in both formats, and the error path. **Not tested:** any real model, the Anthropic endpoint itself, and CORS behaviour of real providers.

## 9. Verification workflow: author, generator, verifier

Owner's proposal (2026-12-17): "author prompts, agent 1 generates, agent 2 verifies". The design below adopts it, with deterministic checks first, because two language models can share a blind spot.

```text
author prompt ─► generator (text, figure specs, claims, sources)
                    │
        ┌───────────▼────────────┐
        │ 1 deterministic gate   │  no AI; blocks publishing on failure
        └───────────┬────────────┘
                    ▼
        ┌────────────────────────┐
        │ 2 verifier agent       │  separate context; tries to falsify; uses tools
        └───────────┬────────────┘
                    ▼
        verification report ─► author reviews ─► publish (or waive findings, visibly)
```

**1. Deterministic gate** (no model involved):

- Schema and expression validity; resource bounds.
- **Claims evaluated numerically**: each claim's check is run by the same evaluator the reader uses, and also by an independent reference implementation (differential check).
- Consistency between text and figure: a number in the text that names a figure parameter must equal that parameter's value (for example "p = −6" in the sentence, `value: -6` in the figure).
- Story graph checks (§5). Link and anchor checks. Alt text and long description present. Static fallback present and generated from the same spec. Licence and provenance fields present. Table alternative present for each chart.

**2. Verifier agent**, advisory, as in the repository's rule that an agent's verdict is advice, not permission:

- **Independent:** a fresh context, not shown the generator's reasoning, ideally a different model family. It receives the artifact, the sources and the claim list.
- **Adversarial:** its brief is to find errors, not to approve. It reports claim by claim: *supported, contradicted, unsupported, could not check*, with evidence and severity.
- **Uses tools**, not opinion, wherever a claim is checkable: it can run its own computation for a figure; for a factual claim (a date, an attribution) it needs a **citation record** (Writer spec WIDE-010) and judges whether the source supports the claim. "Formatting never verifies a source claim" stays true.
- **Bounded:** at most two generate-then-verify rounds per figure or chapter, then the findings go to the author. A loop that regenerates until the verifier is satisfied is refused, because it trains the generator on the verifier's blind spots.

**Report.** Stored with the book package; a summary and its hash go in the manifest. The reader can show, per figure, "N claims machine-checked; facts: author-confirmed / cited / not checked". The label says what was and was not checked. It never says "verified true".

**Honest limits.** Deterministic checks cover only what can be formalised. Two models can agree and be wrong. A verifier can be argued out of a correct objection. The human author remains the approver, and a waived finding is recorded in the report.

**Testing the checker.** Seed known errors into fixtures (a root that is not a root, a vertex in the wrong place, a story with an unreachable ending, a wrong date with a real citation, a figure parameter that disagrees with the text) and require the gate and the verifier to catch them. Report the counts caught and missed. A checker that has never been shown to fail on a seeded error is not evidence.

## 10. Outputs and their fidelity

| Output | Text | Figures | Stories | Stated limit |
| --- | --- | --- | --- | --- |
| `book.html` | full | live | live, with state | needs a modern browser; the reader is the only code |
| `.epub` | full | static images with alt text and long description; **no scripts** | linear path or numbered passages | follows the EPUB 3.3 "no loss without scripting" rule |
| `.docx` | via Pandoc template, as in the DOCX note | static images | as EPUB | round-trip losses reported, as in the DOCX note |
| `.pdf` | printed from the HTML | static images | as EPUB | fixed pages |
| `.md` | full | figure spec as a fenced block, plus the static image | passage list | readable, but cannot alone carry the whole graph (Writer spec §9) |

**Static fallbacks** are rendered at build by headless Chromium, as in the conversation-export experiment, **from the same spec**. A check compares the fallback's key values (marked roots, axis ranges) with the evaluator's, so a stale image cannot ship.

Publishing is **export**: it needs its own permission and the share preview of ADR 0019 §4. The book source may include private-space material; the preview lists what leaves.

## 11. Security, privacy, accessibility, language

**Build profiles.** A `<meta>` Content-Security-Policy is fixed at load and cannot be relaxed later. Probe (§13): in Chromium, `connect-src 'none'` blocked a `fetch` from a `file://` page that an unrestricted control allowed. So two profiles of the same book:

- **Offline:** `connect-src 'none'`, no lookups, no AI, mode 1 only. **The default for publishing.** It can be shown to make no network calls.
- **Connected:** wider `connect-src` for lookups and the reader's own endpoint, and a visible notice of what is sent.

**Trust boundaries**

| Threat | Control |
| --- | --- |
| A book file carries hostile script | No model-written code (decision 1); runtime fixed and hashed; CSP; no `eval`. A hostile file can still replace the runtime, so **signing** (an author or publisher signature over the manifest, checked by the reader or the node) is a later option (§15) |
| Hostile notebook import | §7 hygiene; schema, limits, escaping |
| Hostile or wrong AI output | Rendered as text; no actions; `ai-assisted` label |
| Lookup privacy | Selected text goes to a third party; disclosed; absent in the offline profile |
| Key theft | §8 |
| Shared storage origin on `file://` | Namespacing; the notebook is a file, not browser storage, wherever possible |

**Accessibility.** Semantic HTML; keyboard operation of every figure and of page turning; alt text, long description and a table alternative for each figure; `prefers-reduced-motion` for animation; contrast in all three themes. These are tested, not asserted (§12).

**Language.** Content language is metadata (Architecture §36). Selection and anchoring must work for CJK text, where words are not space-separated, and for right-to-left scripts. The flashcard's per-side language tag serves the "same concept in another language" use. Not tested yet.

## 12. High-risk items and the proof each needs

| # | Risk | Why it is high | Proof required before it is called done |
| --- | --- | --- | --- |
| H1 | Expression parser and evaluator | Runs on every reader's machine on author-supplied text | Fuzzing; property tests (always terminates, never throws); differential test against a reference evaluator; size and time bounds |
| H2 | Notebook merge | Silent loss of a reader's notes | Property tests for commutativity, associativity, idempotence; two-device and clock-skew scenarios; tombstone cases |
| H3 | Anchor re-linking across revisions | A note attached to the wrong sentence is worse than an orphan | Revision fixtures with edits, moves and deletions; every outcome is exact, ambiguous or orphaned; never silent |
| H4 | Verification gate and verifier | A false "checked" label | Seeded-error fixtures (§9); counts of caught and missed; labels say what was checked |
| H5 | Storage and save | Data loss on cleared storage or a lost file handle | Chromium, Firefox and Safari behaviour recorded; "unsaved" indicator proven; export prompt proven; iOS eviction behaviour **not yet known** |
| H6 | CSP profile | The "offline" claim | Per-browser test that a request is blocked; check that no feature silently depends on the network |
| H7 | API key handling | Credential exposure | Test that the key is never in the notebook, the book or `localStorage` by default |
| H8 | Static fallback fidelity | A fallback that disagrees with the live figure | Automated comparison of key values (§10) |
| H9 | Story validation | A published story with a dead end | Seeded-defect story fixtures; bounded path search |
| H10 | Browser and device matrix | Only Chromium on desktop has been exercised | Record Firefox, Safari, iOS and Android results; a "not proven" row stays until run |
| H11 | Accessibility and CJK/RTL text | Excludes readers silently | Screen-reader and keyboard walk-through; CJK and RTL selection and anchoring fixtures |
| H12 | Dependencies | Admission rules | Pandoc is already accepted as a separate program (DOCX note). Any math or Markdown library is a new dependency and goes to the owner |

## 13. What was proven and what was not

Run on 2026-12-17, Chromium on a Linux server, driven by script. The prototype and the probe files are not in the repository.

| Claim | Result |
| --- | --- |
| Two different local HTML files share `localStorage` | **Proven** in Chromium: a value set by one `file://` page was read by another (origin `file://`) |
| `connect-src 'none'` in a `<meta>` CSP blocks `fetch` from a `file://` page | **Proven** in Chromium, with a control that was allowed |
| Pandoc 3.14 MathML output renders | **Proven** in Chromium; inline cube-root index looks cramped (§4) |
| File System Access API functions exist | **Present** in this Chromium (`showOpenFilePicker`, `showDirectoryPicker`). **Not tested:** actually writing a file, permission prompts, persistence of the handle |
| Browser support of File System Access and MathML | From caniuse and MDN pages, not run on those browsers |
| Highlights persist and re-anchor after reload; note, card and study flows; page turning; selection toolbar | Passed in Chromium on a desktop-size window. A simulated phone viewport loaded and opened the toolbar and lookup panel with no script errors; its layout was **not reviewed in detail** |
| AI requests (both formats) and the error path | Passed against a **mock** server; **no real model** was called |
| Free Dictionary API, Wikipedia and MyMemory reachable from a `file://` page with CORS | **Proven** by direct fetches (status 200). The Define panel showed dictionary and Wikipedia sections end to end. The MyMemory translation fallback was **not exercised through the panel**, and its translation quality is unknown (for "vertex" to Japanese it returned the English word) |
| Firefox, Safari, iOS, Android, real touch selection, screen readers, CJK and RTL | **Not proven** |

## 14. Placement in Stage 2 (proposal, no plan changed)

For the Stage 2 owner to weigh against S2.C1–C4; nothing in the Stage Plan, PRD or Writer spec is edited by this note.

1. **Source and static book:** stable IDs, the manifest, three figure types (`function-plot`, `plane`, `step-reveal`), the expression evaluator with its H1 proofs, MathML at build, `book.html` and EPUB with static fallbacks.
2. **Notebook:** the file format, merge, linked-file persistence on Chromium, export and import (H2, H3, H5).
3. **Verification gate and verifier** (§9), with seeded-error fixtures (H4). Placed early on purpose: it is cheaper to build with the first figures than to add later.
4. **Stories** (§5, H9).
5. **Node mode** (§8 mode 3): depends on Rikuri Link and is therefore outside Stage 2 unless that moves.

**Candidate amendments for owner review (not made):** a Writer IDE Spec requirement for the interactive reader output and the notebook file, next to WIDE-008 and WIDE-011; a PRD line under STUDIO-009; a Test Strategy entry for H1 to H12; a parking-lot row for this note (added with it).

## 15. Open points for the owner

1. **Who writes the book?** Writer requirement WIDE-006 says creative agents advise and teach rather than compose the manuscript, and that business drafting is separately explicit. This note assumes figures, layout, glossary and checking can be generated, and the **author writes or approves the text**. If Rikuri should also generate whole textbooks or stories from a prompt, that is a different, explicit mode with its own rules (disclosure, provenance, approval). Which is intended?
2. **Offline and connected profiles** (§11): ship both from one source, with offline as the default for publishing. Recommended.
3. **Math:** MathML generated at build by Pandoc (no new dependency; recommended), a bundled KaTeX (a new dependency, more consistent rendering), or CSS fractions as in the prototype (no dependency, limited). Needs the rendering check in §4.
4. **Verifier independence:** is a different model family required, or enough that it is a separate context with a different brief? And is human approval required for every figure, or only for waived findings?
5. **Merge clocks:** hybrid logical clock or per-record version counters. Both need a test plan; neither is chosen.
6. **Signing:** do published books need an author signature in the first release, or is it a later hardening step? Without it, a tampered file cannot be detected by the file alone.
7. **AI-generated images:** allowed in published books with a visible provenance label, or only author-supplied images? The E7 image-model plan exists in the Stage 01 notes and has not been read against this note.
