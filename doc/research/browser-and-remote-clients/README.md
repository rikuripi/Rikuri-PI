# One UI for desktop and browser, and running Rikuri from a VPS — design note

| Field | Value |
| --- | --- |
| Status | **Proposal / design note.** A [parking-lot](../../../docs/PARKING_LOT.md) entry for Architecture review, not a requirement, ADR or gate |
| Date | 2026-12-10 |
| Raised by | Owner, after using Hermes both as a desktop app and as a Webapp in a browser, from a Mac and a Linux machine, against one VPS |
| Builds on | [Architecture §7.4](../../Rikuri_Pi_Architecture_Spec_v1.7.md#74-headless-runtime-and-attachable-clients) (LOCKED: headless runtime, attachable clients); [§28](../../Rikuri_Pi_Architecture_Spec_v1.7.md#28-workspace-and-window-architecture) Workspace; [§38.1](../../Rikuri_Pi_Architecture_Spec_v1.7.md#381-rikuri-link--remote-control--last-mile) Rikuri Link; [§38.5](../../Rikuri_Pi_Architecture_Spec_v1.7.md#385-optional-vps-workers-and-privacy-preserving-placement) VPS workers; [PRD §16.1](../../Rikuri_Pi_PRD_v1.2.md#161-rikuri-link--the-last-mile); provisional Tauri-class desktop shell (PRD open question, Architecture decision table) |
| **Revisit** | **Before the desktop shell is chosen** (it is still PROVISIONAL) and in any case **before Stage 2** starts, at the parking-lot review that accompanies the Master Build Sequence reorder (Stage Plan S05.10). Use §7. The owner may change anything here |

## 1. What the plan already says

- **The core runs without a screen** (§7.4, LOCKED): desktop, terminal, browser, mobile, voice and remote clients attach through versioned contracts, and no client owns canonical task state or the agent loop. A task started on one client can be watched, approved or resumed from another.
- **Rikuri Link** (§38.1, PRD §16.1): phones, tablets, laptops and other computers act as thin clients to the user's own node over Tailscale first, later Rikuri's own encrypted path. VPN, IP and SSH details stay hidden. Larger devices "may render the full Workspace".
- **VPS** (§38.5): optional, for extra or continuous capacity. Canonical state stays on the owner's node, remote workers are disposable and get only admitted context, and a rented VPS is not silently eligible for Local Only.
- **Desktop shell:** Tauri-class, PROVISIONAL.

## 2. What this note adds

1. **One UI, two hosts:** the same Workspace UI runs in the desktop app and in an ordinary web browser.
2. **A platform layer from day one,** so browser support is not a later rewrite.
3. **Three ways to reach a node,** including a desktop app connected to a remote node.
4. **A VPS as the whole node,** not only a worker, with files kept there or moved to and from the client.
5. **Per-user settings on the node,** so they follow the user to every device (see the parking-lot row on plugin choices).

## 3. One UI, two hosts

The Workspace UI is written once in web technology, which a Tauri-class shell already uses. Every place it touches the outside world goes through **one platform interface** with two implementations:

| Capability | Desktop implementation | Browser implementation |
| --- | --- | --- |
| Files | Local disk where allowed, plus the node | The node; downloads and uploads for the user's own computer |
| Windows | Workspace windows, and real OS windows when detached to other monitors | Workspace windows inside the tab; detaching opens another tab or browser window where allowed |
| OS integration | Menus, tray, global shortcuts, native notifications | Browser notifications and in-page shortcuts only |
| Sign-in and security | Device identity through the shell | Login and session with cookie, CSRF and origin protection; no secrets kept in page storage |
| Settings and plugin choices | Stored on the node with the user | Same |
| Clipboard and export | Native clipboard and save dialogs | Browser clipboard and downloads |

Rules:

- **UI code never calls the shell or browser APIs directly.** A lint or review check keeps it that way.
- **Features degrade, they do not fork.** If the browser cannot do something (such as a true multi-monitor detach), the feature shows the nearest equivalent and says why.
- **The browser build is tested in CI from the start,** even while the desktop app is the main product, so it never drifts.

## 4. Three ways to reach a node

```text
 A  Desktop app, same machine      B  Desktop app, remote node       C  Browser, remote node
 ┌──────────────┐                  ┌────────────┐   Tailscale /     ┌────────────┐   Tailscale /
 │ UI ── node   │                  │ desktop UI │── Rikuri Link ──▶ │ browser UI │── Rikuri Link ──▶
 └──────────────┘                  └────────────┘   node (home      └────────────┘   node serves the UI
                                                    machine or VPS)
```

- **A** is the simple single-computer case.
- **B** answers the owner's concern about browser windows being confined to one tab. A desktop app on a laptop connects to the remote node and gets real OS windows and multiple monitors. Because of §7.4, **every thread, ongoing project and running agent is visible**: they live on the node, and the desktop app is only a view of it, as the Hermes desktop app is a view of its VPS today. Closing the app does not stop them.
- **C** needs nothing installed: any browser on any machine reaches the full Workspace. Windows stay inside the tab.
- **A remote desktop session over SSH or VNC is not needed.** It streams pixels, feels slow, and adds a second operating system to manage. B gives the same full-window experience with native speed.

All three use the same authenticated application protocol and the same permission checks. Switching between them mid-task is normal: start on the desktop, approve from the phone, continue in a browser elsewhere.

## 5. Running from a VPS

**Owner decision, 2026-12-10:** a rented VPS may host the whole node, as Hermes does now. "Privacy is the user's choice so long as they are made aware" that the VPS provider may see all private data on the server. Recorded as a dated clarification in [Architecture §38.5](../../Rikuri_Pi_Architecture_Spec_v1.7.md#385-optional-vps-workers-and-privacy-preserving-placement).

**Files:**

- **Kept on the VPS** by default: projects, outputs and exports live on the node, and every client sees them.
- **Upload** from any client (drag and drop or picker), with size limits and a visible progress bar.
- **Download** any file or export (Word, PDF, HTML…) to the client's computer.
- **Optional sync folder** later: a chosen folder on the user's computer mirrored to a project on the node, under the data-specific sync policy (PRD §16.3).

**Trust and privacy (from §38.5, still applies):**

- The VPS operator is inside the trust boundary. Transport encryption does not hide data from the host.
- **Informed consent:** before first use, and visibly afterwards, Rikuri tells the user that the hosting provider can technically access everything on the server, and records the acknowledgement.
- A rented VPS is **not** eligible for **Local Only** data unless an ADR changes that meaning with evidence. The UI shows that a VPS node is a "rented server" and routes Local Only work to a local node or refuses it.
- Backups need their own key custody and a tested restore.

**Operations:** the node must run as a user service that survives logouts and restarts, update without breaking clients mid-session, and be reachable only through Tailscale or Rikuri Link, never as an open public web server by default.

## 6. Where it fits

| Plan item | This note |
| --- | --- |
| Desktop shell choice (PROVISIONAL) | Prefer a shell whose UI also runs unmodified in a browser |
| Foundation-0 Home surface | Build it behind the platform interface now, so the habit starts early (no new Foundation-0 requirement implied) |
| Stage 2 Workspace | Window manager works in both hosts; detach degrades in the browser |
| Stage 3 Rikuri Link | Serves both B (desktop remote) and C (browser) |
| §38.5 VPS | Adds the "whole node on a VPS" role for owner decision |

## 7. Review checklist

1. **One UI, two hosts:** adopt as an Architecture principle (amend §7.4 or §28 via ADR), keep as guidance, or drop.
2. **Desktop shell:** confirm the shell choice keeps the UI runnable in a browser.
3. **VPS as the whole node:** *decided 2026-12-10, allowed with informed consent* (Architecture §38.5). At review, confirm the wording of the disclosure and the trust label.
4. **When the browser client ships:** with Stage 3 Rikuri Link, earlier as a developer convenience, or later.
5. **File handling:** default storage location, upload size limits, and whether a sync folder is wanted.
6. **New evidence** from Hermes, VS Code Remote, or similar tools since this note.

## 8. Open questions

- Should a browser session on a shared or public computer get a restricted mode (no downloads, auto sign-out)?
- Can two clients edit the same Workspace layout at once, or does the last one win?
- Should the phone app reuse the same UI in a small-screen layout, or stay a separate light client?
