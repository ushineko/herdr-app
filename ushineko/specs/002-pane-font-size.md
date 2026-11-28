# 002 — a terminal pane's own text size

**Issue**: ushineko/herdr-mods#57

> Fork patch (ushineko/herdr-app), run day to day first, like spec 001. If it
> proves itself, it is proposed upstream: an issue on herdrdev/herdr-app first.

## Status: COMPLETE

## Context

Terminal text has one size for the whole app: `settings.json` `font_size`
(px at zoom 1), read by `settings::font_size()` everywhere a terminal draws
(src/terminal.rs: `cell_metrics`, the row painter's `painted_with` key,
`fallback_icon`, `fallback_size`, the shaped lines). The window's zoom scales
everything. There is no way to make one pane's terminal larger (a log tailed on
a big screen) or smaller (a busy build output) without changing all of them.

Chats (herdr-mods' ushi-naruse) already have their own text size, outside the
app; this is the terminals' equivalent.

## Decisions (operator, 2026-11-27)

- **D1. Per pane, per window.** A pane's size is this window's choice, kept in
  its private view (`View.tabs[tab]`, beside `stacks` from spec 001 D2), saved
  in `view.json`. Another window (or machine) showing the same tab keeps its
  own. The machine's document is not changed, so an unmodified build and the
  mobile client see nothing new.
- **D2. An offset.** What's stored is px added to the app-wide size (`+2`,
  `-1`); an unchanged pane has none and follows the app-wide size. Changing
  `font_size` moves every pane with it.
- **D3. Controls are the mods'.** The app adds a command and publishes the
  offset; the buttons are drawn by herdr-mods' nested-tabs header (its spec
  024). No new keys or menu entries in the app.

## Requirements

- **R1. Size.** A pane's terminal draws at `font_size + offset` (then the
  window's zoom, as now), clamped to 6..72 px. Every place in src/terminal.rs
  that reads `settings::font_size()` for drawing reads the view's size instead:
  `TerminalView` gets the offset from the pane that shows it, and the caches
  keyed by the size (`cell_metrics`'s `LAST`, `painted_with`) key on the
  effective size, so two panes at different sizes don't thrash or share
  metrics.
- **R2. Grid.** A size change re-fits the terminal like a pane resize: the
  cols/rows follow from the pane's bounds and the new cell size, and the core
  terminal is resized as it is for any resize (no new protocol).
- **R3. Command.** `pane.font {pane, step}` adds `step` px (±1 from the
  buttons) to the pane's offset; `pane.font {pane, reset: true}` removes it.
  `pane` defaults to the focused pane, accepts a machine-qualified id, and a
  pane without a terminal (a mod's) is refused with an error. Listed in
  `commands.rs`, `defaults/AGENTS.md`, `defaults/herdr.d.ts`,
  `docs/commands.md` (`just docs-generate`).
- **R4. Published.** `panes()` gives each terminal pane `font: {size, offset}`
  (the effective px at zoom 1, and the offset, 0 when unset); null for a pane
  without a terminal. A released build has no `font` key, which is how mods
  tell (as with `stack`, spec 001).
- **R5. Lifetime.** The offset belongs to the pane id in this window: it
  survives a restart (view.json), a nested-tab switch (each member is its own
  pane), a move within its tab (drag, swap) and a terminal shown in the pane
  (`terminal.show`, its swap slot); it goes when the pane is closed (no stale
  entries left in view.json). Panes don't move between tabs in this app
  (`Model::move_pane` stays in one tab; a terminal kept in another tab gets a
  new pane), so there is nothing to carry across.
- **R6. Compatibility.** A view.json written by this build stays readable by
  an unmodified build (the field is skipped when empty, as `stacks` is; an
  older build drops it on its next write, which only loses the sizes).

## Acceptance criteria

- [x] AC1: `pane.font {step: 2}` on one of two side-by-side terminals draws it 2
  px larger; the other is unchanged; both reflow to their own cols/rows (R1, R2).
- [x] AC2: changing `font_size` in settings moves both, keeping the +2 (D2).
- [x] AC3: `reset: true` returns it to the app-wide size; a mod pane is refused (R3).
- [x] AC4: `panes()` shows `font: {size, offset}` for terminals and null for a
  mod pane (R4).
- [x] AC5: the offset survives a window restart and a nested-tab switch;
  closing the pane removes it from view.json (R5).
- [x] AC6: a second window (njv-cachyos work, or the sandbox) showing the same
  tab keeps its own size (D1).
- [x] AC7: unit tests for the view state (set, step, clamp, reset, close
  cleanup, serialisation skipped when empty); `just check` passes; CI green.
- [x] AC8: `just docs-generate` run; CHANGELOG entry for the next
  `0.1.18-ushineko.N`.

## Progress

- 2026-11-27, sandbox on njv-cachyos (Linux, Weston), two terminals side by
  side, app size 14:
  - AC1: `step: 4` on the left pane: 42 columns against the right's 58 at the
    same width; the right pane unchanged.
  - AC2: app size 14 → 18: the left pane (+4, so 22 px) 35 columns, the right 42.
  - AC3: `reset` brought both to 42. Without step or reset, an unknown pane and
    a mod pane (Files) are refused with an error.
  - AC5: −3 on a pane, a nested tab added to it (drawn at the app size, 42),
    switched back: 51; the pane closed: its entry left view.json. +2 on the
    member, the window restarted: still 38 columns, view.json kept it.
  - AC7: unit tests for the model (step, clamp, reset), the view (saved,
    restored, dropped with its pane, absent when empty, kept for an unloaded
    machine) and the command (`window::tests::pane_font`). `just check` passed
    on Linux; clippy shows nothing in the changed code (CI runs none).
- 2026-11-27, 98f729e: CI green (tests on Linux, macOS and Windows, the docs
  check, the three builds); installed from the build on the Mac, njv-cachyos
  and win11-kvm.
  - AC4: herdr-mods spec 024's header controls read `panes()`' `font` (17 px
    after two steps, 15 for the other member, nothing for a chat or on the
    released app).
  - AC6: a njv-cachyos pane sized +2 from the Mac window: in the Mac's
    view.json, not in the njv-cachyos window's; reset removed it.
  - AC8: CHANGELOG entry and version 0.1.18-ushineko.2; docs regenerated.

## Out of scope

- Chats' text size (herdr-mods ushi-naruse keeps its own).
- Per-pane font family or weight.
- Keys or a menu entry in the app (D3).
