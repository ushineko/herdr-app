# 013 — `herdr-app ls --api`: what mods read

> Fork patch (ushineko/herdr-app). For herdr-mods' web host (its spec 052, issue #93
> there): running the desktop's bar mods (spaces-bar, terminals-bar-proc, dock-tabs)
> in a browser, with the window's real state.

## Status: COMPLETE

## Context

herdr-mods' web host runs mods in a browser through a shim of the `herdr` module. Its
bar mods read `spaces()` (each tab's status, index, settled state), `panes()` (each
pane's program, with its icon, and its nested-tab stack), `agents()` and
`terminals()`, and draw in `theme()` colours at `settings()` sizes. A client outside
the window gets only `herdr-app ls` (spaces, tabs and terminals, spec 012) and
`herdr-app status`: rebuilding the rest from them would guess (a tab's status roll-up,
the panel colours derived from a theme file).

## Requirements

- R1 `herdr-app ls --api` prints one JSON object: `spaces`, `panes`, `agents`,
  `terminals`, `focused`, `machines`, `window`, `layout`, `layout_options` as the
  window's mods read them (the same values `spaces()`, `panes()`, ... return), and
  `theme`, `settings` and `keys` (as `theme()`, `settings()` and `keys()`).
- R2 Pane scroll metrics and program backgrounds, which change with output, are left
  out (`panes()` adds them at read time).
- R3 `herdr-app ls` without the flag is unchanged.

## Acceptance criteria

- [x] `herdr-app ls --api` in a running window prints the nine values and `theme`,
      `settings`, `keys`; `spaces` and `panes` match what a mod reads. (2027-01-01, both
      linux-desktop windows on the CI build of 8f53f2c: twelve keys; herdr-mods' web
      host runs the window's spaces-bar, terminals-bar-proc and dock-tabs on them, and
      they draw what the window's copies draw.)
- [x] `herdr-app ls` prints what it did before. (`recent`, `spaces`.)
- [x] A unit test: the value holds what was published, and `theme`, `settings`,
      `keys`. (`mods::tests::api_state_is_what_mods_read`; the binary's 791 tests pass
      on mac-laptop.)
- [x] CI's builds pass for Linux, macOS and Windows. (`ushineko-builds` passed; `ci`
      fails cargo-deny's advisories and the Bun API-coverage test, as it did before this
      change.)

## Test strategy

- Unit: `mods::tests::api_state_is_what_mods_read`.
- Real window: the CI build in both linux-desktop windows, `herdr-app ls --api` read
  by herdr-mods' bridge.
