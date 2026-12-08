# Build Record — conversation and artifact export (plan entry and experiment)

| Field | Value |
| --- | --- |
| Change | Parking-lot entry and design note for exporting conversations, with their charts and diagrams, to HTML, PDF and DOCX (PPTX later); record of the Hermes plugin experiment |
| Date | 2026-12-08 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/conversation-export-plan` |
| Base | `ed9bf14cd9004e84f513e3f200d3eaf004f5d34b` |
| Stage Gate | None. Not Foundation-0 work |
| Related ADR / requirement | Architecture §35; PRD DOM-003, STUDIO-009, SEC-020 |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** The owner's plan records how conversations and their charts can be exported with layout kept, backed by a working experiment instead of a description.
2. **Scope:** Documentation only, routine tier: `docs/PARKING_LOT.md` (one row), `doc/research/conversation-export/README.md` (new) and this record. The experiment plugin lives outside the repository in `~/.hermes/plugins/thread-export/` on the agent server. Not included: changes to the PRD, Architecture, Stage Plan or any gate; Rikuri code; dependencies in this repository.
3. **Done when:** The note and the parking-lot row exist and their links resolve. `git diff --check` is clean. The experiment's claims in the note match the outputs actually observed (§4 below). `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** Owner, 2026-12-08: "Ok, yes start step 1 and 2" (step 1 = this plan entry, step 2 = the plugin experiment). Branch, commit, push, PR, and merge under AGENTS.md §6 if the change is routine and CI is green. The experiment used network fetches only from GitHub releases (Pandoc), the npm registry (Mermaid) and PyPI (Playwright, plus pypdfium2 and Pillow for verification). A LibreOffice AppImage, used only to view DOCX files, was extracted into the disposable scratch directory and is not part of the plugin.
5. **Limits:** One task. At most two repair cycles and two review rounds. No time or cost budget configured; the work took one session.

## 2. Build

- **Parking-lot row:** a conversation and artifact export toolchain, linked to the note, with earliest fit product Stage 2.
- **Design note:** problem, target formats, how each kind of content is handled per format, the limits (plain-text-only clipboard; charts arrive in Office as pictures), the relation to Rikuri invariants (source first, export as a permission under SEC-020, rendering as execution, no silent loss), the experiment, and open questions.
- **Third-party code in the experiment, outside this repository:**

  | Component | License | How obtained |
  | --- | --- | --- |
  | Pandoc 3.14 | GPL-2.0-or-later | Release archive SHA-256 checked against the GitHub release digest `c5f4720c…f1b8` |
  | Mermaid 12.4.1 | MIT | `npm pack` from the npm registry |
  | Playwright 1.65.3 | Apache-2.0 | PyPI, in the plugin's own virtual environment; drives the existing host Chromium |

  None of these is added to Rikuri. The plugin validator's security-scan "caution" points at strings inside the minified Mermaid file, not at shell execution by the plugin.

## 3. Debug

N/A. This is not a defect fix.

## 4. Verify

- **Experiment, real entry points, Pass:**
  - Test fixture: a table, a callout, a code block, math, nested lists, a coloured Mermaid flowchart, an SVG chart widget and a canvas chart. `engine/export.py --formats html,docx,pdf` exited 0 in 7.6 s with 3 of 3 artifacts rendered and no errors.
  - Visual inspection: in HTML and PDF every item rendered with its layout and colours. The DOCX, converted to PDF through LibreOffice, showed Letter size with 1-inch margins, bordered tables with a shaded header row, shaded user turns and callouts, and all three charts embedded as images.
  - Repairs during the build: iframes were blank in full-page screenshots, traced to `loading="lazy"`; widget frames were too tall, because the height was measured against the viewport; and callouts and code blocks lost their shading in DOCX, fixed with a Lua filter and a style patch. None of these changed tests or controls.
  - Plugin `register()`, run through a test context, registered the `export_thread` tool and the `/export-thread` command. The tool exported this real 9-message session to HTML, PDF and DOCX and returned `MEDIA:` lines; the DOCX and PDF looked correct on inspection. An unknown session ID returned a typed error message.
  - `hermes plugins validate` passed.
- **Not yet proven:**
  - Live loading in the running gateway, which needs the owner to restart it.
  - Appearance in Microsoft Word.
  - PPTX output, the Desktop ⌘K command and per-chart buttons (stage 2).
- **Repository checks:** listed in the PR. Documentation-only: link and anchor check, `git diff --check`, and CI `Full gate (Ubuntu)`.

## 5. Close-out

Filled in on the PR: CI link, merge state.
