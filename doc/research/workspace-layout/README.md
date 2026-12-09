# Workspace visibility bar, layout picker and automatic tiling — design note

| Field | Value |
| --- | --- |
| Status | **Proposal / design note.** A [parking-lot](../../../docs/PARKING_LOT.md) entry, not a requirement, schedule or gate |
| Date | 2026-12-09 |
| Raised by | Owner, after comparing the Hermes 1.0 "redesign" and "classic" layouts |
| Builds on | [PRD §7.9 Rikuri Workspace](../../Rikuri_Pi_PRD_v1.2.md#79-rikuri-workspace-spatial-workbench); PRD UI-002, UI-005, UI-014, UI-015; [Architecture §28](../../Rikuri_Pi_Architecture_Spec_v1.7.md#28-workspace-and-window-architecture); [Master Build Sequence Stage 2](../../Rikuri_Pi_Master_Build_Sequence_v1.1.md#stage-2--creative-studio-essentials-and-sterling-workspace) items 1–3, 10 and 15 |
| **Revisit** | **Before Stage 2 starts**, at the parking-lot review that comes with the Master Build Sequence reorder (Stage Plan S05.10). Use the checklist in §7. The owner may change anything here at that point |

## 1. What the plan already says

The plan already covers windows that move, resize, minimize, maximize, close, detach and tile:

- PRD §7.9 and UI-005 add equal grids (2×2, 3×2, 3×3, 4×4) and two asymmetric presets, "Focus + 3" and "Compare + Result".
- "Tiling is a convenience, not a permanent constraint": any tiled window can be resized or moved straight away.
- UI-014 saves and restores layouts, and UI-015 lets the user arrange windows by voice or text.
- UI-002 gives Home a row of capability icons, but those icons *launch* capabilities. They do not show or hide parts of the screen.

## 2. What this note adds

Four things the plan does not yet describe:

1. **A visibility bar:** rounded-square icons that show or hide each surface at any time.
2. **A visual layout picker:** small drawings of each arrangement, clicked to apply.
3. **Side-panel layouts:** arrangements built around a side panel, not only grids.
4. **Automatic tiling and a default layout:** a sensible arrangement when the user has not chosen one.

The owner's comparison of Hermes 1.0 layouts is the motivation. A fixed extra sidebar took screen space the user could not reclaim, while the classic layout with hideable, resizable panels felt roomier. Rikuri should let the user decide what is on screen at every moment.

## 3. Visibility bar

A horizontal row of rounded-square icons. Each icon is one surface: for example **Side panel**, **Threads**, **Files**, **Agent**, **Browser**, **Terminal**, **Preview**.

- **Click** toggles the surface: shown (highlighted icon) or hidden (plain icon). Nothing is destroyed when hidden; the surface keeps its state and returns to its previous place.
- **When a surface is shown**, automatic tiling (§5) gives it a place in the current layout. The user can then move or resize it.
- **When a surface is hidden**, its neighbours grow into the freed space.
- **A default set ships first** (proposed: Side panel, Threads, Files, Agent). Users pin or unpin icons and change their order; the More icon lists the rest.
- **Each icon has a text label or tooltip** (externalized strings, Architecture §36) and a keyboard shortcut. State is shown by shape and highlight, not by colour alone.
- **Hiding the bar itself** is allowed, for maximum room (PRD §7.9: "Window controls may be hidden"). A shortcut or the conversation box brings it back.

```text
 ┌──────────────────────────────────────────────────────────────┐
 │ [▣ Side] [▣ Threads] [□ Files] [▣ Agent] [□ Browser]  [⋯ More] [⊞ Layout] │
 └──────────────────────────────────────────────────────────────┘
   ▣ shown   □ hidden   ⊞ opens the layout picker (§4)
```

## 4. Layout picker

The **Layout** button opens a small gallery of drawings. Clicking one rearranges the visible windows into it. Arrangements that need more windows than are visible are shown greyed out with a note ("needs 3 windows").

Proposed first set (S = side panel, numbers = work windows):

```text
 A  Single          B  Two halves       C  Top / bottom     D  Side + main
 ┌──────────┐       ┌────┬─────┐        ┌──────────┐        ┌──┬───────┐
 │          │       │    │     │        │    1     │        │S │       │
 │    1     │       │ 1  │  2  │        ├──────────┤        │  │   1   │
 │          │       │    │     │        │    2     │        │  │       │
 └──────────┘       └────┴─────┘        └──────────┘        └──┴───────┘

 E  Side + 2 across  F  Side + 2 stacked  G  Three columns   H  Focus + 2
 ┌──┬────┬────┐      ┌──┬───────┐         ┌───┬───┬───┐     ┌──────┬───┐
 │S │    │    │      │S │   1   │         │   │   │   │     │      │ 2 │
 │  │ 1  │ 2  │      │  ├───────┤         │ 1 │ 2 │ 3 │     │  1   ├───┤
 │  │    │    │      │  │   2   │         │   │   │   │     │      │ 3 │
 └──┴────┴────┘      └──┴───────┘         └───┴───┴───┘     └──────┴───┘

 I  2×2 grid         J  Side + 2×2        plus the plan's existing presets:
 ┌────┬────┐         ┌──┬────┬────┐       3×2, 3×3, 4×4, Focus + 3, Compare + Result
 │ 1  │ 2  │         │S │ 1  │ 2  │
 ├────┼────┤         │  ├────┼────┤
 │ 3  │ 4  │         │  │ 3  │ 4  │
 └────┴────┘         └──┴────┴────┘
```

- **Mirror and swap:** each layout can be mirrored (side panel on the right) and windows can be swapped by dragging one onto another.
- **Ratios:** a split starts at sensible proportions (side panel about 20–25 %, halves 50/50). Dragging a divider changes them; the picker does not reset them unless the user applies the layout again.
- **Saving:** the current arrangement can be saved as a named layout (UI-014) and then appears in the gallery.
- **By conversation:** "side panel and two windows stacked" applies layout F (UI-015).

## 5. Automatic tiling and the default layout

If the user has not chosen a layout, Rikuri arranges visible windows by count:

| Visible windows | With a side panel | Without one |
| --- | --- | --- |
| 1 | — | A Single |
| 2 | D Side + main | B Two halves |
| 3 | E Side + 2 across (wide screens) or F Side + 2 stacked (narrow) | H Focus + 2 |
| 4 | Side + Focus + 2 | I 2×2 grid |
| 5 or more | Side + grid | Nearest equal grid |

Rules:

- **Manual changes win.** Once the user moves or resizes a window, automatic tiling stops rearranging it. A newly shown window takes the largest free area instead of reshuffling the user's arrangement. Applying a layout from the picker resets this.
- **Moving after placement** is always allowed. A dragged window can snap into a slot of the current layout, or float freely if dropped elsewhere.
- **Small screens:** below a minimum width, windows stack as tabs instead of shrinking unusably.
- **First run:** Rikuri opens on the simple Home surface (Architecture §29). The default workspace layout is **D Side + main**, with the side panel holding threads and projects. The owner may change this default at the §7 review.

## 6. Relation to Rikuri's existing rules

- **Layout is presentation only.** The visibility bar, picker and tiler live in the client UI. They never change canonical state or a window's Context, Agent or Prompt links (PRD §7.10: links and physical layout are independent).
- **Geometry is per device.** Architecture §28 keeps physical geometry device-specific. Saved *conceptual* layouts (which surfaces, which layout, which links) may synchronize; exact pixel sizes do not.
- **Agents use the same operations.** The agent-callable Workspace API (Stage 2 item 15) exposes show, hide, apply-layout and move. Agents use them under policy and may suggest a layout but not force one on a user who has arranged windows manually.
- **Foundation-0 is unchanged.** Foundation-0 ships only the Home surface. Nothing here is a Foundation-0 requirement.

Where it fits in the Stage 2 build order:

| Stage 2 item | This note's part |
| --- | --- |
| 1 Window Registry | Each surface on the visibility bar is a registered window type |
| 2 Freeform move/resize | Manual-change rules (§5) |
| 3 Grid/preset arranger | Layout picker (§4) and automatic tiling (§5) |
| 10 Saved conceptual layouts | Named layouts in the picker |
| 15 Workspace API | Show/hide/apply-layout for agents |

## 7. Review checklist before Stage 2

At the parking-lot review that accompanies the Master Build Sequence reorder (S05.10), before Stage 2 is estimated, the owner and builder go through:

1. **Still wanted?** Keep, change or drop each of the four additions in §2.
2. **Default icons:** which surfaces sit on the visibility bar out of the box, and in what order.
3. **Layout set:** which drawings in §4 ship first; add or remove any.
4. **Auto-tiling table:** confirm or change §5, especially the 3-window choice and the first-run default.
5. **Requirements:** decide whether to amend PRD UI-005 (or add new UI requirements) through the admission protocol, with acceptance tests such as "show a third window and it tiles into layout E without moving a window the user resized".
6. **Lessons from elsewhere:** any new evidence from Hermes, IDEs or tiling window managers that should change the design.

## 8. Open questions

- Should the visibility bar live at the top, at the bottom, or follow the side panel?
- Should hidden windows keep running (live agent output) or pause to save resources?
- How many saved layouts appear in the gallery before it needs a "More layouts" page?
- On multi-monitor setups, does each monitor get its own layout?
