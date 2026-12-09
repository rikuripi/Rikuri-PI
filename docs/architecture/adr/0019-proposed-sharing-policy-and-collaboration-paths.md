# ADR-0019: Sharing policy and collaboration paths

Status: Accepted by the owner on 2026-12-09 (Hermes chat: roles and switches accepted; collection, preview and derived-grants model accepted; Google Docs starts as DOCX exchange; DOCX export stays in Stage 2). Drafted the same day from the owner's earlier answers and the [sharing research note](../../../doc/research/sharing-and-collaboration/README.md). Nothing here is built; Foundation-0 has only the inert grant object ([ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md) §6).
Date: 2026-12-09
Owners: Henry Chen (product owner, accepts); Stage 6 implementer (policy engine); Stage 2 owner (document export path)
Related requirements/tests: PRD KNOW-013, COLLAB-001–006, SEC-020, SEC-023, §21; Architecture §38.6; [ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md), [ADR 0018](0018-proposed-retrieval-index-boundary-and-backend-experiment.md) rule 9; [conversation export note](../../../doc/research/conversation-export/README.md)

## Context / problem

[ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md) gives every knowledge object a space and defines a grant: who may use which items, for what, until when. It deliberately leaves the policy open: how a person decides what to share, with what defaults, through which route. The owner's answers so far:

- Sharing must be easy, with capabilities and boundaries set by the user and sensible defaults.
- The default trust profile is **Selective**: nothing is shared until the owner chooses.
- A collaborator's agent holds its **own, narrower grant**.
- First collaborators use **Google Docs and Word**, then **Git**. People who do not run Rikuri are in scope.
- Several independently run nodes are a Stage 6 goal.

The research found the same patterns across GitHub, Google Docs, Notion, Slack Connect, Obsidian, Syncthing and Matrix: private by default, share a named container, a short list of role presets, contributions arrive as proposals, newcomers' access to history is its own choice, and revocation never recalls copies.

## Decision drivers

- A person must be able to share in a few clicks and see exactly what leaves.
- Defaults protect the sharer. Wider sharing is a deliberate step.
- Works for people who run no Rikuri node, through tools they already use.
- Grants only narrow when delegated; an agent never holds more than its person.
- Consistent with SEC-020 (read does not imply export or share) and SEC-023 (restrictions follow derived data).
- No new dependency, protocol or service in Foundation-0.

## Options considered

1. **Per-object permission editing** (grant each claim, source and note by hand): precise, unusable beyond a few items. Kept as an advanced layer only.
2. **Whole-space sharing** (the Obsidian Sync model): simple, and the research shows it is the failure mode; people end up with several vaults to hide material.
3. **Share a named collection, derive the grants** (chosen): the user shares a project or topic; Rikuri computes the exact object-level grants, shows a preview, and the user can add exceptions.
4. **Role language or policy DSL for users**: powerful, but the surveyed tools keep it to enterprise tiers. Rejected for the default experience.

## Decision

### 1. Shareable unit: the collection

A **collection** is a named set of objects in one space (a project, a topic, a concept with chosen related items, or a document). The user shares a collection with a person, an agent, a group or a project space. Rikuri expands it to object-level grants ([ADR 0017](0017-proposed-concept-layer-and-knowledge-spaces.md) §6). The user may exclude single items. Collections are a convenience over grants; the grant remains the enforced record.

### 2. Trust profiles (per collaborator)

| Profile | Meaning | Default for |
|---|---|---|
| **Selective** | Nothing is shared until the owner picks it | Everyone, including new collaborators |
| **Open** | New items added to a shared collection are shared automatically unless marked private | Only when the owner turns it on for that person and collection |
| **Closed** | Every item needs explicit approval at each share | When the owner turns it on |

A profile is a default for how a share is proposed and how later additions behave. It never bypasses the preview (section 4) and never shares an item whose privacy class forbids it. Profile changes are recorded in the ledger.

### 3. Roles on a collection

| Role | May |
|---|---|
| **Viewer** | Read shared items and their citations |
| **Suggester** | Viewer plus propose changes, comments and new claims; the owner accepts or rejects. Proposed changes never alter the owner's canonical objects directly |
| **Editor** | Write into a shared project space under the owner's rules |
| **Admin** | Editor plus manage who has access |

Guests (people outside the owner's organization or without a node) default to Viewer. Separate switches, not implied by role: **see earlier history**, **re-share**, **export or download**. All three default to off. This follows SEC-020 and the history rule in Architecture §38.6.

### 4. Preview before anything leaves

Every share shows: who will see it, what is included, what is excluded, and what depends on excluded material. The closure computation (AI-assisted, deterministic where it can be) lists:

- claims whose supporting evidence is private ("recipient will see this claim without its sources");
- concepts whose related claims are not shared;
- derived items (summaries, thumbnails, titles) that inherit a restricted source's class, and are excluded unless it is declassified with a recorded basis (SEC-023).

The user then confirms, edits or cancels. A share never extends beyond what the preview showed. Nothing is shared silently as a side effect of an agent action: agent-initiated shares are proposals the user confirms.

### 5. Agent grants

- An agent receives its own grant, **never wider than the person it acts for and usually narrower**: task-scoped, with an expiry and a purpose.
- A grant may be delegated only to a narrower one; it can never be widened by the holder.
- An agent's output into a shared space is a Suggester contribution unless the owner grants more.
- Revoking the person revokes their agents' grants in the same step; revoking an agent leaves the person's access intact.
- This applies equally to the owner's own agents when they act on a shared space.

### 6. Revocation

Revoking ends future access, cancels pending deliveries and, for a Rikuri peer, asks it to delete its snapshot. The interface says plainly: "This stops future access. It cannot take back what they already received." Exported files and copies on tools outside Rikuri are out of reach and are listed in the share's record.

### 7. Collaboration paths

All paths use the same grants, preview and ledger. Paths differ only in how content travels. Order set by the owner.

**Path 1: Google Docs and Word (first).** Rikuri exports a collection or document to **DOCX** (and a link-less file the user sends; a Google Docs copy is made by opening the DOCX in Google Docs, or later through a connector). Export is a permission (SEC-020) and uses the preview. The export carries a stable Rikuri ID and version in document properties so the return trip can be matched. Return: the user re-imports the edited file or document as a **new version of an imported source** (Pipe B, Architecture §20.3). Tracked changes and comments become **candidate suggestions** attributed to their authors, not canonical edits; the owner accepts or rejects them. Rikuri does not sync Google Docs live or hold a Google account in Foundation-0. Live Google Docs connector access is a later connector decision with its own egress and credential admission (SEC-022). Collaborators need no Rikuri.

**Path 2: Git (second).** Rikuri publishes a chosen subset of its Markdown projection to a Git repository the owner names, using Git's own roles and the pull-request flow. A collaborator's pull request or branch is imported as a **snapshot with proposed changes**, again as candidates. Collaborators need no Rikuri. Pushing needs a brokered credential (SEC-022) and a destination admission; the preview additionally warns that Git history is public to everyone with read access and cannot be unshared.

**Path 3: node to node (Stage 6, later).** Between Rikuri nodes, using grants directly and sending read-only snapshots with provenance (ADR 0017 §6; embeddings never shared, ADR 0018 rule 9). Needs the transport and identity work in Architecture §38.

**Chat tools** (Slack, Teams, Matrix) come through the Connector Gateway as delivery of a link or file, not as a core sharing protocol.

### 8. What Foundation-0 contains

Only what ADR 0017 already lists: the inert `grant` object. This ADR adds no code scope. Stage 2 owns the DOCX export of the first path (the owner's creative and document work already schedules export; see the conversation export note). Stage 6 owns the policy engine, roles and node-to-node sharing.

## Consequences

- People who do not run Rikuri can take part from day one of the first path.
- Selective as the default makes sharing a deliberate act every time, at the cost of more initial clicks; Open profiles reduce that for trusted collaborators.
- Export outside Rikuri cannot be recalled; the interface is honest about it.
- Contribution as proposal adds a review step but keeps canonical knowledge under the owner's control.
- Tracked-change and comment import depends on the fidelity of the DOCX and Google Docs formats. Round-trip loss is expected and must be shown, not hidden.

## Security / privacy impact

This is the user-facing side of the private-data boundary, so it is high-risk when built. Risks and controls: oversharing through a collection (preview, closure check, exclusions); an agent sharing on its own (proposals only); prompt injection through returned documents (imported content has `instruction_authority: none`, Architecture §19.1); derived content leaking restricted material (SEC-023); credentials for Git or Google (brokered, SEC-022); an exported file or Git history escaping revocation (stated, recorded). Hidden text in returned DOCX files (comments, metadata, tracked deletions) is treated as untrusted content and inspected before import.

## Data / migration impact

None now. A collection is a new object kind, added when Stage 6 builds the engine; `grant` already exists.

## Rollback or reversal path

Revert this ADR with a reviewed PR. Stage 2 and Stage 6 implementations are separate, reversible changes under their own tests.

## Follow-up tests (when built)

- Selective default: a new collaborator and a new collection share nothing until a preview is confirmed.
- Preview completeness: shared set equals previewed set exactly; closure warnings fire for private evidence and for derived items.
- An agent's grant is never wider than its person's, cannot be widened by delegation, and dies with the person's revocation.
- Revoke: future reads fail, queued deliveries cancel, the record lists what already left.
- DOCX round trip: export then re-import with edits creates a new source version, attributed candidate suggestions, and no canonical change until accepted; hidden comments and metadata are handled; ID and version survive.
- Git path: a pull request imports as candidates; history warning is shown before push.
- Inert-grant test from ADR 0017 stays green until Stage 6 deliberately changes it.

## Owner decisions (2026-12-09, Hermes chat)

| # | Question | Disposition |
|---|---|---|
| 1 | Role names and the three default-off switches | **Accepted.** |
| 2 | Collection, preview, derived-grants sharing model | **Accepted.** |
| 3 | Google Docs as DOCX exchange first, live connector later | **Accepted.** A live connector remains a separate decision. |
| 4 | Stage for the DOCX export | **Stays in Stage 2.** No Stage Plan change. |
