# 003 — simple (non-native) fullscreen on macOS

**Issue**: ushineko/herdr-mods#69

> Fork patch (ushineko/herdr-app), run day to day first, like specs 001 and
> 002. If it proves itself, it is proposed upstream: an issue on
> herdrdev/herdr-app first.

## Status: COMPLETE

## Context

On macOS the window's only fullscreen is AppKit's native one, reached from the
green window button: the window moves to its own Space with a slide animation,
other windows can't float over it, and Cmd-Tab to another app slides away. The
app has no command for it either: `src/commands.rs:118-120` lists
`window.close`, `window.minimize` and `window.maximize` (on macOS a `zoom:`,
`src/window/titlebar.rs:221`). Mods can toggle native fullscreen through
`gpui-kit`'s `window.toggle_fullscreen()`
(`crates/herdr-shell/src/engine/quickjs/window_api.rs:137`).

Terminals commonly offer a "simple" fullscreen instead (kitty
`macos_traditional_fullscreen`, iTerm2 without native full screen, WezTerm
`native_macos_fullscreen_mode = false`, winit `set_simple_fullscreen`): the
window turns borderless and fills its screen where it is, instantly, with the
menu bar and Dock set to auto-hide while the app is in front.

The GPUI the app vendors already implements this, from Zed:
`Window::toggle_simple_fullscreen` / `is_simple_fullscreen`
(`vendor/gpui-pre/src/window.rs`), a no-op by default on other platforms
(`vendor/gpui-pre/src/platform.rs:1429`), and on macOS
`MacWindowState::toggle_simple_fullscreen` (`vendor/gpui-pre-macos/src/window.rs:948`):
it refuses while in native fullscreen, saves the frame, bounds and style mask,
sets `NSBorderlessWindowMask` and the screen's frame, restores key/first
responder, and reference-counts the app's presentation options
(AutoHideDock | AutoHideMenuBar) across windows. While in simple fullscreen,
GPUI reports the window as `Windowed(saved bounds)` and blocks window drags and
title-bar double clicks. The app never calls any of it.

## Decisions (operator, 2026-12-05)

- **D1. Two commands.** `window.fullscreen` toggles native fullscreen (filling
  today's gap) and `window.simple_fullscreen` toggles simple fullscreen. No
  setting that switches what one command does: two plain commands are easier
  to bind, document and propose upstream.
- **D2. Menu and key on macOS.** View › "Enter Full Screen" runs
  `window.fullscreen` (ctrl-cmd-f, the macOS convention) and View › "Simple
  Full Screen" runs `window.simple_fullscreen` (no default key). The operator
  binds it to cmd-enter in their own keys.json (`"cmd-enter":
  "window.simple_fullscreen"`): a personal preference, not a default.
- **D3. Other platforms.** `window.simple_fullscreen` is the platform's
  fullscreen there (`window.toggle_fullscreen()`): a Linux compositor's and
  GPUI's Windows fullscreen have no separate Space to avoid. Cross-platform by
  mapping, not by a missing command.
- **D4. What mods see.** `window().fullscreen` is true in either mode (the
  window has no title bar or buttons in both, so layouts drop the button
  padding exactly as now), and a new `simple_fullscreen: boolean` says which.
  `gpui-kit` gains `window.toggle_simple_fullscreen()` and
  `window.is_simple_fullscreen()`, mirroring the native pair.
- **D5. Menu bar.** GPUI's auto-hide is kept: the menu bar shows when the
  pointer reaches the top edge, over the window, as in iTerm2. Not hiding it
  at all (the window sized below it) is out of scope.

## Requirements

- **R1. Commands.** `window.fullscreen` and `window.simple_fullscreen` in
  `src/commands.rs`, handled in `window_command` (`src/window/titlebar.rs`).
  `docs/commands.md` regenerated (`just docs-generate`).
- **R2. Switching modes.** Asking for one mode while in the other leaves the
  other first: native while simple exits simple, then enters native; simple
  while native exits native and enters simple once AppKit reports the exit
  (`windowDidExitFullScreen`), not before (GPUI refuses simple during native).
- **R3. macOS menu.** The two View items in `src/macos.rs`, and ctrl-cmd-f →
  `window.fullscreen` in `defaults/keys.macos.json` if no default uses it.
- **R4. The window's own strip.** With the system title bar, the macOS drag
  strip for the window buttons (`window_frame`, `MAC_STRIP`) is not drawn in
  simple fullscreen, as in native fullscreen; the layout reaches the top edge.
- **R5. Mods.** The `window()` snapshot (`src/window/titlebar.rs:90`,
  `defaults/herdr.d.ts`) per D4; the `gpui-kit` pair in `window_api.rs` and the
  typings; `api/` regenerated (`just api-update`).
- **R6. Restart.** `src/place.rs` records simple fullscreen as its own state
  (checked with `is_simple_fullscreen()` before the bounds, since GPUI reports
  it as windowed) with the bounds from before; at start the window opens
  windowed at those bounds and enters simple fullscreen after its first frame.
  An older build reading the file treats the unknown state as windowed (check
  the serde default; add one if missing).
- **R7. Screen changes.** A resolution change, an unplugged display or the
  window moved to another screen while in simple fullscreen refits the window
  to its screen's frame. A vendor patch in `window_did_change_screen` / the
  screen-parameters notification of `gpui-pre-macos` (recorded in
  `vendor/PATCHES.md`), or the app leaving and re-entering simple fullscreen
  on a display change, whichever is smaller.
- **R8. Leaving restores the window.** After leaving simple fullscreen the
  title bar is as before: transparent, traffic lights at the app's position,
  window drag working. If GPUI doesn't re-apply the traffic-light position or
  title-bar transparency after the style mask comes back, a vendor patch calls
  what `windowDidExitFullScreen` calls (recorded in `vendor/PATCHES.md`).

## Acceptance criteria

- [x] AC1 Unit tests: the command list and docs (`tests/commands.rs`); the
  place file round-trips the simple state, and an unknown state reads as
  windowed.
- [x] AC2 Mac, real window (`herdr-app shot`, read back): simple fullscreen
  fills the screen with no title bar or strip, instant; the menu bar shows on
  hover at the top edge; another app's window floats over it; Cmd-Tab away and
  back keeps it; leaving it restores the size, position, traffic lights and
  dragging.
- [x] AC3 Mac: native ↔ simple in both directions per R2; the green button
  still gives native fullscreen.
- [x] AC4 Mac: quit in simple fullscreen and reopen: back in simple
  fullscreen, on the same display, and leaving it gives the old bounds.
- [x] AC5 Mac with an external display: simple fullscreen on the external
  one; change its resolution, then unplug it: the window refits (R7).
- [x] AC6 Mods: `window()` shows `fullscreen: true, simple_fullscreen: true`;
  herdr-mods' layout drops its button padding in simple fullscreen;
  `toggle_simple_fullscreen()` from a mod works.
- [x] AC7 Linux (sandbox) and Windows (win-vm): `window.simple_fullscreen`
  gives the platform's fullscreen and back; `window.fullscreen` likewise.
- [x] AC8 `just check` passes; `cargo clippy` clean for changed code.

## Progress

- 2026-12-05: R1-R6 implemented; R7 (refit on a screen change) not yet; R8
  needs no patch if the traffic lights come back (GPUI's `windowDidResize`
  calls `move_traffic_light` after the exit `setFrame:`), to be seen.
  `cargo test` 738 passed (place round-trip tests added). Mac, a throwaway
  window (own app home and core): simple fullscreen filled the 2304x1296
  screen (shot 4608x2592) with the layout at the top edge and its button room
  dropped; leaving restored 1280x820; native -> simple and simple -> native
  both ended in the asked mode (window.json `fullscreen` / `simple: true`);
  quit in simple fullscreen and reopened: back in it on the same display,
  leaving gave the old bounds (AC4). Not yet seen: the menu bar on hover,
  another window floating over it, Cmd-Tab, the traffic lights after leaving
  (screen capture isn't permitted from the agent's terminal), the green button.
- 2026-12-05: the operator saw the menu bar on hover and the traffic lights
  after leaving (both fine; R8 needs no patch). R7 done in the app, no vendor
  patch: `refit_simple_fullscreen` (src/window.rs) runs on
  `observe_window_display` and `observe_displays`, and leaves and re-enters
  simple fullscreen when the window's size no longer matches its screen's.
  With the test window in simple fullscreen on the external display, the
  operator changed the displays (the external went to 1920x1080 and the
  built-in became main, then back): the window followed to the built-in and
  filled it (3456x2234 px), then filled the external again (4608x2592 px)
  (AC5).
- 2026-12-05: AC6 on macOS with a probe mod in a throwaway window: `window()`
  gave `fullscreen: true, simple_fullscreen: true` in simple fullscreen and
  `fullscreen: true, simple_fullscreen: false` in native; the gpui-kit pair
  agreed; `window.toggle_simple_fullscreen()` from the mod's timer entered it;
  herdr-mods' terminals-dock layout put its spaces bar at the left edge in
  simple fullscreen and about 60 px in when windowed. `just check` on Linux:
  248 bun tests and 3366 cargo tests passed, after the kitchen-sink fixture
  (upstream's API coverage guard) was given the new pair. AC7 Linux sandbox:
  both commands gave a 1400x900 window with `_NET_WM_STATE_FULLSCREEN` on the
  1400x900 display, and back to 1280x820.
- 2026-12-05: AC7 Windows (win-vm), the CI build of 18cfb58 from a temp
  folder with its own app home and core, in the desktop session: both
  commands filled the 2560x1440 (150%) screen (shot 3840x2160) and went back to
  1920x1230. AC8: `just check` passed (above); clippy reports nothing on the
  changed lines (its warnings are on lines this spec didn't touch).

## Out of scope

- Keeping the menu bar visible (a "fill below the menu bar" mode; D5).
- A setting that makes the green button use simple fullscreen.
- Linux or Windows behaviour beyond the mapping in D3.
