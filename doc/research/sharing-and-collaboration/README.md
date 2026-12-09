# Sharing and collaboration — research note

| Field | Value |
| --- | --- |
| Status | **Research input, not a requirement, schedule or gate.** Feeds the sharing-policy ADR that [ADR 0017](../../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md) defers |
| Date | 2026-12-09 |
| Raised by | Owner, while reviewing knowledge storage |
| Builds on | ADR 0017 §2 and §6 (spaces, grants); [Architecture §38.6](../../Rikuri_Pi_Architecture_Spec_v1.7.md#386-shared-humanai-project-conversations); PRD §21 |
| Method | Web search plus full reads of a few pages; vendor documentation and write-ups. Nothing was tried hands-on |

Purpose: input for the sharing-policy ADR. Treat as a survey, not evidence of what users prefer.

## 1. What people use now

| Tool / habit | Unit you share | Permission model | What works | What hurts |
|---|---|---|---|---|
| **GitHub** (code, some writers) | A repository | Fixed roles: read, triage, write, maintain, admin. Custom roles only on Enterprise Cloud. Outsiders **fork and open a pull request**; the owner decides what merges | Contribution as a *proposal*; full history; private by default | Git skills needed; no per-folder access inside a repo (split repos instead) |
| **Google Docs / Word** (most writers) | A document | Viewer / commenter / editor; "restricted" vs "anyone with the link"; track changes or suggestions | Zero setup; familiar | Real-time editing exposes unfinished drafts |
| **Obsidian** | A whole vault | Obsidian Sync: everyone sees the whole shared vault, no folder permissions, up to 20 users, no live co-editing. Git: per-repo. Relay/Team Relay: folder-level viewer/editor | Plain files | The Entire VC comparison states that a folder hidden in the sidebar is not an access restriction, and advises keeping private material out of a shared vault. People end up with several vaults |
| **Notion** | Workspace, teamspace, page | Roles: workspace owner, membership admin, member, guest; teamspace owners; page-level invites; sub-pages inherit and can be adjusted. Guests see only what they were invited to | Fine-grained without a policy language | Role matrix is large |
| **Slack / Slack Connect** | A channel | A shared channel bridges two organizations; each side's admins control invitations and acceptance, and each keeps its own data policy | Both sides keep control of their own data | Organization-level admin assumptions |
| **Dropbox / Drive / Figma** | File or folder, by link | Link access "restricted" vs "anyone with the link" | Fast | Nielsen Norman Group interviews found users hold weak mental models of what a share exposes |
| **Syncthing** | A folder, device to device | Peers are equals; per folder you choose which devices; an "untrusted" device can store a folder encrypted with a password and never read it | No server; per-folder control | Setup is technical |
| **Matrix / Element** | A room | Room-level history visibility; since the MSC4268 proposal, inviting someone to an encrypted room can send the keys to past messages, subject to the room's history setting | Explicit, per room, choice of whether newcomers see history | — |

Research on writers (Ink & Switch, interviews with journalists, academics and editors): writers want to **draft in private and share when ready**; real-time visibility creates a "fishbowl effect"; documents usually have a lead author or editor who reviews every change before publication. (Upwelling project page.)

Research on access control for local-first software: Keyhive (Ink & Switch, 2024–2026), Willow's Meadowcap, UCAN and Biscuit all use **capabilities**: a token that says "this holder may do X to Y", which a holder can pass on only **narrowed**, never widened, and which works offline. Agent-specific work (an IETF draft on attenuating tokens) applies the same idea to task-scoped agent authority.

## 2. Patterns that repeat

1. **Private first, share on purpose.** Everything above defaults to private; sharing is a deliberate act.
2. **Share a container, not loose items.** Repo, channel, teamspace, folder, room. People reason about "this project", not 400 objects.
3. **A short list of role presets.** Viewer, commenter or suggester, editor, admin cover nearly every tool. Custom permission languages are an enterprise feature.
4. **Contribution as proposal.** Pull request, suggestion, tracked change: the owner accepts. This matches Rikuri's rule that others' and agents' output is a candidate.
5. **Guests differ from members.** Outsiders see only what they were invited to.
6. **History is its own choice.** Matrix and the Rikuri §38.6 text both treat "can a newcomer see the past" as a separate setting.
7. **Whole-vault sharing is the failure mode** the Obsidian users described: no boundary inside the shared thing.
8. **Revocation is partial everywhere.** Access can be cut; copies already made cannot be recalled.

## 3. What this suggests for Rikuri (proposals for the policy ADR, not decisions)

- **Shareable unit = a named collection** (a project, a topic or a concept with chosen related items), with per-item exceptions. This is the default the user sees; the underlying grant stays per object (ADR 0017).
- **Three trust profiles as presets, chosen per person:** *Open* (new project knowledge is shared with this collaborator unless marked private), *Selective* (the default: nothing is shared until you pick it), *Closed* (each item needs approval each time). Same engine, different defaults.
- **Four role presets for a collaborator on a collection:** viewer, suggester (proposes; you accept), editor (writes to a shared space), admin. Custom combinations are an advanced setting. Guests default to viewer.
- **Private drafts stay private until marked ready.** The "ready to share" step is the moment a grant takes effect.
- **A share preview before anything leaves.** Show who will see it, what is included, and what is *excluded*. Warn when a shared claim's evidence is private: sharing the claim alone leaks nothing, but the recipient will see an unsupported claim, and including the evidence needs its own grant (ADR 0017 §6). The AI can compute this closure; the human decides.
- **Capabilities, not accounts, as the grant format.** Delegation can only narrow; a collaborator's agent receives a narrower task-scoped grant than the person holds; expiry is built in. Candidate formats to assess later: Biscuit, UCAN, Meadowcap-style. No format is chosen here, and adopting one is a dependency decision for the owner.
- **Be honest about revocation** in the UI: "stops future access; cannot unsend what they already have."
- **Meet people where they already share.** The least-effort first path may need no new protocol: Rikuri already generates a Markdown projection (Pipe A) and imports external Markdown as snapshots (Pipe B). Publishing a chosen subset of the projection to a **Git repository or a shared folder**, and importing a collaborator's repository back as a snapshot, would let Rikuri collaborate through GitHub, a cloud folder or Obsidian users today. Chat tools such as Slack would come through the planned Connector Gateway, not through core. Direct node-to-node sharing (Stage 6 and later) would then be an upgrade, not a prerequisite.

## 4. Owner answers (2026-12-09, Hermes chat)

1. **First sharing paths:** Google Docs and Word documents first, then Git.
2. **Default trust profile:** *Selective* (nothing is shared until the owner chooses).
3. **Collaborator's agent and grants:** decided. The owner asked what a "grant" is. A grant is Rikuri's permission slip: a record saying who may use which items, for what, until when. The question is whether a collaborator's AI agent gets its own slip, or only acts under its person's. Recommended: its own, narrower slip, so an agent can be limited, audited and revoked on its own. **Decided by the owner, 2026-12-09:** the agent gets its own narrower slip.
4. **People who do not run Rikuri:** in scope (for example a read-only link or a Git repository).

## 5. Caveats

- Several sources are vendor pages (Entire VC sells Team Relay; Slack, Notion and Obsidian describe their own products). Features and prices are as of the pages fetched in December 2026.
- The Dropbox redesign page found was a designer's portfolio write-up, so only the NN/g point about mental models is used.
- Nothing was run or tested. These are design inputs.

## Sources

- GitHub roles: https://docs.github.com/en/organizations/managing-user-access-to-your-organizations-repositories/managing-repository-roles/repository-roles-for-an-organization
- Obsidian team options: https://entire.vc/blog/obsidian-for-teams/ ; https://obsidian.md/help/sync/collaborate ; https://docs.relay.md/how-relay-works/real-time-multiplayer-vs-repurposed-file-sync/
- Notion: https://www.notion.com/help/guides/sharing-and-permissions ; https://www.notion.com/en-gb/help/guides/who-should-be-a-workspace-member-who-should-be-a-guest
- Slack Connect: https://docs.slack.dev/apis/slack-connect/ ; https://slack.com/help/articles/1500012572621
- Writers: https://www.inkandswitch.com/upwelling/ ; https://writing.stackexchange.com/questions/55996
- Capabilities: https://www.inkandswitch.com/project/keyhive/ ; https://willowprotocol.org/specs/meadowcap/ ; https://github.com/ucan-wg/spec/ ; https://doc.biscuitsec.org/reference/specifications ; https://datatracker.ietf.org/doc/html/draft-niyikiza-oauth-attenuating-agent-tokens-01
- Matrix history sharing: https://element.io/blog/seamless-encrypted-history-sharing-arrives-in-element/
- Syncthing untrusted devices: https://docs.syncthing.net/users/introducer.html
- Cloud sharing mental models: https://www.nngroup.com/articles/cloud-storage/
