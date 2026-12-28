# Build Record — ADR 0022 §4: a page Rikuri generated is not a note

| Field | Value |
| --- | --- |
| Change | `rikuri import markdown` refuses the pages Rikuri wrote, so a forgotten note cannot live on in a copy of its page |
| Date | 2026-12-28 |
| Author / agent session | Claude Code project session "Record how notes flow through Rikuri" |
| Branch | `claude/project-thread-fnqrez` |
| Base | `32e63f7` (main) |
| Stage Gate | Foundation-0 Stage 01, S01.12 and S01.05. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0022](../architecture/adr/0022-two-one-way-markdown-flows.md) §4, accepted 2026-12-28; [ADR 0021](../architecture/adr/0021-import-identity-and-repeated-imports.md) §7 |
| Risk tier | **High-risk**: what a forget reaches, and what counts as evidence |
| Status | Ready for the owner's merge once the full gate is green on the pull request |

## 1. Plan — Task Contract

1. **Outcome:** The owner cannot by mistake import Rikuri's own pages as notes, and is told which file to move.
2. **Scope:** The Markdown importer in `rikuri-import`, its tests, one test in `rikurid`, the READMEs, ADR 0022 §4. High-risk. Not included: `source capture` and other commands that take a text by itself; pages imported before this change; finding copied words.
3. **Done when:**
   - Every kind of page, the index too, is refused with its place, also changed, copied into a vault, or with its properties reordered, quoted or with other line ends; nothing is stored.
   - A note that speaks of a page or quotes one is imported, and so is a page whose owner took the mark out.
   - Targeted tests, the full gate, no surviving mutant on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** ADR 0022 §4, accepted by the owner merging #142, under AGENTS.md §6, "Continuing work". No new package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured.

## 2. Design

- **Told by the `generator` property,** which every page has. Read as lines, not as YAML: an editor may reorder them or quote the value, and no package is needed. Any version of the generator counts.
- **In the importer, not the client,** so that every client gets the same answer.
- **`not_recognized`, the code there is,** with a reason that says what to do. A code of its own would tell a program nothing more.
- **The whole import is refused,** as for a note that is not text. Leaving the page out quietly would hide that it is there; importing the rest and saying so would be a third way for an import to end.
- Not chosen: the page's place (it says nothing about a copy); a comparison with the manifest (the importer has no access, and an edited page would pass).

## 3. Verify

Run in this cloud container, which has no live node.

- **Red first:** both new tests failed on the old importer, in a commit of their own.
- **After:** `rikuri-import` 22, `projection_service` 36, `import_service` 17, `import_contract` 21: all pass.
- **By hand,** with the built programs: the generated folder is refused, naming `projection/Index.md`; a page copied into a vault is refused, naming it; without the `generator` line it is imported. The daemon's log has the code and the place, no name.
- **Mutants** on the changed lines: 10, of which 2 did not compile and 8 were caught.
- **Independent check,** round 1, at `02db059`: **Pass**, no Important finding. It confirmed the red run and the mutants, and found no way for a page as Rikuri writes it to come in. Five nits, all corrected in the documents: spellings of the property that are missed, a rare note that is wrongly refused, `source capture` as another way in, two stale lines in ADR 0022, and this record's status. Only documents changed after that.
- **Full gate:** not run here (gitleaks and cargo-deny are not installed); CI runs it on the pull request, and it must be green before the merge.
- **Not yet proven:** what Obsidian or another editor makes of the property; the macOS run, which follows the merge.

## 4. Close Out

- **Safety:** an import that was accepted before can now be refused; nothing stored is changed, no migration, no new package. A page that was imported earlier stays until it is forgotten. To undo, revert the merge.
- **Next:** S01.09 waits for the owner's questions; then S01.16.
