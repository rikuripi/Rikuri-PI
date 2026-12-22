# Interactive books and stories — design note

| Field | Value |
| --- | --- |
| Status | **Design proposal for product Stage 2.** Not a requirement, schedule or gate. Owner decisions are recorded in §2 (five on 2026-12-17, twenty-three more on 2026-12-18). Includes local probes, all on Chromium only (§13) |
| Date | 2026-12-17; updated 2026-12-18 with the owner's answers to the first version's open points, and again for research papers, Lean, business drafting and signing |
| Raised by | Owner, after using an interactive HTML book prototype in a Hermes chat session |
| Builds on | [Writer IDE Spec](../../Rikuri_Pi_Writer_IDE_Spec_v0.1.md) (WIDE-008 lessons and flashcards, WIDE-010/011 references and portable package, [§7](../../Rikuri_Pi_Writer_IDE_Spec_v0.1.md#7-learning-notebook-and-flashcards), [§9](../../Rikuri_Pi_Writer_IDE_Spec_v0.1.md#9-references-portability-and-engine-selection)); [Writer architecture](../../Rikuri_Pi_Writer_Creative_Authoring_Architecture_v1.4.md); PRD STUDIO-009; [Architecture §35](../../Rikuri_Pi_Architecture_Spec_v1.7.md#35-visual-and-artifact-rendering) and [§36](../../Rikuri_Pi_Architecture_Spec_v1.7.md#36-internationalization-and-multilingual-intelligence); [ADR 0017](../../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) (text locators); [ADR 0019](../../../docs/architecture/adr/0019-proposed-sharing-policy-and-collaboration-paths.md) (export is a permission); [conversation export](../conversation-export/README.md); [DOCX exchange](../docx-collaboration-exchange/README.md); [browser and remote clients](../browser-and-remote-clients/README.md); [signing and identity options](../signing-and-identity/README.md) |
| Experiment | A reader prototype built in the agent session, kept **outside this repository** on the owner's agent server (`/home/hermes/roots_book2.html`). It is a reference for behaviour, not production code |
| Build Record | [2026-12-17-interactive-book-design-note](../../../docs/build-records/2026-12-17-interactive-book-design-note.md) |

"Stage 2" here means **product Stage 2** (Creative Studio), not Foundation Stage 02.

## 1. The idea, and why now

A book or story is published as **one HTML file** that already contains its own reader: live figures, animation, highlights, notes with metadata, flashcards, lookups and an optional "ask AI". The same source also produces DOCX, PDF, EPUB and Markdown. The file can be published as is.

Why this was hard before, from one primary source: the editors of Distill, the best-known journal of interactive articles, paused it in July 2021. They wrote that the main bottleneck to more such articles was "the amount of effort it takes to produce these articles and the unusual combination of scientific and design expertise required". They had given more than 50 hours of help to early articles, and the volunteer editors were burning out ([Distill hiatus note](https://distill.pub/2021/distill-hiatus/), read 2026-12-17). The owner's hypothesis, that authoring cost was a main reason, is supported by that source. It is one source about one venue, not a survey of all attempts.

AI lowers the cost of **producing** a figure. It does not lower the cost of **knowing it is right**, and it makes a wrong figure as cheap as a right one. So this note treats verification (§9) as part of the design, not a later step.

EPUB 3.3 says content that uses scripting "SHOULD remain consumable ... without any information loss or other significant deterioration when scripting is disabled or not available" and that reading systems may render scripted content differently ([EPUB 3.3](https://www.w3.org/TR/epub-33/), read 2026-12-17). The design follows it: every interactive figure has a static fallback.

## 2. Owner decisions (Hermes chat)

| # | Decision | Consequence |
| --- | --- | --- |
| 1 | **Figures are declarative only.** A figure is data (type, parameters, expressions), drawn by a fixed reader runtime. The generator never writes free-form JavaScript | A new kind of figure needs a runtime release. In return, figures can be validated and tested, and a published book contains no model-written code |
| 2 | **Notes and cards live in a separate notebook file**, not inside the book | The book never changes; a notebook can be synced, merged or handed on. See §7 |
| 3 | **AI by three modes, in this order:** off; the reader's own endpoint; through the reader's Rikuri node once Rikuri Link exists | A published file never carries a key. See §8 |
| 4 | **The HTML book is a product Stage 2 output**, beside DOCX | Same stage as the DOCX export in ADR 0019 |
| 5 | **One reader serves textbooks and stories**, including branching | See §5 |
| 6 | **Authorship follows the kind of work** (2026-12-18). Fiction: the writer writes and Rikuri assists. Business, advertising and PR: AI may author once it has the requirements. Non-fiction and textbooks: collaborative or AI-authored | See §2a |
| 7 | **Both build profiles**, offline and connected (2026-12-18) | See §11 |
| 8 | **Math as MathML generated at build time** (2026-12-18). The owner's reason: writing equations is the most time-consuming part of authoring. The writer confirms each equation as rendered | See §4 |
| 9 | **Verifier independence** (2026-12-18): when the writer has only one model, a separate context is enough; a different model family is used when one is available | See §9 |
| 10 | **No dependence on synchronised clocks** (2026-12-18). The owner asked whether clocks can be synced and proposed a sync ID or a content check as the fallback; the design in §7 follows that, and the owner accepted it, including conflict copies for notes | See §7 |
| 11 | **Published books are signed** (2026-12-18). For sales, a signed licence or receipt is enough for the first release; a transferable ownership token is not part of Stage 2 | See §11 |
| 12 | **AI-generated images are allowed when the idea is human, and the credit states the roles** (2026-12-18). The owner accepted the wording in §4 and asked that C2PA be evaluated when the time comes | See §4 |
| 13 | **A named approver for AI-authored and collaborative works** (2026-12-18, "I think so"). A person or organization accountable for publication, shown separately from the authorship statement | See §2a |
| 14 | **Research papers and reports are a kind of work** (2026-12-18). Original authorship is the researcher or research team, which may include AI; a paper may be partly or wholly written by AI | See §2a |
| 15 | **Lean is admitted in principle** (2026-12-18) as an optional, sandboxed, build-time dependency for formal proofs. The formal admission (pinned versions, provenance, licence, sandbox) happens when the work starts | See §9 |
| 16 | **A narrow business-drafting capability comes in Stage 2, with a spec** (2026-12-18) | See §2b |
| 18 | **Release 1 identity: a self-asserted name plus a pinned key** (2026-12-18). The title page says what was checked, for example "key pinned, identity not verified" | See [signing note §7](../signing-and-identity/README.md#7-choices-for-the-owner) |
| 19 | **A public transparency-log entry is opt-in only** (2026-12-18) | Signing note §3, option B |
| 20 | **OpenSSH-format detached signatures first** (2026-12-18). PGP is not the first choice and may be added later if asked; the Web Cryptography route for in-page checks is also later | Signing note §2 |
| 21 | **The author holds a backup key**, kept off the node when a node is used (2026-12-18) | Signing note §5 |
| 22 | **Timestamps are a stated limit in release 1** (2026-12-18). Added later for research papers and sold licences. A Rikuri node is optional, not required: a local key file works without one | Signing note §5 |
| 23 | **Signature algorithm: Ed25519, using the OpenSSH tool already on the machine** (2026-12-18). No new library; the reader page shows "signed by X, not verified here". In-page checking and countersigning come later | Signing note §7 |
| 24 | **Key distribution: pin on first use** (2026-12-18). The fingerprint is printed on the title page and on the author's own page. A replaced key is announced by the old key. One revocation file at a fixed address, checked by the node or verifier when online. Publisher key lists and account or domain anchoring come later | Signing note §5, §7 |
| 25 | **The eight business-drafting points in §2b are accepted as written** (2026-12-18). They remain a candidate for a Writer spec amendment, which needs its own approval | See §2b |
| 26 | **Lean statement review: the approver, helped by the verifier agent,** with a checklist that restates the formal statement in plain words and compares it with the prose (2026-12-18). A named second reviewer comes later for works that are sold or go to research venues | See §9 |
| 27 | **Research export, first form: a manuscript in DOCX and PDF with an AI-use disclosure statement in the ICMJE style** (2026-12-18). Humans are authors; AI is a contributor with CRediT roles. Journal templates are added when the owner names a venue | See §2a |
| 28 | **C2PA is evaluated no earlier than the first release that ships AI-generated images** (2026-12-18). Until then the role-based credit text carries provenance | See §4 |
| 17 | **C2PA is to be evaluated** for image credentials (2026-12-18). Not yet scheduled | See §4 |

The owner also asked (2026-12-17) that illustrations are always checked for accuracy as part of the writing workflow, and proposed an **author, generator and verifier** arrangement. §9 designs it.

### 2a. Who writes: authorship modes

The Writer IDE Spec [§6](../../Rikuri_Pi_Writer_IDE_Spec_v0.1.md#6-agent-roles-and-contextual-questions) already defines a creative mode (agents advise and teach, and have no manuscript-composition tool) and a business mode (drafting with declared AI use, review and publication authority). Decision 6 maps onto them and adds a third case that §6 does not cover.

| Kind of work | Modes allowed | What Rikuri does |
| --- | --- | --- |
| Fiction, poetry, memoir, personal essays | **Author-led only** | The writer writes. Rikuri advises, teaches, checks continuity and facts when asked, and may produce figures, layout, glossary and flashcards on request. It does not compose manuscript text |
| Business, advertising, PR, internal documents | Author-led, collaborative or **AI-authored** | Once Rikuri holds the requirements (brief, audience, voice, facts, constraints, approval authority), it may draft. Use is declared, and a person approves before publishing |
| Non-fiction, textbooks, manuals | **Collaborative** or **AI-authored** | As above, with the verification gate (§9) mandatory |
| Research papers and reports (decision 14) | Author-led, collaborative or **AI-authored** | As above. The contributor record lists each human and each AI tool with roles; citations and data claims go through the gate (§9) |

- The **author picks the mode for each work**; Rikuri does not guess it. A change of mode is versioned and visible, and earlier authorship records stay (as §6 already says for a purpose change).
- The mode and the roles are recorded in the manifest's `authorship` statement (§4) and shown on the title page. The statement is built from the recorded workflow, for example which tools were allowed to write text, and is not typed by hand. The Writer spec is clear that provenance is not an AI detector: pasted text from elsewhere cannot be detected, so the statement says what the workflow did, not what is true of every word.
- **Two separate lines on the title page** (decision 13). *Authorship* says what the AI did, for example "AI-authored, [model], collaborative edit by A. Writer". *Approved for publication by* names the **person or organization accountable**, for example a named individual, or an organization with the signing person. The AI is credited by model and tool in the first line and cannot be the approver, because it cannot be held accountable. In author-led work the author is the approver. The approver's signing key signs the book (§11).
- For AI-authored or collaborative works, a published book also needs a verification report with no unwaived *contradicted* or *unsupported* factual claim.
- **Gap in the plan:** §6 does not yet name informational works (non-fiction, textbooks, research papers) as a case, and says marketing is a later pack. Both are candidate amendments (§14).

**Research papers (decision 14).** The authors are the researcher or the research team. A team may include AI, and AI may write part of a paper or all of it. Three points follow.

- **Authors and contributors are two lists.** Rikuri records every contributor with roles from **CRediT**, the Contributor Roles Taxonomy: 14 roles, an ANSI/NISO standard (Z39.104-2022), including "Writing – original draft", "Writing – review & editing", "Formal analysis", "Software", "Validation" and "Visualization". The standard says its roles define *contributorship*, not authorship ([CRediT](https://credit.niso.org/), read 2026-12-18). Each AI contributor is recorded with the model, version and roles.
- **Venues may not accept AI as an author.** ICMJE says chatbots and other AI-assisted tools should not be listed as authors, because they cannot be responsible for the accuracy, integrity and originality of the work, and requires disclosure of how they were used ([ICMJE, AI use by authors](https://www.icmje.org/recommendations/browse/artificial-intelligence/ai-use-by-authors.html), read 2026-12-18). COPE's position is the same: AI tools cannot be listed as an author, because they cannot take responsibility and, as non-legal entities, cannot assert conflicts of interest or manage copyright and licence agreements ([COPE](https://publicationethics.org/guidance/cope-position/authorship-and-ai-tools), read 2026-12-18). So in Rikuri's own format an AI tool is credited as a contributor with its roles. A **submission export** produces the venue's form: the humans as authors, and the AI use described in the methods or acknowledgements. Only these two bodies were read; other venues differ.
- **Checks specific to research** (added to the gate in §9). Every cited reference resolves in a registry and matches its stated title and authors, which catches invented citations. Results claimed in the text link to the data or code in the package, and where data is included the stated numbers are recomputed. ICMJE also says that referencing AI-generated material as a primary source is not acceptable. The approver of a paper (decision 13) is the corresponding or accountable author.

### 2b. Narrow business drafting (candidate spec, decision 16)

Writer spec §6 already allows a business mode that "may draft deliverables with declared AI use, review and publication authority" and says marketing is a later pack. Decision 16 brings a **narrow** form into Stage 2: written business documents and copy (reports, proposals, product text, press releases, advertising copy) drafted by AI from requirements. Campaign planning, posting to channels, testing and ad spend stay in the later marketing pack. Candidate points for the owner to review; they are not requirement IDs:

1. **Requirements first.** A versioned brief holds purpose, audience, voice or brand, key messages, the facts and sources that may be used, constraints (length, channel, language) and who approves. The AI drafts only from it.
2. **Fact discipline.** A statement of fact in a draft must come from the brief or a supplied source, or be marked "needs a source". No invented statistics, quotations or testimonials. The claim list goes through the verification gate (§9).
3. **Declared AI use** on every deliverable, in the authorship statement (§2a).
4. **Review and publication authority.** A named approver; nothing is exported as final without the recorded approval.
5. **Claims that need substantiation** (health, comparative, "best", price, guarantees) are flagged for human review. Advertising rules differ by country and channel; the capability flags and does not give legal conclusions.
6. **Voice from consented samples only.** A voice or brand profile comes from samples the user supplies. No hidden inference of traits (compare Writer spec §7).
7. **Export only.** The first release produces files. It does not post, send or spend.
8. **Acceptance fixtures:** a number not present in the brief is flagged; an unsupported superlative is flagged; publishing without approval is refused; the authorship statement matches the recorded workflow.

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

**Manifest** (candidate fields): schema and runtime version; `book_id` (stable across revisions) and `revision_id`; content hash; title, authors, language (content language is metadata, Architecture §36), licence; generator and model identifiers per AI step; the **authorship statement** and the approver (§2a); the verification report summary and its hash (§9); the **signature** (§11); minimum reader version.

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
| `image` | raster or SVG with alt text, licence and provenance (idea, generation and approval roles, below) |

Every figure must carry: `alt`, `long_description`, bounds on its parameters, a **static fallback** (rendered at build, §10), `claims` where it states anything checkable, and `provenance`.

**Image provenance (decision 12).** When the idea is a person's and the picture is AI-generated, the credit states the roles. "AI-generated" alone hides the human idea; "created by" alone overclaims. Each image record carries:

- `idea`: who conceived it, with the brief or prompt kept in the package (showing it is optional);
- `generation`: tool, model and version, date, and whether the image is wholly generated, generated then edited by a person, or a person's work retouched by AI;
- `review`: who approved it for publication;
- `rights`: licence, and any terms of the model provider.

The reader sees a one-line credit, for example *Idea: A. Writer. Generated with [model], 2026-12-18. Approved by the author.* The manifest holds the full record. Who holds copyright in an AI-generated image is unsettled and differs by country, so the note records facts and draws no legal conclusion (compare Writer spec §8, which asks for explicit terms, not automatic legal conclusions). **Decision 17: evaluate Content Credentials (C2PA)**, an existing standard for signed provenance on images, when the time comes. Not scheduled. One early finding: a conforming C2PA signer must hold an X.509 certificate that traces to the C2PA trust list ([signing note, option C](../signing-and-identity/README.md#3-options-for-key-setup-and-trust)), so adopting it costs more than a plain key.

**Math.** Formulas are stored as TeX and converted to **MathML at build time**, so the file needs no runtime math library. **Decided (decision 8).** The writer should never have to learn TeX. Design: the writer types a formula the way they would write it ("x = (-b ± sqrt(b^2 - 4ac)) / 2a"), or describes it in words; formulas in the §4 expression syntax are converted by Rikuri's own parser, and other formulas (integrals, matrices, descriptions in words) by the assistant. Rikuri **shows the rendered equation for the writer to confirm**, because plain text can be ambiguous ("1/2x"). TeX is the stored form, and Pandoc converts it to MathML. Equations are also **claims**: when an equation states a result, the gate substitutes sample values and compares the outcome with the stated one (§9). A long proof can go one tier higher (§9, tier 3). This conversion is a design, not something tried yet. Probe (§13): Pandoc 3.14 converted the quadratic formula and a cube root, and Chromium rendered them. MathML is supported in current Chrome, Edge, Firefox and Safari, including their mobile versions (caniuse, read 2026-12-17). Observed flaw: the inline cube-root index renders small and cramped in Chromium, and Pandoc emitted the leading minus as an identifier. Both need a rendering check in the first slice. Alternatives are in §15.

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

**Merge rule (decision 10: no dependence on synchronised clocks).** A web page can read its device's clock but cannot set it or check it, and two devices may disagree by minutes or days. So the merge does not use clock time to decide who is right.

- Every record carries a **revision ID**: the writing device, a per-device counter and a hash of the content, plus the revision IDs it replaces (its **parents**), as git does for commits. Two revisions with the same content hash are the same revision.
- The notebook has a **sync ID** and a record of the highest counter seen from each device (a version vector). A merge therefore knows what each side has already seen.
- Merge by `id`. If one revision descends from the other, the descendant wins. If neither does (both devices changed it without seeing the other), they are **concurrent**. For highlights, card content and tags a fixed rule picks one (higher hybrid-logical timestamp, then device ID). For **notes, the other version is kept as a visible conflict copy** and the reader is told. Nothing is dropped silently.
- A delete is a revision too. A delete that did not see a later edit does not remove the edit; the note comes back marked as a conflict.
- Timestamps are kept for display and for ordering on one device, as a **hybrid logical clock**: it never runs backwards and always moves ahead of anything it has seen. Across devices it orders events only approximately, which is why it is never the authority.
- Review events are append-only and are unioned.

Merge must be **commutative, associative and idempotent**, so it does not matter in which order or how often devices are combined. Shifting one device's clock by a year must not change the result. Both are high-risk proofs (§12, H2).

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

In **author-led** works the generator produces figures, layout, glossary and flashcards only, never manuscript text (§2a). The verifier can still check facts in the author's text when asked.

**1. Deterministic gate** (no model involved):

- Schema and expression validity; resource bounds.
- **Claims evaluated numerically**: each claim's check is run by the same evaluator the reader uses, and also by an independent reference implementation (differential check).
- Consistency between text and figure: a number in the text that names a figure parameter must equal that parameter's value (for example "p = −6" in the sentence, `value: -6` in the figure).
- Story graph checks (§5). Link and anchor checks. Alt text and long description present. Static fallback present and generated from the same spec. Licence and provenance fields present. Table alternative present for each chart. For research works, every cited reference resolves and matches its stated title and authors.

**2. Verifier agent**, advisory, as in the repository's rule that an agent's verdict is advice, not permission:

- **Independent** (decision 9): a fresh context, not shown the generator's reasoning, with a different brief. When the writer has only one model, that separate context is the required minimum. When a different model family is available, use it, because two instances of the same model are more likely to share a blind spot. It receives the artifact, the sources and the claim list.
- **Adversarial:** its brief is to find errors, not to approve. It reports claim by claim: *supported, contradicted, unsupported, could not check*, with evidence and severity.
- **Uses tools**, not opinion, wherever a claim is checkable: it can run its own computation for a figure; for a factual claim (a date, an attribution) it needs a **citation record** (Writer spec WIDE-010) and judges whether the source supports the claim. "Formatting never verifies a source claim" stays true.
- **Bounded:** at most two generate-then-verify rounds per figure or chapter, then the findings go to the author. A loop that regenerates until the verifier is satisfied is refused, because it trains the generator on the verifier's blind spots.

**3. Formal proof (optional tier, for the theorems a book depends on).** A complex proof can be checked by a proof assistant such as Lean, which verifies every step mechanically. This is much stronger than the numeric checks above, and an AI verifier cannot match it.

- **What exists:** Mathlib, Lean's math library, contains one direction of the Abel–Ruffini theorem and a proof that the quintic x⁵ − 4x + 2 has a root not solvable by radicals ([Mathlib documentation](https://leanprover-community.github.io/mathlib4_docs/Archive/Wiedijk100Theorems/AbelRuffini.html), read 2026-12-18). That is the subject of chapter 5 of the prototype book. Whether Mathlib covers a given theorem must be checked case by case; it is not assumed.
- **How it would work:** a `proof` claim in the manifest points to a Lean file, the exact Lean statement and a hash of both. The build (never the reader) runs Lean in a sandbox with no network and records the Lean and Mathlib versions. The book then says "formally checked in Lean (versions); statement reviewed by [name]".
- **The limit that matters:** Lean proves exactly the statement it was given. It cannot tell whether that statement says what the prose claims. A person, helped by the verifier agent, must check that the formal statement matches the text. AI can help write the Lean, but formalising costs real effort, so this tier is for the few results that carry a book, not for every sentence. It covers mathematics only.
- **Dependency (decision 15):** Lean 4 is licensed Apache-2.0 (its repository page). Mathlib's licence was **not checked** here. Lean and Mathlib are a large dependency and an execution environment, so the formal admission (pinned versions, provenance, licence, a sandbox with no network) is done when the work starts, under the dependency rules.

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

Both profiles are built from the same source (decision 7).

**Trust boundaries**

| Threat | Control |
| --- | --- |
| A book file carries hostile script | No model-written code (decision 1); runtime fixed and hashed; CSP; no `eval`. A hostile file can still replace the runtime, so books are **signed** (decision 11, below) |
| Hostile notebook import | §7 hygiene; schema, limits, escaping |
| Hostile or wrong AI output | Rendered as text; no actions; `ai-assisted` label |
| Lookup privacy | Selected text goes to a third party; disclosed; absent in the offline profile |
| Key theft | §8 |
| Shared storage origin on `file://` | Namespacing; the notebook is a file, not browser storage, wherever possible |

**Signing (decision 11).**

- **What it is:** a digital signature over the manifest, which holds the content and runtime hashes, the authorship statement, the approver and the licence. It proves **who published the book and that it is unaltered**. It is not an NFT. An NFT is a blockchain record of ownership that can be transferred; a signature records origin and integrity and needs no blockchain.
- **A file cannot vouch for itself.** Someone who edits a book can replace its signature and the code that checks it. Real assurance comes from a check made by something else: the Rikuri node or app, or a small separate verifier the reader gets independently, against a key the reader already trusts (pinned on first use, listed by the publisher, or issued through a Rikuri identity system that does not yet exist). A check inside the file can only say "signed by X, not verified here".
- **If a book is sold:** the practical stand-in for ownership is a **signed licence or receipt** that the publisher issues to the buyer (who bought which revision, under which terms). It can be checked without a blockchain, and it is enough for the first release. A transferable ownership token is a separate product and legal decision, outside Stage 2. Signing does not stop copying, and no copy protection is designed here.
- **Key handling** is high-risk (§12, H13): the private key is never in the book, the notebook or browser storage; rotation, revocation and loss need a plan. The algorithm and any library are a dependency decision for the owner.
- **Options, lifecycle and probes** are in the [signing and identity note](../signing-and-identity/README.md). In short: the standard routes are plain pinned keys (OpenSSH or minisign style), Sigstore keyless signing, X.509 certificates (what C2PA requires), and W3C identifiers with verifiable credentials. In this session OpenSSH detached signatures and Ed25519 in the browser's Web Cryptography API both worked as described (tamper, wrong-namespace and revoked-key cases failed as they should). Which route to use is open (§15).

**Accessibility.** Semantic HTML; keyboard operation of every figure and of page turning; alt text, long description and a table alternative for each figure; `prefers-reduced-motion` for animation; contrast in all three themes. These are tested, not asserted (§12).

**Language.** Content language is metadata (Architecture §36). Selection and anchoring must work for CJK text, where words are not space-separated, and for right-to-left scripts. The flashcard's per-side language tag serves the "same concept in another language" use. Not tested yet.

## 12. High-risk items and the proof each needs

| # | Risk | Why it is high | Proof required before it is called done |
| --- | --- | --- | --- |
| H1 | Expression parser and evaluator | Runs on every reader's machine on author-supplied text | Fuzzing; property tests (always terminates, never throws); differential test against a reference evaluator; size and time bounds |
| H2 | Notebook merge | Silent loss of a reader's notes | Property tests for commutativity, associativity, idempotence; two-device scenarios; concurrent edits produce a visible conflict copy; one device's clock shifted by a year gives the same result; delete-versus-edit cases |
| H3 | Anchor re-linking across revisions | A note attached to the wrong sentence is worse than an orphan | Revision fixtures with edits, moves and deletions; every outcome is exact, ambiguous or orphaned; never silent |
| H4 | Verification gate and verifier | A false "checked" label | Seeded-error fixtures (§9); counts of caught and missed; labels say what was checked |
| H5 | Storage and save | Data loss on cleared storage or a lost file handle | Chromium, Firefox and Safari behaviour recorded; "unsaved" indicator proven; export prompt proven; iOS eviction behaviour **not yet known** |
| H6 | CSP profile | The "offline" claim | Per-browser test that a request is blocked; check that no feature silently depends on the network |
| H7 | API key handling | Credential exposure | Test that the key is never in the notebook, the book or `localStorage` by default |
| H8 | Static fallback fidelity | A fallback that disagrees with the live figure | Automated comparison of key values (§10) |
| H9 | Story validation | A published story with a dead end | Seeded-defect story fixtures; bounded path search |
| H10 | Browser and device matrix | Only Chromium on desktop has been exercised | Record Firefox, Safari, iOS and Android results; a "not proven" row stays until run |
| H11 | Accessibility and CJK/RTL text | Excludes readers silently | Screen-reader and keyboard walk-through; CJK and RTL selection and anchoring fixtures |
| H13 | Signing and key handling | A forged or unverifiable "signed" book, or a lost key | Tamper test (any changed byte fails); wrong-key test; the in-file check never claims more than "not verified here"; key storage, rotation and revocation proven in a fixture; options and first probes in the [signing note](../signing-and-identity/README.md) |
| H14 | Authorship statement and approver | A label that overstates what the workflow did, or a book with no accountable person | The statement is generated from recorded workflow events; a creative-mode work cannot be labelled with AI-composed text; a mode change is visible; publishing an AI-authored or collaborative work without an approver is refused |
| H15 | Formal-proof tier (Lean) | A "formally checked" label on a statement that does not match the prose; running third-party code | A fixture where the Lean statement differs from the text must be flagged by the statement review; sandbox with no network proven; Lean and Mathlib versions recorded and pinned |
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

**Candidate amendments for owner review.** The Writer IDE Spec, Master Build Sequence and three count references are drafted in a pull request awaiting the owner's merge (see the Build Record `2026-12-18-writer-spec-amendment.md`); the PRD STUDIO-009 line and a Test Strategy entry for H1 to H15 are not drafted. The list below is the original set: a Writer IDE Spec requirement for the interactive reader output and the notebook file, next to WIDE-008 and WIDE-011; an amendment to WIDE-006 and Spec §6 that names **informational works** (non-fiction, textbooks, research papers) as a case with collaborative and AI-authored modes, that requires a named approver for them, that records contributors with CRediT-style roles, and that admits the narrow business drafting of §2b in Stage 2 while keeping marketing campaigns for the later pack; a PRD line under STUDIO-009; a Test Strategy entry for H1 to H15; a parking-lot row for this note (added with it).

## 15. Open points for the owner

**Answered on 2026-12-18** (see §2): who writes (decision 6), both build profiles (7), math as MathML with the writer confirming each equation (8), verifier independence (9), merge without synchronised clocks, including conflict copies (10), signing, with a signed licence or receipt for sales (11), image credit wording (12), a named approver (13), research papers as a kind of work (14), Lean admitted in principle (15), a narrow business-drafting capability in Stage 2 (16), C2PA to be evaluated (17), release-1 signing choices (18 to 22), and the open items of the previous version (23 to 28).

**Still open**

No owner decision is waiting. Remaining work is **proof**, not choice: every item marked as untested (other browsers, a real AI model, writing the notebook file to disk, verifying OpenSSH-format signatures in a page, Sigstore offline, a real Lean run, MathML conversion of typed formulas) must be proven when its slice is built (§12). The business-drafting points (§2b) and the WIDE-006 and Spec §6 changes (§14) become requirements only after the owner approves a spec amendment.
