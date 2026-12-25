# Architecture roadmap reference

## Task Contract

1. Outcome — Agents can find the human-centered architecture roadmap from the repository instructions.
2. Scope — Routine documentation only. Add the reference under doc, link it from AGENTS §8 and retain this record. No change to authority, gates, sequencing or implementation.
3. Done when — The reference and all its local links resolve, the agent entry identifies its advisory role and the staged diff passes whitespace checks. CI runs the full gate.
4. Authority — Owner requested repository inclusion and agent link. Use a dedicated branch, commit, push and PR. Routine documentation review under §5.
5. Limits — One task, two repair cycles and two review rounds. No paid services or deployment.

## Evidence

Base `1587592`. See the associated PR for the head revision and Ubuntu gate result.

Local checks passed. Python resolved Markdown targets and heading fragments from the staged paths, and Git verified the historical commit. `git diff --cached --check` passed. No runtime files or guard settings changed.
