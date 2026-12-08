# 004 — Markdown table columns fit their cells when the app is zoomed

**Issue**: ushineko/herdr-mods#73

> Fork patch (ushineko/herdr-app) to the vendored gpui-kit, run day to day
> first, like specs 001–003. If it proves itself, it is proposed upstream: an
> issue on herdrdev/herdr-app first.

## Status: COMPLETE

## Context

Markdown tables in a `TextView` (the herdr-mods chat, ushi-naruse, shows
Claude Code and Codex replies with it) wrap cells that fit: "Row" breaks into
"Ro / w", "596,662" into "596,66 / 2", "pond snails" loses "snails" to a second
line, while the last column has free space. Seen on linux-desktop's work
window at zoom 1.3; reproduced on mac-laptop by zooming to 1.3 (three
`app.zoom_in`); not at zoom 1.0. The Markdown is clean (one line per row, no
`<br>`, no carriage returns), and the parser (markdown-rs 1.0.0) puts no
break in any cell.

Cause, `vendor/gpui-kit/crates/base/src/text/node.rs`: a column's widest
width (`TableColumn::max`, the cell's `max_w`) is its widest cell's text plus
the cell's horizontal padding, with no slack. Columns are measured with a
fixed `CELL_PAD_PX` (24px), and `render_table` adds the difference to
`table_cell_padding_x`, whose default (no `table_cell` padding set) was
`CELL_PAD_PX / 2.` a side. The cell draws `.px_3()`: 0.75rem a side. The app
sets the rem to the UI font size times the zoom (`src/window.rs`,
`set_rem_size(settings::ui_font_size())`), so the drawn padding is 19.5px at
zoom 1.0 (4.5px to spare) and 25.35px at zoom 1.3: every column is 1.35px
short, and the cell that sets its width wraps.

## Requirements

- **R1.** The default cell padding a column is sized with is what `px_3`
  draws at the window's rem size: `rems(0.75)` a side, in pixels.
- **R2.** An explicit `table_cell` padding is used as set (unchanged).
- **R3.** The cached measurement (`TableColumnWidths`) stays rem-independent:
  it keeps `CELL_PAD_PX`, and `render_table`'s padding difference carries the
  rem. No other table layout changes.

## Acceptance criteria

- [x] AC1 Unit test (`table_cell_padding_follows_the_rem_size`): the default
      padding equals what `div().px_3()` resolves to at rems 13, 16, 16.9 and
      20.8; an explicit 5px/7px padding gives 12px. Fails without the fix.
- [x] AC2 `scripts/test-base` (gpui-base) passes on Linux.
- [x] AC3 linux-desktop, real window at zoom 1.3 (`herdr-app shot`, read
      back): the chat table that showed "Ro / w", "596,66 / 2" and "pond /
      snails" shows each on one line.
- [x] AC4 mac-laptop, real window at zoom 1.3: same table, same result; at
      zoom 1.0 unchanged.
- [x] AC5 `just check` passes.

## Progress

- 2026-12-07: fix and test. AC1: the test fails without the fix ("rem 13:
  columns get 24px of padding, cells draw 19.5px") and passes with it. AC2/AC5
  on linux-desktop: `just check` exit 0 (gpui-base 1855 passed). Release builds
  installed on linux-desktop (both sessions relaunched) and mac-laptop.
  AC4: mac-laptop at zoom 1.3, the widest cell of each column
  ("OBSERVATORY-ANNEX-B", "Ledger of cloud observations", "638,232") on one
  line, the Note column wrapping only its long notes; zoom 1.0 unchanged but
  for columns 4.5px narrower (the padding the cells draw). AC3 open: the
  relaunched linux-desktop work window came back narrow (portrait), where the
  table is wider than the view and wraps at its floors (out of scope); to be
  read again in a wide window.
- 2026-12-07: AC3: linux-desktop work window, wide again, zoom 1.3: "Row",
  "596,662" and "Illustrated field guide to pond snails" each on one line.

## Out of scope

- Tables wider than their view: columns still shrink to their floors and
  wrap there, as before.
- Windows: the change is platform-independent layout code; not tried there.
