# Validation report: fork spec 011, upstream master (c42f0c0) merged

- **Spec**: ushineko/specs/011-merge-upstream-master.md
- **Date**: 2026-12-31
- **Status**: all criteria met. Spec COMPLETE.
- **Commits**: c16729d (merge), 8772697 (notices).

## Tests

- linux-desktop, 8772697: herdr-shell 755, herdr-app 792 and the integration tests,
  notices included; `scripts/test-base` (gpui-base) 1857, including the caret test
  rewritten on `animated_fills_shown` and `animation_present_due`; both docs checks.
- mac-laptop, c16729d: herdr-app 790, herdr-shell 754. The clipboard test
  `a_readonly_script_editor_remains_selectable` still fails there, as before; the
  notices file was then regenerated on linux-desktop.
- CI, 8772697: `ushineko-builds` built linux, macOS and Windows; `ci`'s macOS and
  Windows test jobs passed. `ci` failed in the kitchen-sink TypeScript guard on linux
  (as before) and in cargo-deny: p521 and RUSTSEC-2026-0724 cleared; 0740, 0741 and
  0752 remain, all zbus 5.19.1 (upstream's version; upstream master's own `ci` fails
  on 0740 and 0741, run 52988251893).
- Sandbox (linux-desktop): `pane.stack` through upstream's launch path, switching,
  the chat's chip, `pane.font` on one pane, `.blood` coloured, no errors. The headless
  window is never active, so it draws no caret on any build.
- Real window, mac-laptop (CI build of 8772697): app CPU 3.9% over 60 s against 5.5%
  on the 0.1.20-ushineko.3 build before it (`top -pid` every 2 s, same windows, one
  agent session working). The operator saw the caret blink and settle, and the
  update modes in Settings › Updates.

## Code

Each overlap is upstream's code with the fork's behaviour rebuilt on it:

- `src/mods.rs`: upstream's string-keyed revisions and `LiveReads`; `nextChange`
  reports `shared\0<k>` as `shared`; scrolls bump `panes.scroll` (the one departure,
  so `nextChange(["panes"])` doesn't wake on every scroll).
- Caret: the fork's blink list is gone. `TimedTransformation` gained `Easing::Step`,
  a start, a settle time and `next_change_after()`; the window schedules a present at
  the next step, and stepped animations don't request frames.
- `src/terminal.rs`: upstream's row cache, keyed with each pane's text size.
- `src/window.rs`: `pane.stack` launches through upstream's
  `prepare_launch`/`commit_launch` (`LaunchTarget::Stack`); upstream's folder
  re-check with the fork's HEAD watch (`stale`).

## Security

- Dependencies from upstream's lock plus yaml-rust2 (arraydeque, hashlink) for
  syntect's `yaml-load`, all MIT/Apache-2.0; THIRD-PARTY-NOTICES regenerated.
- gitleaks (linux-desktop) over every file changed since 77a71da (120 files): no leaks.

## Release safety

- Rollback: `git revert -m 1 c16729d` and the notices commit; spec 010's merge is
  independent of it.
