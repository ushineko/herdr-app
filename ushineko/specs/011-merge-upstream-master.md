# 011 — Bring in upstream master (after 0.1.21)

> **Note**: This work has no associated issue tracker ticket. Consider creating one for traceability.

> Fork patch (ushineko/herdr-app). Second catch-up merge, after spec 010 (0.1.21).
> Rule (operator, 2026-12-31): where upstream overlaps the fork, take upstream and
> build the fork's extra on top.

## Status: COMPLETE

## Context

Upstream master (c42f0c0) has 37 commits after 0.1.21, not yet released: per-key
redraws for `setShared`, terminal row caching, present-time opacity animations for
mod views, a syntax parsing bound, clipboard shortcuts in text fields, system
notifications, herd onboarding, a Windows uninstaller, a picker that finds tabs by
pane and terminal names, quickjs-jit 0.14.2, and dependency updates for the
RustSec advisories the fork's CI reports (p521, zbus, serde_json).

A trial merge (2026-12-31) conflicts where both sides changed the same machinery:

- `src/mods.rs`: fork spec 005 (`nextChange`, per-key revisions, `panes.scroll`)
  against upstream's per-key revisions for `setShared` (`shared\0<key>`).
- `vendor/gpui-pre` scene and window: fork spec 006's blinking quads (a caret shown or
  hidden right before a present) against upstream's `AnimatedFill` (a quad's opacity
  animated at present time).
- `src/terminal.rs`: fork spec 002's per-pane text size against upstream's row cache.
- `crates/herdr-shell/src/syntax.rs`: imports only (spec 009 against the parsing
  bound); tests, kitchen sink, AGENTS.md, notices: mechanical.

## Decisions (operator, 2026-12-31)

- D1 Upstream's code wins every overlap; the fork's behaviour is rebuilt on it.
- D2 Spec 006's caret blink moves onto upstream's present-time animations.

## Requirements

- **R1.** `upstream/master` merged into `ushineko/nested-tabs`.
- **R2.** `src/mods.rs`: upstream's revisions, `LiveReads` and `record()`, with
  `nextChange(keys?)` rebuilt on them: it resolves with the snapshot keys a copy read
  that moved (a `setShared` key reported as `shared`), waits on the named keys only,
  and scrolls move `panes.scroll`, not `panes` (spec 005 R2).
- **R3.** Caret blink: the fork's blink list is gone; a blinking caret is drawn with
  upstream's present-time animation, so an idle chat's blinking caret still costs no
  layout (spec 006 R1). If upstream's timing can't express an on/off blink, the
  smallest addition to it that can.
- **R4.** `src/terminal.rs`: upstream's row cache, with each pane's own text size
  (spec 002) in what the cache is keyed on.
- **R5.** Mechanical files resolved; THIRD-PARTY-NOTICES regenerated.
- **R6.** Every fork feature still works (as spec 010 R4).

## Acceptance criteria

- [x] AC1 `cargo test --locked` (herdr-shell, herdr-app, notices, gpui-pre's scene
  tests) passes on linux-desktop; the Mac as before (its clipboard test aside, which
  upstream's clipboard fix may cure). (linux-desktop on 8772697: herdr-shell 755,
  herdr-app 792 and the integration tests, notices included, `scripts/test-base` 1857,
  the caret test included. mac-laptop on c16729d: herdr-app 790, herdr-shell 754; the
  clipboard test still fails there, and the notices file was then regenerated.)
- [x] AC2 `bun test scripts/docs.test.ts` and `bun scripts/docs.ts check` pass.
- [x] AC3 Sandbox: nested tabs (stack, switching, a chat's split chip), a chat's
  caret blinks, per-pane text size on one pane, a `.blood` file coloured, no errors.
  (Sandbox on 8772697: `pane.stack` through upstream's launch path, switching, the
  chip, `pane.font` on one pane, `.blood` coloured, no errors. The headless window is
  never active, so no caret is drawn there on any build; the caret was checked in the
  real window, AC4.)
- [x] AC4 Real window, mac-laptop: an idle chat costs no more CPU than before the
  merge (spec 006's measure), and the caret blinks. (CI build of 8772697, 2026-12-31:
  app CPU 3.9% over 60 s against 5.5% on the 0.1.20-ushineko.3 build just before,
  same windows, `top` every 2 s, this session the only one working; the operator saw
  the caret blink and settle.)
- [x] AC5 CI builds linux, macOS and Windows; `ci` fails no more than before (the
  advisories should clear). (8772697: `ushineko-builds` built all three; the macOS
  and Windows test jobs passed. `ci` fails as before in the kitchen-sink TypeScript
  guard on linux; of the advisories, p521 and RUSTSEC-2026-0724 cleared, and three
  remain, all in zbus 5.19.1, upstream's version: 0740 and 0741, on which upstream
  master's own `ci` fails too (run 52988251893, 2026-12-31), and 0752, which isn't in
  that run.)
