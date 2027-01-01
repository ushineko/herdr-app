# 010 — Bring in upstream 0.1.21

> **Note**: This work has no associated issue tracker ticket. Consider creating one for traceability.

> Fork patch (ushineko/herdr-app). First of two catch-up merges (operator,
> 2026-12-31: "0.1.21 first, then master"); the second (spec 011) brings the
> unreleased master and moves spec 006's caret blink onto upstream's present-time
> animations.

## Status: COMPLETE

## Context

The fork is on upstream 0.1.20 (merge base a5b0c75) with 59 commits of its own.
Upstream released 0.1.21 on 2026-12-08 (9 commits): hidden-tab counts instead of a
tab bar scrollbar, update modes (Automatic, Notify only, Off; `HERDR_APP_NO_UPDATE`),
macOS scrolling and typing freezes fixed (CADisplayLink ticks from the main queue),
smoother wheel scrolling, sheet overflow kept in sync, refreshed cell geometry, and
serde_json 1.0.157.

A trial merge (2026-12-31) conflicts in CHANGELOG, Cargo.toml/lock,
THIRD-PARTY-NOTICES and the two `herdr.d.ts` (mechanical), and in `src/update.rs`,
where upstream replaced the updater's statics and loop with an `UPDATER` state
machine for the modes, and fork spec 005 R5 had made update state send events
(`changed()`, the `WAKE` condvar) instead of being polled.

## Requirements

- **R1.** `v0.1.21` merged into `ushineko/nested-tabs` (a merge commit, upstream's
  history kept).
- **R2.** `src/update.rs`: upstream's updater and modes, with the fork's behaviour
  kept: every change to what `updates()` reports notifies (spec 005 R5, no polling),
  a manual check wakes the loop at once, and a fork version (`0.1.20-ushineko.N`)
  still sorts after its upstream release (`newer`).
- **R3.** Mechanical files: CHANGELOG keeps every entry, by date; Cargo.toml keeps the
  fork's version; Cargo.lock resolves both sides; THIRD-PARTY-NOTICES regenerated;
  `herdr.d.ts` (api/, defaults/) carries both sides' additions.
- **R4.** Nothing else of the fork's changes: nested tabs, pane text size, simple
  fullscreen, the mod host's events, cached views, textarea submit, stack placement
  and editor grammars all still work.

## Acceptance criteria

- [x] AC1 `cargo test --locked` (herdr-shell, herdr-app, notices) passes on
  linux-desktop; the Mac as far as it did before (its known clipboard failure aside).
  (linux-desktop on 0317998: all pass, notices included. The Mac was run on spec 011's
  merge, which contains this one: all pass but the clipboard test and the notices
  file, regenerated on linux-desktop. CI's macOS and Windows test jobs passed on
  0317998.)
- [x] AC2 `bun test scripts/docs.test.ts` and `bun scripts/docs.ts check` pass.
- [x] AC3 Sandbox (linux-desktop), this build: Settings › Updates shows the modes;
  nested tabs (a stack, switching, the chat's split chip), a `.blood` file coloured,
  `herdr-app status` without errors. (Sandbox on 0317998: stack, switching, the chip,
  `.blood` coloured, no errors. A build from source shows "This build updates with
  git" and no modes, so the modes were seen on the installed CI build of spec 011's
  merge on mac-laptop, by the operator, 2026-12-31.)
- [x] AC4 CI builds linux, macOS and Windows; `ci` fails no more than before.
  (0317998: `ushineko-builds` built all three; `ci` failed in the dependencies job,
  on p521 and zbus advisories, and the kitchen-sink TypeScript guard on linux, as
  before the merge.)
