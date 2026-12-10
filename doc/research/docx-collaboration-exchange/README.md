# Document exchange for collaboration (Word and Google Docs) — design note

| Field | Value |
| --- | --- |
| Status | **Design proposal for product Stage 2.** Not a requirement, schedule or gate. Includes one local parsing probe; Word and Google Docs behaviour is **not tested** |
| Date | 2026-12-09 |
| Raised by | Owner: first sharing path is Google Docs and Word ([ADR 0019](../../../docs/architecture/adr/0019-proposed-sharing-policy-and-collaboration-paths.md) §7 Path 1; DOCX export stays in product Stage 2) |
| Builds on | ADR 0019; [ADR 0017](../../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) (spaces, grants, span locators); [conversation export note](../conversation-export/README.md); [sharing research](../sharing-and-collaboration/README.md); PRD SEC-020, SEC-023, SEC-022; [Architecture §19.1](../../Rikuri_Pi_Architecture_Spec_v1.7.md#191-provenance-and-instruction-authority-are-separate), §20.3 |

"Stage 2" here means **product Stage 2** (Creative Studio), not Foundation Stage 02 (Trust and Money).

## 1. The flow

```text
Rikuri collection ──preview/closure──▶ export DOCX ──▶ collaborator edits
 (grants, ADR 0019)                     (Word, or open in Google Docs)
                                                         │  suggestions / tracked changes / comments
 candidate suggestions ◀── import as new source version ◀┘  (.docx back from Word or Google Docs)
 (owner accepts/rejects)
```

Collaborators need no Rikuri. Google Docs starts as DOCX exchange: the owner (or the collaborator) opens the DOCX in Google Docs and downloads a DOCX back. Live Google Docs access is a separate later connector decision (ADR 0019).

## 2. Export

- **Unit:** one Rikuri document or one collection rendered as one DOCX with a title, headings, body, tables, images, and citations as footnotes or endnotes.
- **Permission:** export is its own permission (SEC-020) and goes through the share preview (ADR 0019 §4). Derived items inherit source restrictions (SEC-023); private evidence is excluded and the preview says so.
- **Rendering:** from the portable source, as in the conversation export note. A template governs styles. Pandoc is the tool already tried in that note.
- **Contents hygiene:** the DOCX contains only the shared material. No Rikuri internal IDs of private objects, no file system paths, no author name beyond what the owner chose, no hidden text. A manifest of what was exported stays in Rikuri, not in the file.
- **Round-trip handle:** the export carries a document reference (a `doc` ID and a version number). The next section explains why one place is not enough.

## 3. Finding: the reference cannot live in hidden metadata alone

The obvious design stores the reference in the DOCX custom document properties (`docProps/custom.xml`). Two public sources say this is fragile:

- A conformance-fixture README (an open-source DOCX editor, September 2026) states that **a DOCX saved from Google Docs on the web has no `docProps/` at all**, so it cannot testify to its own origin.
- A developer question (Stack Overflow, 2026) describes the same need, an invisible unique ID that survives Google Drive export and import, as an open problem.

Both are secondary sources. I did not test Google Docs. The design therefore must not depend on hidden metadata. Layered handle, in order of preference at import:

1. **Visible reference line** in the document footer (or last line), for example `Rikuri ref: doc_01J… · v3`. Survives every editor, and the collaborator can see what it is. It is the primary handle.
2. **Custom properties** (`rikuri_doc_id`, `rikuri_version`) for Word, as a convenience when present.
3. **Fingerprint match:** at export Rikuri stores a hash for each paragraph. At import it matches a returned document to a stored export by paragraph overlap. This covers a deleted footer.
4. **Manual attach:** if nothing matches, the import screen asks the owner which document this belongs to. Never guess silently.

A mismatch between handles (footer says v3, fingerprint matches v2) is shown to the owner.

## 4. Import

Treat the returned file as an **untrusted source** (Architecture §19.1; `instruction_authority: none`). Import is Pipe B: a **new version of an imported source** with provenance, hashes and the grant it came through.

**Accepted file types:** `.docx` only. `.docm` (macros), `.doc`, and files with embedded OLE objects are refused with a clear message. External links, remote images and fields that fetch content are not followed. A zip with unusual size or nesting is refused (zip-bomb limits).

**Extraction:**

| In the file | Becomes |
| --- | --- |
| Tracked insertion and deletion (`w:ins`, `w:del`) with author and date | A **candidate suggestion** anchored to a span: replace text A with B, attributed to the author name as written in the file |
| Comment (`comments.xml`) with author and date, anchored by `commentRangeStart/End` | A **candidate comment** anchored to a span |
| Untracked edits (the collaborator forgot to track) | Found by diffing the new text against the exported version, and shown as suggestions with a note "not tracked" |
| Text, headings, tables, images | The new source version, with spans |
| Hidden text, document properties, revision metadata, comments by unknown authors | Inspected and shown to the owner; never trusted; stripped from model context unless the owner admits them |

**Anchoring:** each suggestion's span uses ADR 0017's text locator (character range with quote, prefix and suffix) against the exported version, so it survives small edits.

**Identity:** an author name in a file is a label, not an authenticated identity. It is mapped to a guest contact the owner confirms; it never becomes a Rikuri actor by itself.

**Nothing changes canonical knowledge** until the owner accepts a suggestion. Accepting a suggestion that edits a shared object is a normal owner action under ADR 0019's roles (suggester contributions are proposals).

**Google Docs behaviour:** Google documents that Word tracked changes become suggested edits on import and suggested edits can be exported as tracked changes (a 2014 Google announcement; a 2026 third-party fixture shows a Google-exported file containing a tracked insertion). Not verified by me for the current product. Comments and suggestions authored in Google Docs depend on the collaborator downloading **a .docx** copy; the owner needs to know that accepting or rejecting a suggestion *inside* Google Docs before download removes it from the file.

## 5. Local probe: can the import side be parsed? (done)

Question: can tracked changes, comments and custom properties be read from a DOCX with small, auditable tooling? I built a minimal DOCX by hand with one tracked deletion and insertion by "Alice Reviewer", one comment by "Bob Editor", and custom properties `rikuri_doc_id` and `rikuri_version`. Pandoc 3.14 (the tool already used in the export experiment) and 15 lines of Python standard library parsed it:

- `pandoc --track-changes=accept` gave the text with the insertion; `--track-changes=reject` gave the original text; `--track-changes=all` kept the deletion, insertion and the comment with author and date as markup.
- The standard-library parse read both custom properties, the revision author, date and text (`del`: `write-through`, `ins`: `write-back`), and the comment text and author.

What this proves: the structures in sections 3 and 4 are straightforward to read and a hand-built fixture works. What it does **not** prove: anything about files produced by real Word or Google Docs (producer quirks, revision IDs on every run, nested or split revisions, tracked table edits), or that custom properties survive Word's or Google's save. The probe file is not committed; the hand-built XML parts are described above and are easy to regenerate as a fixture.

## 6. Tooling options (a dependency decision for the owner)

| Need | Option | Note |
| --- | --- | --- |
| Export DOCX | Pandoc with a reference template, run as an external process | Used in the export experiment. **GPL-2.0-or-later**, so keep it a separate executable, never linked. Admit under the dependency rules |
| Export DOCX | A Rust DOCX-writing crate | Not evaluated here; license and capability need a check before choosing |
| Import parse | Own parser: a zip reader plus an XML reader, reading only `document.xml`, `comments.xml` and `docProps/custom.xml` | Small, auditable, no GPL, full control over refusal rules. Recommended for import |
| Import parse | Pandoc `--track-changes=all` | Good for a quick prototype and cross-check; not the trust boundary |

## 7. Tests (when built)

Two fixture lanes, as in the open-source editor's approach:

- **Conformance lane:** hand-built XML packages. Cases: tracked insert, delete, replace; moved text; comments with replies; tracked table edits; nested and split revisions; custom properties present and absent; macros, OLE and external links (must be refused); zip-bomb limit.
- **Producer lane:** real files saved by Word (desktop) and by Google Docs (web, "Download as .docx"), sanitized. **The agent cannot produce these.** The owner or a collaborator must save them. Without them the Google Docs claim stays "not proven".
- Round trip: export, edit with tracked changes in each producer, import → exact set of candidates; no canonical change; reference found by footer, by properties, by fingerprint; manual attach when none.
- Safety: a returned document containing instructions to the AI has no authority; hidden text is surfaced, not obeyed.
- Reporting: show what round-tripping lost (styles, fields, comment threads); never claim a lossless round trip.

## 7a. Owner decisions (2026-12-09, Hermes chat)

1. Pandoc as a separate program (not linked) is acceptable for export. Admission under the dependency rules still applies when the work starts.
2. The visible footer reference line is acceptable.
3. The owner will save sample files from Word and from Google Docs when export work starts.

## 8. Open points (answered in 7a)

1. Admit Pandoc (GPL, external process) for export, or evaluate a Rust crate first?
2. Footer reference visible to collaborators: acceptable? (Recommended; it is the only handle shown to survive Google Docs.)
3. Willing to save two sanitized sample files, one from Word and one from Google Docs, when export work starts?
