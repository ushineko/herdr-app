# 006 — Cached mod views stay cached on idle frames

**Issue**: ushineko/herdr-mods#79 (for ushineko/herdr-mods#77, herdr-mods spec 039)

> Fork patch (ushineko/herdr-app), run day to day first, like specs 001–005.
> If it proves itself, it is proposed upstream: an issue on herdrdev/herdr-app
> first.

## Status: COMPLETE

## Context

herdr-mods spec 039 made ushi-naruse event-driven on spec 005's APIs. With no agent
working it now makes no calls: no `check()`, render, screen read or wake in a
counted window (2026-12-21, mac-laptop). It still costs about 3.8 points of app CPU
against a no-op stub swapped in for its `main.js` (8.8% against 5.0%).

A 10 s `sample` of the idle app's main thread (4,840 samples):
- **86% waiting.**
- **Other mods' JS tasks:** 241 samples (`quickjs::scheduler::schedule`,
  `js_sleeps`), none of them ushi-naruse's.
- **Mod views laid out again:** 141 samples. They are under herdr-shell's root
  (`TextSelectionScopeMarker` → `Div::prepaint` → `gpui::view::prepaint_view` →
  `detect_accessed_entities`), in three cached views at 73, 39 and 27 samples.
  Each runs `materialize::SizeObserver::layout_as_root`, a nested layout pass.
- **Paint:** 56 samples.

Mod views are cached already. `crates/herdr-shell/src/root.rs` (~892) wraps a
view's content in `cached(size_full)` unless it is `fit_content`. GPUI
(`vendor/gpui-pre/src/view.rs`, `prepaint_view` / `paint_view`) reuses a cached
view's prepaint and paint unless one of these holds:
- it was notified;
- an entity it accessed while drawing was notified;
- the cache key changed (bounds, content mask, text style, opacity);
- the window is refreshed (`Window::refresh` ignores caching).

ushi-naruse's render didn't run in the counted window, so a frame lays its view
out again for another of those reasons. That has not been verified. Suspects,
none checked yet:

- **A text box's blinking cursor.** `InputState` and `TextareaState` notify to
  blink, and a chat's view reads them while drawing (accessed entities). Every
  blink would then lay the whole chat out again.
- **`SizeObserver`** (herdr-shell `materialize`): `on_size_change` measures by
  laying out as root, and may report a change, or count as an access, every
  frame.
- **`Window::refresh`:** the app calls it on some paths (a reload, layout
  changes); a call per frame would disable all caching.
- **Not cached:** the root's other children (`TextSelectionLayer`, the
  spinners) and `fit_content` views.

A frame happens at all because something notified: other mods' timers (15 mods
still run them), terminals printing, toasts.

## Decisions (proposed; the operator confirms)

- **D1.** First find, per mod view, why its cache is missed on an idle frame (R0).
  Fix what that finds, not the suspects above.
- **D2.** The bar is the result, not a mechanism: a mod view whose render didn't
  run, and whose inputs didn't change, costs next to nothing on a frame another
  view caused.
- **D3.** Fewer idle frames is separate work (other mods' timers: herdr-mods specs
  per mod). This spec only records what caused the frames it saw.

## Requirements

- **R0. Diagnose.** In a debug or env-gated build (e.g. `HERDR_APP_CACHE_TRACE`),
  for each frame, log each mod view's cache outcome:
  - reused;
  - missed, with the reason: notified by itself, an accessed entity (which one,
    by type), the key changed (which part), or a refresh.

  Also log what notified the window for the frame. Collect 60 s idle on
  mac-laptop (detached, so no agent is working) and record the counts in the
  validation report.
- **R1. Fix the causes R0 finds,** each in the narrowest place. If it is a text
  box's cursor, for example, give the box its own cached view, so a blink lays
  out the box only.
- **R2. No behaviour change:**
  - views still redraw when their data changes;
  - text selection, hover, scrolling and spinners work as before;
  - the kitchen-sink and render tests pass.
- **R3. Typings or docs:** if a mod needs to do something differently (e.g. not
  read a state's value during render), `defaults/AGENTS.md` says so.

## Acceptance criteria

- [x] AC1 R0's counts (per view: reused or missed, and why; what caused the frames)
  are in the validation report.
- [x] AC2 A test covers each cause fixed: a cached mod view stays reused on a frame
  caused elsewhere (cursor blink, size observer, or whatever R0 found).
  `cargo test` passes on mac-laptop, linux-desktop and Windows. Windows is the
  fork CI's windows-2022 job on the R1 commit, in place of win-vm (operator,
  2026-12-22): win-vm has no checkout and no LLVM.
- [x] AC3 With no agent working on mac-laptop, ushi-naruse costs at most 1 point of
  app CPU against the no-op stub (herdr-mods spec 039 AC5b). Measured detached,
  as in spec 039. 0.25 points on 2026-12-22 (validation report).
- [x] AC4 Real window, mac-laptop: typing in a chat, selecting text, hovering
  buttons, scrolling a chat and a spinner while an agent works all look as
  before. Checked by the operator on the R1 build, 2026-12-22.

## Out of scope

- Other mods' timers (herdr-mods specs per mod).
- Upstream.

## Rollback

Revert the fork commits and run `ushineko/install-build` (or `just install`).
