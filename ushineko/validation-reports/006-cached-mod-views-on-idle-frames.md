# Validation report — 006 cached mod views on idle frames

Status: R0 done (2026-12-21, mac-laptop). R1–R3 not started.

## R0 — instrumentation

`vendor/gpui-pre/src/cache_trace.rs`, active only when `HERDR_APP_CACHE_TRACE=<file>`
is set. With the variable unset every hook is one check of a `OnceLock` flag.

Hooks:
- `prepaint_view` (`view.rs`) records a reuse or a miss for each cached view. A miss
  has its reason: `first`, `bounds`, `mask`, `text_style`, `opacity`, `dirty` or
  `refresh`.
- `mark_view_dirty` (`window.rs`) records which view was dirtied, and by which entity.
- `App::notify` and `Context::notify` record which entities notified, by type name.
- `Window::draw` counts frames and, once a second, appends a JSON line with the
  counts.
- herdr-app (`src/window.rs`) labels each mod's root and content view
  `root:<mod>` / `mod:<mod>`.

## R0 — idle trace

Collected detached: 30 s settle, then started once no agent was working, then 61 s.
Agents working before and after: 0 / 0.

**Frames:** 133 in 61 s (2.2 a second).

| Mod view | Reused | Missed (all `dirty`) | Dirtied by |
|---|---|---|---|
| ushi-naruse | 16 | 117 | `InputBaseState` 116, itself 1 |
| terminals-bar-proc | 126 | 7 | itself |
| nav | 126 | 7 | itself |
| git | 128 | 5 | itself |
| hayami | 130 | 3 | itself |
| nested-tabs, spaces-bar, dock-tabs, dock-follow | 132 | 1 each | itself |

**What notified:** `BlinkCursor` 116 and `InputBaseState` 116, then the mods'
own views: terminals-bar-proc 7, nav 7, git 5, hayami 3, the other four (and
ushi-naruse) 1 each.

No miss was caused by bounds, mask, text style, opacity or a refresh.

## R0 — finding

The suspect "a text box's blinking cursor" is the cause, and it causes the frames
too.

- The focused chat's message box (`InputBaseState`, `vendor/gpui-kit`) toggles its
  caret every 500 ms. Its `BlinkCursor` notifies, the input observes it and
  notifies, and the input is drawn inside ushi-naruse's view, so that view is
  dirtied and laid out again (with its `SizeObserver` pass).
- 116 of the 133 frames are blink frames. The other mods account for about 25 frames
  a minute between them.
- `state.rs` ~994 says "Blink the cursor when the window is active, pause when it's
  not", but the code only restarts the blink on activation. It does not stop it on
  deactivation. `show_cursor` draws no caret in an inactive window, so in an
  inactive window each blink lays the chat out again and changes nothing on
  screen. Whether the window was active during the trace was not recorded.
