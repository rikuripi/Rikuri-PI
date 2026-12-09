# Build Record — owner decision: whole Rikuri node on a VPS, with informed consent

| Field | Value |
| --- | --- |
| Change | Dated clarification in Architecture §38.5; design note and parking-lot row updated to match |
| Date | 2026-12-10 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/vps-whole-node-decision` |
| Stage Gate | None. Future design; no deployment, admission or gate change |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** Record the owner's architecture decision that a user may run the whole node on a VPS, provided they are told the provider can access their data.
2. **Scope:** Documentation text, routine tier (Engineering Standard, "Risk tiers"). Architecture §38.5 gains a dated clarification, following the section's existing September 26 clarification style; no earlier text is removed. Not included: any change to the meaning of Local Only (still requires an ADR), PRD requirements, sequence or gates.
3. **Done when:** Links and anchors resolve, `git diff --check` is clean and `Full gate (Ubuntu)` is green.
4. **Authority:** Owner, 2026-12-10: "Yes, we want to be able to run the whole system on VPS. Privacy is the user's choice so long as they are made aware of the fact that VPS may see all their private data on the server." This is an owner architecture choice, so AGENTS.md §6 permits recording it.

## 2. Build

The clarification keeps §38.5's existing invariants: Local Only stays a local no-network envelope, and trust classification, Secret handling, backup key custody and denied-flow tests still apply. It adds whole-node hosting and the disclosure-and-acknowledgement rule.

## 3–4. Debug, Verify

Link and anchor check and `git diff --check` run locally; CI result on the PR.
