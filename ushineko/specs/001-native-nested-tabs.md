# 001 — native nested tabs: several panes in one place of a tab

**Issue**: ushineko/herdr-mods#56

> Fork patch (ushineko/herdr-app), run day to day first. If it proves itself, it
> is proposed upstream: an issue on herdrdev/herdr-app first (CONTRIBUTING:
> "Discuss bigger changes in an issue first"), then small PRs.

## Status: INCOMPLETE

## Context

The desktop app has no nested tabs. The operator's herdr-mods emulates them
with the `nested-tabs` pane header mod: extra terminals are children of a
pane's own terminal, labelled `nt.stack`, shown one at a time with
`terminal.show` ("in place of its own, for now"). That keeps working, but its
limits keep coming back:

- The stack exists only in the mod's labels and shared state, so it got lost
  when its pane moved or was seen from another window (herdr-mods #53).
- `terminal.show` is a stand-in, not a member: `pane.focus` resets it, a tab
  shown again draws the pane's own terminal, and each switch builds a new view,
  so the previous terminal stays drawn for a moment.
- Only terminals can be members. A chat (a mod) can't, so herdr-mods spec 021
  fakes it with a hidden partner tab, merged in the tab bar and the switchers.

The operator's TUI fork already has native nested tabs ("pane stacks",
`~/git/herdr-pane-stacks`, its spec 002), used day to day. This spec carries
its lessons over: members stay real panes, the slot's geometry doesn't change,
saved state stays readable by an unmodified build, and an audit comes first.

### What the app already has

- A tab's arrangement (`Tab.root`) is a `layout::Node` tree, the same type as
  layouts, and `Kind` includes `Stack { children, active, header }` with
  `select`, `active_child`, `visible_blocks` and a `remove` that keeps stacks
  (src/layout.rs). Layout stacks (the docks' subtabs) use it today.
- Tab trees are saved as these nodes in the machine's document
  (src/mirror.rs, `SharedTab.root`), shared by every window on that machine.
  Each window's private view (`View`, `TabView`) keeps focus, zoom and settled.
- Every tab's terminals stay attached; only visible ones are drawn
  (`sync` in src/window.rs), so a hidden member keeps its output and size.
- Pane headers are mods (`pane_header_mod`), told `{ pane, terminal }`.

### Terms

- **Stack**: a `Stack` node inside a tab's tree, with two or more members.
- **Member**: a pane in a stack: a terminal block or a mod block.
- **Shown member**: the one drawn; the others are **hidden members**.
- **Strip**: the row listing the members, drawn by the pane header mod.

## Decisions (operator, 2026-11-27)

- D1 **A stack is a `Stack` node in the tab's tree**, its children the member
  panes, each keeping its pane id. Not a side list (the TUI's choice, made
  because its tree had no stacks).
- D2 **Members are terminals or mods.** A chat (ushi-naruse) can be a member,
  so herdr-mods spec 021's partner tab can go.
- D3 **The strip is a mod.** The app adds the model, commands and mod API; the
  pane header mod draws the strip (herdr-mods' nested-tabs; a small default in
  the shipped pane header). This follows Herdr's "build it as a mod" rule.
- D4 **Each window keeps its own shown member**, in its private view, as focus
  and zoom are. The document's `active` is only the default for a window that
  has none.
- D5 **Existing label-based stacks are converted when the fork's nested-tabs
  first draws them** (the stock app keeps using the labels).

## Requirements

### Model and commands

- R1 **Adding a member**: `pane.stack {pane?, argv?, folder?, mod?, props?, focus?}`
  puts a new terminal (or a mod, as `pane.split {mod}` does) into the pane's
  stack, making a stack of the pane first if it isn't in one, and shows it
  (unless `focus: false`). The new member goes after the shown one.
- R2 **Adopting a running terminal**: `terminal.keep {terminal, place: "stack", pane}`
  gives a running terminal without a pane a member place in that pane's stack
  (for converting label-based stacks, and agents started for a chat).
- R3 **Showing a member**: `pane.show {pane}` makes a member its stack's shown
  member in this window. `pane.focus` on a hidden member shows it first, then
  focuses it; so do focus from outside (agents list, notifications, `agent.focus`).
- R4 **Order**: `pane.move_in_stack {pane, index | by}` reorders members.
- R5 **Leaving a stack**: closing a member (`pane.close`, its program ending)
  shows its neighbour; with one member left the stack gives way to it (the
  member takes the stack's place and size). `pane.unstack {pane, place?}` moves
  a member out beside the stack, a new tab, or (as now) `terminal.park`.
- R6 **Slot operations act on the stack**: split, swap, resize, zoom and
  `pane.go` on any member act on the stack's place, as if it were one pane.
  Split puts the new pane beside the stack, not inside it.

### What mods see

- R7 `panes()` lists every member. Each member has `stack: { id, index, shown }`;
  panes outside a stack have none. A hidden member has `visible: false`.
- R8 The pane header: each member has its own header copy (as every pane
  does), and only the shown member's is drawn, so a stack shows one header,
  told `{ pane, terminal }` of the shown member; the header finds its stack
  and the other members through `panes()` (R7). (Changed in P5 from "one
  header per stack, told `stack`": the per-member copies already give one
  drawn header, and the stack is in `panes()`.)
- R8a A stack is always framed (its header carries the strip), even alone in
  its tab: the frame rule counts every pane, hidden members included. The
  move grip, zoom and a restored zoom count drawn places only.
- R9 `focused()` reports the shown member, as now.

### Agents and attention

- R10 A hidden member is not visible: its agent's done and blocked states
  notify and stay unseen as in a background tab, until it's shown (the TUI
  spec's rule).

### Saving and compatibility

- R11 Stacks are saved in the machine's document as `Stack` nodes. Each
  window's shown member is saved in its view.
- R12 **An unmodified build reading the document** shows each stack's
  `active` member (or the first), with no strip and no errors, and doesn't
  drop the hidden members when it writes the document back. (To check in
  Phase 0: this is the claim the design rests on.)
- R13 Lenient loading: a stack with one member is shown as that member; an
  `active` naming no child falls back to the first; a member that is a
  container (an unmodified build splits members in place, A2) is one member;
  never a failed load.

### herdr-mods side (tracked in herdr-mods, not this fork)

- nested-tabs draws the strip from R7/R8 and uses R1-R5; it converts
  label-based stacks (D5) with R2.
- Spec 021's partner tab is replaced by the chat as a member (D2).

## Phase 0 — audit (before any code)

As in the TUI's spec 002, which found its riskiest sites this way:

- A1 List every place that walks a tab's panes (`terminals()`,
  `visible_blocks`, `visible_nodes`, `pane_of`, `address_of`, `all_addresses`,
  `tab_of`, focus history `before`, zoom, `pane.go`, swap, resize, close,
  `visible_addresses` for seen, `panes()` for mods, the mirror's
  save/load, settled tabs, the agents list), and classify each: visible
  members only, or all members. Record it here with file and line.
- A2 Check R12 in the sandbox with the released binary
  (`HERDR_APP_BIN=<installed herdr-app> scripts/sandbox up`): a document with
  a stack in a tab, shown and saved back.
- A3 Find any site where a hidden member would misbehave: drawn, focused,
  resized to nothing, missed on close, or lost on save.
- If the audit shows the change can't be contained, stop and decide with the
  operator.

## Phase 0 findings (2026-11-27)

Done on master at f3f49ee (upstream 0.1.18 plus 30 commits). A1/A3 by reading
every walk of a tab tree; A2 in the sandbox with the released 0.1.18 binary.

### A2: an unmodified build and a stack in a tab (sandbox, released 0.1.18)

A stack of two terminal panes was written into the document (`doc.set`),
`active` naming the second.

- **Reads it** with no errors and draws only the active member, full size.
- **Writes it back intact**: after a tab rename, the stack, both members and
  `active` were in the saved document.
- **Focusing the hidden member** (`pane.focus`) gives it the keyboard while
  the screen still shows the other one: typing goes into an undrawn terminal.
- **Splitting the shown member** splits it *inside* the stack: the member
  becomes a column of two panes.
- **Closing the shown member** leaves that column with one pane and `active`
  naming a pane that no longer exists.

So R12 holds for reading and saving, but an unmodified window can still act
on a stack in ways the fork must accept: a member that is a container, and a
stale `active` (R13). Focusing a hidden member from an unmodified window is a
hazard the fork can't prevent; it's noted for the upstream discussion.

### A1: walks of a tab tree, classified

V: only the shown member; A: all members; S: the stack as one slot (today
it acts on the member); ?: needs a decision. Paths under `src/`.

| Where | What | Class | Note |
|---|---|---|---|
| layout.rs:547-598 | `walk`, `terminals()`, `panes()`, `find`, `path_to`, `parent_of` | A | right as they are |
| layout.rs:603, 676, 704 | `visible_blocks`, `active_child` | V | read the document's `active`: shared, not per window |
| layout.rs:619, 740 | `remove`, `collapse` | ? | neighbour becomes active (729-734), but stacks are kept with one member or none (743-749) |
| layout.rs:632 | `split` | S | a Stack has no axis: wraps the member in a row inside the stack |
| layout.rs:684 | `swap` | S | moves a member out; `active` goes stale |
| model.rs:16 | `Tab.root` doc | — | "a row/column tree of terminal blocks" |
| model.rs:130, 145, 509 | `Tab::focus`, `focused_pane`, `focus_pane` | ? | accept a hidden member; the fallback "first pane" may be hidden; zoom follows focus to it |
| model.rs:150 | `Tab::shown` | S | a zoomed member bypasses its stack |
| model.rs:332-394 | `split`, `split_with`, `move_pane`, `swap_panes` | S | act on the member |
| model.rs:403, 494 | `remove_pane`, `toggle_zoom` | ? | `panes().len()` counts hidden members |
| model.rs:256-526 | `space_of`, `tab_of`, `space_name`, `address_of`, `pane_of`, `all_addresses`, rollups, `remove_tab`/`remove_space` | A | right as they are |
| mirror.rs:75-122 | `map_node`, `capture`, `replace` | A | no normalisation; `active` is saved (shared) |
| mirror.rs:156-216 | `View` capture/apply | ? | no field for a shown member; zoom check counts hidden |
| window.rs:1283, 1477 | `visible()`, `visible_addresses` | V | via `shown().visible_blocks()`; seen and alerts already follow it |
| window.rs:1350, 1290-1310 | `owned_mods`, stack `#header` | ? | a tab stack's header mod is never started (chrome only) |
| window.rs:1581-1628 | `sync` attach/detach | A | hidden members stay attached |
| window.rs:1955-1994 | `publish` panes/focused | A / ? | no stack fields; `focused` can be a hidden pane |
| window.rs:2504, 2867, 2951 | `adopt`, `keep_terminal` | S | split the last/focused pane, which may be a member |
| window.rs:2593, 3334 | `terminal_ended`, pane.close | ? | leave a one-member stack |
| window.rs:2781, 2800, 3417, 5389 | pane.split, split_mod, pane.swap, swap_with_neighbor | S | act on the member |
| window.rs:3348 | pane.zoom | S | zooms the member |
| window.rs:3368, 3484, 3558 | pane.focus, terminal.show, agent.focus | ? | focus a hidden member without showing it |
| window.rs:3386-3416 | pane.resize | S | already walks up to the stack (test at 7131) |
| window.rs:3664, 3691 | layout.resize, layout.select | ? / ✗ | select is chrome only |
| window.rs:3832-3848 | `neighbor`, `go` (pane.go) | V / ? | stale bounds when starting from a hidden member |
| window.rs:4560, 4584 | `focused_path`, `pane_frame` | ? / V | `panes().len()>1` frames a tab holding only a stack |
| window.rs:4676-4697 | `render_node` Stack | V | draws `active_child` and the stack header; the frame goes to members |
| pane_size.rs:111-202 | `block_bounds`, sizes, `fit_hidden_tabs` | V / ? | hidden members get no bounds, so they keep their last size |
| pane_drag.rs:38-129 | `pane_movable`, hover, release | V / S | count includes hidden; release moves the member |

Every `match` on `Kind` already covers `Stack`; only model.rs:16's comment
assumes rows and columns. No invariant checker exists for tab trees.
Labels never rebuild a tree (`reconcile`/`adopt` only place terminals that
have no pane).

### A3: what would misbehave, and what the design does about it

1. **The shown member is shared**: `Stack.active` is document state and
   every V path reads it. → A per-window choice in `TabView` that
   `visible_blocks`, `active_child`, `block_bounds` and `render_node`
   consult, the document's `active` as the default (D4).
2. **Focus reaches hidden members** (pane.focus, agent.focus, toasts,
   terminal.show, keep, the `focused_pane` fallback, zoom following focus):
   keys go to an undrawn terminal. → Focusing a member shows it first (R3),
   in one place (`Tab::focus`/`focus_pane`).
3. **Split, swap, move, zoom, adopt and keep act on the member**, nesting
   containers in the stack and making `active` stale. → Resolve a member to
   its stack before slot operations (R6).
4. **Stacks never give way** (`collapse`), and an emptied one stays as a
   blank slot. → The give-way rule applies to stacks in tab trees only; the
   chrome's stacks keep today's rule (its test at layout.rs:917 stays).
5. **Hidden members are counted** (`panes().len()` for frames, grip, zoom,
   sizes), and **tab-stack headers are never started** (`#header` slots and
   `layout.select` are chrome only). → Count visible panes; start one header
   per tab stack (R8); mods get stack fields (R7).

Also: hidden members keep their last size (A3 9, as background tabs' do);
an unmodified window can leave containers and a stale `active` behind (A2).

### Order of work

P1 per-window shown member and lenient `active` (R13); P2 focus shows (R3);
P3 slot operations on the stack (R6) and give-way (R5); P4 commands
`pane.stack`, `pane.show`, `pane.move_in_stack`, `pane.unstack`,
`terminal.keep {place: "stack"}` (R1-R5); P5 counts, headers and the mod
API (R7-R9); then the herdr-mods side. Each step with its unit tests, in
the order the risks above are ranked.

## Progress

- P1 per-window shown member: 4bd8167. P2 focus shows: ac6481c. P3 slot
  operations and give-way: 3eca9f2. P4 commands: 1a45769. P5 counts and
  `panes()` stack fields: this commit.

## Acceptance Criteria

- [x] AC1 Phase 0: the A1 table in this spec; A2 and A3 results recorded (2026-11-27).
- [ ] AC2 Unit tests (`cargo test`): add, show, reorder, close-neighbour and
      collapse to one member; slot operations on a member act on the stack;
      lenient loading; a document with stacks round-trips through save and load.
- [ ] AC3 Mod API: `panes()` and the header props carry R7/R8, checked by a
      mod test in the repo's mod test harness.
- [ ] AC4 Sandbox (`scripts/sandbox`): three shells in one stack; switching
      draws only the chosen member (the debug-log check used for herdr-mods
      #53's flash); a hidden member keeps its output; split, zoom and close
      behave as R5/R6.
- [ ] AC5 A mod as a member: a chat in a stack beside its agent's terminal.
- [ ] AC6 Compatibility (R12) with the released binary in the sandbox.
- [x] AC6b The Herdr mobile app (closed source; it connects to herdr-core
      over SSH) shows a space holding a stack without errors (operator,
      2026-11-27: it should not see subtabs, as before). Checked on
      njv-cachyos's default core with a scratch space.
      Done 2026-11-27: a stack of two shells written into the document
      (version 209), `active` naming the second. The operator: it showed only
      "MEMBER TWO (shown member)", everything else fine, no crash. The mobile
      app shows the document's `active` member, as the released desktop app
      does; the scratch space was closed.
- [ ] AC7 Day to day on njv-cachyos: the fork installed in place of the
      release, with the herdr-mods side, for a while before any upstream issue.
- [ ] AC8 `just check` passes; `cargo clippy` clean for changed code.

## Risks & Assumptions

- The biggest risk is the same as the TUI's: code that assumes every pane in
  a tab is drawn. Phase 0 exists for it.
- Machine documents are shared: an unmodified window on another computer (the
  Mac, until it runs the fork) reads the same document. R12 must hold before
  the fork writes a stack into a document the Mac also shows.
- The mobile app shows a stack's document `active` member (AC6b): the
  document default (D4), not any window's own choice. No strip there, so the
  other members can't be reached from the phone; worth raising upstream.
- Upstream may want a different API; the fork's API is kept small so it can
  change.
- Rollback: install the release again. Stacks in documents then show their
  active member (R12); the hidden members' terminals keep running and can be
  reached through the agents list or `terminal.keep`.

## Deliberately not in v1

- Nesting a stack in a stack.
- Dragging panes into or out of a stack in the app (commands only; the mod can
  offer it).
- A strip drawn by the app itself (D3).
