# Intent and inquiry examples · 2026-12-28

## Task Contract

- **Outcome** — Show how a user can finish a simple task or choose to explore a question across sources.
- **Scope** — Routine documentation only. PRD v1.2 vision and §7.8, human-centered roadmap §6, Test Strategy §22 and this record. No implementation, experiment, new gate or change to stage order.
- **Done when** — Only the planned additions appear, section references and Markdown pass checks, and a PR is submitted. Owner review and Full gate (Ubuntu) required before merge.
- **Authority** — Owner requested the documentation PR. GitHub branch and PR, local document checks. No merge. Documentation review by owner under Engineering Standard §2.
- **Limits** — One task, two repair cycles and two review rounds at most. No paid model runs or deployments.

## Plan

Base: 832dbb80a72d77753309d1be141ae8a801cb92ec. Branch: docs/intent-and-inquiry-examples-20261228.
Home already supports natural language. ADR 0008 D1–D3 already covers proportionate help, task intent and continuity. Add examples under those owners. Check for unwanted coaching, stale permissions, unsupported completion and circular evidence. No production data, schema, policy or runtime changes. Revert the documentation change as a unit if needed.

## Verification and disposition

- Pass on the proposed additions against the base above. Git blob IDs matched for all three inputs. Checked the added local link and heading anchor, table columns, additions-only scope and `git diff --cached --check`.
- Reviewed for unsupported completion, accidental authority, disclosure through summaries and stage changes. Examples use synthetic inputs. No studies ran. No efficacy claim.
- Documentation only. Local runtime and guard checks skipped under AGENTS.md §5. Full gate (Ubuntu) and owner review pending on the associated PR. See its Commits and Checks tabs for final revision and CI evidence.
