# Build Record — signing and identity options; research papers; Lean; business drafting

| Field | Value |
| --- | --- |
| Change | New note `doc/research/signing-and-identity/README.md`; updates to `doc/research/interactive-book/README.md` and its parking-lot row; this record |
| Date | 2026-12-18 |
| Author / agent session | Hermes agent (Claude), owner's desktop chat session |
| Branch | `docs/signing-identity-and-papers` (worktree `/home/hermes/wt/signing-identity`) |
| Stage Gate | None. Not Foundation-0 work |
| Related ADR / requirement | PRD STUDIO-009; Writer IDE Spec WIDE-006, WIDE-008, WIDE-010, WIDE-011; follows [the owner-answers record](2026-12-18-interactive-book-owner-answers.md) |
| Status | COMPLETE when the PR merges |

## 1. Plan — Task Contract

1. **Outcome:** The owner gets a researched answer to "any standard signing key setup or protocol, and what identity design options are there", and the interactive-book note records the owner's four answers (signing and identity to be decided from the options; business drafting in Stage 2 with a spec; Lean admitted; C2PA to be evaluated) and the new kind of work, research papers.
2. **Scope:** Documentation only, **routine** tier: one new research note, edits to the interactive-book note, one parking-lot row and this record. No PRD, Architecture, Writer spec, ADR, Stage Plan or gate change; no code or dependency; no signing choice is made.
3. **Done when:** relative links and anchors resolve, `git diff --check` is clean, every probe result in the notes is real output from this session, every quoted standard is attributed to the page it came from, and `Full gate (Ubuntu)` is green on the PR.
4. **Authority:** Owner, 2026-12-18, Hermes chat: "1. Any standard signing key setup or protocol? What identity design options are there? 2. Yes, some spec. I forgot such documents as research papers ... 3. Yes, 4. Yes." Network: public documentation reads. Git: branch, commit, push and the task's own PR.
5. **Limits:** one task; at most two repair cycles; no verifier pass (documentation only, routine tier).

## 2. Build

Plan text checked first: THREAT_MODEL (signing keys are a secret class, scoped broker operations only), PRD §16.1 and Architecture §38.1 (Rikuri Link; own device identity later), Master Build Sequence (second-device identity), the S00.13 runbook (an existing Sigstore-backed attestation check), Writer spec §6.

Sources read (all 2026-12-18): Sigstore overview, signing overview and security-model pages; caniuse for Ed25519 in Web Cryptography; W3C VC Data Model 2.0 and DID Core 1.0; C2PA specification section 13 and trust-list page; CRediT (NISO) pages and the Z39.104-2022 text; ICMJE recommendations on AI use by authors; the COPE position on authorship and AI tools; the GitHub page for Lean 4 (licence). Not read, and said so in the notes: ORCID, Crossref or other registries, Mathlib's licence, hardware-key and passkey signing, and any publisher policy besides ICMJE and COPE.

Correction recorded: the first note said "nine more" owner decisions on 2026-12-18; the table lists eight (6 to 13). The count is now corrected by this change (decisions 6 to 17 are twelve).

## 3. Debug

N/A (no defect).

## 4. Verify

Two probes, results in `signing-and-identity` §6, both real output from this session: OpenSSH 10.2p1 detached signing (valid; changed byte; wrong namespace; signer missing from the allowed list; `check-novalidate`; revoked key), and Ed25519 key generation, signing and verification through the Web Cryptography API in Chromium 158 from a `file://` page. Not tried and listed as such: verifying the OpenSSH format in a browser, Sigstore offline verification, C2PA, DID and VC libraries, other browsers and phones.

Link and anchor check over the changed files and `git diff --check`, run locally; CI runs the full gate.

## 5. Close Out

Documentation updated in the same change: parking lot. Traceability and Stage Gate Record: not applicable. Scrap sweep: no temporary files in the repository; probe files and scripts remain under the agent's scratch directory outside it.
