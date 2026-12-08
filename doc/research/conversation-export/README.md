# Conversation and artifact export — design note

| Field | Value |
| --- | --- |
| Status | **Proposal / research.** A [parking-lot](../../../docs/PARKING_LOT.md) entry, not a requirement, schedule or gate |
| Date | 2026-12-08 |
| Raised by | Owner, while using Hermes and VS Code |
| Builds on | [Architecture §35 Visual and Artifact Rendering](../../Rikuri_Pi_Architecture_Spec_v1.7.md#35-visual-and-artifact-rendering); PRD DOM-003 and STUDIO-009 (portable export); PRD SEC-020 (export is its own permission) |
| Experiment | `thread-export` plugin for Hermes, on the owner's agent server (outside this repository) |

## 1. Problem

Every chat surface checked (Hermes Desktop, ChatGPT and Claude apps, VS Code chat) shows a conversation with layout, but copying it loses that layout:

1. **Plain text wins on paste.** Copying puts plain text (and, at best, cleaned-up HTML) on the clipboard. Editors and terminals keep only the text; Word and Google Docs strip most styling. Margins and widths come from the chat window's CSS and never travel with the text.
2. **Charts and diagrams are lost.** Charts, flowcharts and widgets appear in sandboxed frames: SVG, canvas, Mermaid or HTML with JavaScript, coloured by the app theme. A text selection cannot cross a frame boundary, and a canvas has no text at all. At best the source code is copied; usually nothing is.
3. **Office tools cannot take them.** Even a single chart cannot be moved into Word or PowerPoint with its look intact.

The existing vendor workarounds (copy-as-Markdown, download, export) each keep only part of the content.

## 2. Direction

**Export to files instead of copying.** Keep one portable source, and generate each target format from it:

```text
conversation (Markdown + diagram sources + widget HTML)
   ├─→ HTML  — self-contained; widgets stay live          view in any browser
   ├─→ PDF   — printed from the HTML; fixed pages          share
   ├─→ DOCX  — Word template; charts as images             edit in Word
   ├─→ PPTX  — one chart per slide, or a single chart      present
   └─→ charts/  — every diagram as SVG + PNG               insert anywhere
```

| Content | HTML | PDF | DOCX / PPTX |
| --- | --- | --- | --- |
| Text, headings, lists, tables, code, callouts, math | Styled, close to the chat | Same, paginated | Native Word structure through a template (margins, fonts, table and callout styles) |
| Mermaid flowcharts | Inline SVG | Inline SVG | PNG at 2× resolution. The SVG file is kept beside it for vector use |
| Widget or chart frames (HTML/JS) | Live, in a sandboxed `srcdoc` frame with the theme colours fixed | Printed live | Picture taken by a headless browser after the frame has drawn. SVG-only widgets also keep a vector copy |
| Images and attached files | Embedded | Embedded | Embedded, or listed and copied to `attachments/` |

Two limits follow from how desktop apps work, not from this design:

- **Copy-paste of a chart as a picture is not possible** from a plugin: the Hermes plugin interface writes only plain text to the clipboard. The answer is per-chart *export* (SVG, PNG, one-slide PPTX), not clipboard copy.
- **Office formats get charts as pictures.** Rebuilding simple bar, line and pie charts as native, editable Office charts is possible later. Flowcharts stay as SVG or PNG pictures.

## 3. Relation to Rikuri

This fills in [Architecture §35](../../Rikuri_Pi_Architecture_Spec_v1.7.md#35-visual-and-artifact-rendering) ("retain an editable source representation … export to PNG, SVG, PDF, HTML, Markdown, DOCX/ODT") for conversations and their windows. For Rikuri, these follow:

- **Source first.** The canonical object is the conversation and its artifact sources (Markdown, diagram source, widget HTML, chart data), owned by Rikuri. Rendered files are derived projections and can always be regenerated.
- **Export is a permission.** PRD SEC-020 separates reading from exporting. An export writes user data to a new file, so it needs the same scoped grant as any other export. Private-space content must be checked before an export to a shared destination.
- **Rendering is execution.** Widget frames run JavaScript. The renderer must run inside the admitted envelope: no network, no credentials, and only the export folder writable. The prototype's sandboxed `srcdoc` frame is the minimum, not the target.
- **No silent loss.** A chart that fails to render must show a visible placeholder and a reason in the output, never a quiet omission. The prototype does this.

## 4. Experiment: `thread-export` Hermes plugin

**Question it answers:** can a conversation, including colour flowcharts and live HTML/JS charts, be exported to HTML, DOCX and PDF with the layout kept, without changing the host application?

The plugin lives in `~/.hermes/plugins/thread-export/` on the agent server. It does not change Hermes itself and is opt-in.

- **Input:** Hermes' public `hermes sessions export --format jsonl` interface. It does not read the database directly, so a database schema change does not break it silently.
- **Rendering:** Pandoc 3.14 (checksum-verified binary) for HTML and DOCX; Mermaid 12.4.1 and headless Chromium (through Playwright) for diagrams, widget pictures and PDF.
- **Isolation:** the plugin's packages run in their own virtual environment as a subprocess, so they cannot clash with Hermes' packages.
- **Entry points:** an `export_thread` tool and an `/export-thread [html] [docx] [pdf] [a4]` slash command.
- **Prototype results** (2026-12-08, recorded in the [Build Record](../../../docs/build-records/2026-12-08-conversation-export-plan.md)):
  - A test conversation containing a table, a callout, code, math, nested lists, a coloured Mermaid flowchart, an SVG chart widget and a canvas (JavaScript) chart exported to all three formats in about 8 seconds.
  - On visual inspection, every item kept its layout and colours in HTML and PDF.
  - In DOCX, viewed through LibreOffice as Word was not available, the result had Letter page size with 1-inch margins, bordered tables, shaded user turns and callouts, and all three charts as images.
  - A real 9-message thread also exported cleanly.
  - Not yet tested in Microsoft Word, with a PowerPoint target, or from a Desktop menu entry.

**Planned stages.** Each stage ends with a decision to keep, simplify or drop.

1. ✅ HTML and DOCX, plus every chart saved as SVG/PNG (PDF came early in the same step).
2. PPTX (one chart per slide, or a single chart), a Desktop ⌘K "Export this thread…" command, and per-chart export buttons.
3. Carry what works into a Rikuri design proposal, admitted through the Master Build Sequence: product Stage 2 (Creative Studio resume/export, STUDIO-009) is the earliest natural home.

## 5. Open questions for later admission

- The default paper size (Letter or A4) and whether Rikuri ships its own Word/PowerPoint templates or uses the user's.
- Whether to rebuild charts as native, editable Office charts, or keep them as pictures.
- Exporting part of a conversation (selected messages or a single artifact) as well as whole threads.
- Licence review for bundled renderers before any distribution. Pandoc is GPL-2.0-or-later; running it as a separate program is the usual way to keep it separate, but this needs checking. Mermaid is MIT. Chromium comes from a separate host-provided installation.
