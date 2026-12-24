# Build Record — S01.05 Markdown and Obsidian importer

| Field | Value |
| --- | --- |
| Change | `rikuri import markdown FOLDER` reads a folder of notes, such as an Obsidian vault: every note, or none |
| Date | 2026-12-24 |
| Author / agent session | Claude Code project session "Import Markdown and Obsidian notes" |
| Branch | `claude/project-thread-d4whkj` |
| Base | `cedc910` (main at start) |
| Stage Gate | Foundation-0 Stage 01, S01.05. Nothing here closes or claims a gate |
| Related ADR / requirement | [ADR 0021](../architecture/adr/0021-import-identity-and-repeated-imports.md) (section 7 added here); Architecture §20.1, §20.3 (Pipe B), §20.3.1; F2; [the ChatGPT importer](2026-12-24-s01-04-chatgpt-importer.md) |
| Risk tier | **High-risk**: private data, untrusted input, and which of the owner's files leave a folder |
| Status | In progress |

## 1. Plan — Task Contract

1. **Outcome:** The owner can bring a whole folder of notes into Rikuri with one command, and again after editing them, with each note's history kept.
2. **Scope:** Stage Plan S01.05. High-risk.
   - `rikuri-import`: the importer `markdown/1`.
   - `rikuri-domain`: which path names a note, shared by the importer and the CLI.
   - `rikurid`: has the importer.
   - `rikuri import` takes one folder: its notes go with their paths under the folder's name, or the name given with `--vault`. It says what it did not send, and names the note that a refusal is about.
   - `rikuri-testkit`: a made-up vault with links, frontmatter and Chinese, Japanese, Korean and Arabic text, and a later copy of it.
   - Not included: parsed links and properties (nothing reads them yet; ADR 0021 §7), pictures and other files, following a note that was moved or renamed, telling an older copy of a vault from a newer one, watching a folder, writing to one (S01.08), a real vault.
3. **Done when:**
   - The importer passes the suite that every importer passes, with the made-up vault. With S01.04 this completes T01.01, T01.04 and T01.05; T01.05 has a property test for folders too.
   - A note's links, frontmatter, line ends, byte order mark and text in any script read back byte for byte.
   - Two vaults with the same paths stay apart, and the same vault is recognised from another place on the disk.
   - The CLI sends only notes: nothing hidden (`.obsidian`, `.trash`, `.git`), nothing through a symbolic link inside the folder, no other file; and it counts the links and the other files.
   - A note that is not text refuses the import, nothing is stored, and the owner is told which note it is.
   - `rikuri import markdown FOLDER` works through the real binaries.
   - Targeted tests, `scripts/quality/full-gate.sh`, no surviving mutant in a refusal, validation, recovery or integrity check on the changed lines, one independent verifier pass with no Important finding.
4. **Authority:** Stage Plan S01.05 under AGENTS.md §6, "Continuing work", after the owner merged S01.04 (PR 119). Tools: Rust toolchain in this cloud container (no live node), GitHub through the task's own PR. No new third-party package. One independent check. **The owner merges.**
5. **Limits:** One task; at most two repair cycles and two review rounds. No time or cost budget is configured. No real note enters the repository or this container.
