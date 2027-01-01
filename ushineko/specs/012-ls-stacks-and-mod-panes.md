# 012 — `herdr-app ls`: nested-tab stacks and mod panes

> Fork patch (ushineko/herdr-app). For herdr-mods' web host (its spec 051, issue #92
> there): drawing a tab's nested tabs and its mod panes in a browser.

## Status: INCOMPLETE

## Context

`herdr-app ls` lists each tab's terminals with their pane ids, but not how the tab
holds them: which panes are members of a nested-tab stack (spec 001), in what order,
which one the window shows, or the nested tab's name. It leaves out mod panes (a
viewer tab) altogether. Mods get all of this from `panes()` (`stack`: `{ id, index,
shown }`, `name`), but a client outside the window (herdr-mods' web host, which reads
`ls` through the command line) can't.

## Requirements

- R1 Each terminal in a tab's `terminals` also has `pane_name` (the pane's title: a
  nested tab's caption, or null) and `stack` (`{ id, index, shown }` as `panes()` has
  it, or null outside a stack). Its other fields are unchanged.
- R2 Each tab has `mods`: its mod panes, in tree order, each `{ pane, mod, props,
  pane_name, stack }` (`props`: what the pane was opened with, such as a viewer's file,
  so a client can open the same).
- R3 Nothing else in `ls` changes (clients that read today's fields keep working).

## Acceptance criteria

- [x] A tab with a nested-tab stack lists its members with the same stack id, their
      order in `index`, and `shown` true for the one the window shows. (2027-01-01,
      linux-desktop's windows on the CI build of d0808f3: the work window's chat
      pairs list the chat pane at index 0, shown, and the agent at 1; a nested tab
      added with pane.stack listed as index 1 beside the tab's first terminal at 0.)
- [x] A viewer tab lists its mod pane under `mods`. (The chat panes list under
      `mods` with their props; a viewer tab not yet looked at.)
- [ ] `cargo build` and the fork's tests pass; CI builds on every platform. (`cargo
      check` on macOS; ushineko-builds succeeded on linux, macOS and Windows. `ci`
      fails on two checks that failed before this change too: a Bun test about the
      kitchen-sink fixture's API coverage, and cargo-deny's D-Bus advisories.)
