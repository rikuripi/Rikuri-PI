# Build Record — design note: one UI for desktop and browser, running from a VPS

| Field | Value |
| --- | --- |
| Change | Parking-lot row and design note `doc/research/browser-and-remote-clients/README.md` |
| Date | 2026-12-10 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/browser-and-remote-clients` |
| Stage Gate | None. Not Foundation-0 work |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** Record the owner's direction that the Workspace UI runs in both the desktop app and a browser, that a desktop app can attach to a remote node, and that a VPS can host the whole node, for review before the desktop shell is chosen and before Stage 2.
2. **Scope:** Documentation only, routine tier: one parking-lot row, the note and this record. No PRD, Architecture, ADR, sequence or gate change; the note lists the decisions (VPS as whole node, §7.4/§28 amendment) for owner review.
3. **Done when:** Links and anchors resolve, `git diff --check` is clean and `Full gate (Ubuntu)` is green.
4. **Authority:** Owner, 2026-12-10: "Yes, let's do that. Also, make sure running from a VPS would be work fine as well."

## 2. Build

Plan text checked first: Architecture §7.4, §28, §38.1, §38.5; PRD §16.1. The note records only what those sections do not say, and flags that hosting the whole node on a rented VPS goes beyond §38.5's worker role.

## 3–4. Debug, Verify

Link and anchor check and `git diff --check` run locally; CI result on the PR.
