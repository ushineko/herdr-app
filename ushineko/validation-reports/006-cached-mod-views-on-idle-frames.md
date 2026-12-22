# Validation report — 006 cached mod views on idle frames

Status: R0 done (2026-12-21, mac-laptop). R1: first fix dropped (below); R2–R3 not started.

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
- So the blinks happened with the Herdr window active and the chat's message box
  focused. An inactive window does not blink. `state.rs` ~994 only restarts the
  blink on activation, but GPUI already blurs on deactivation: `Window::draw`
  sends focus listeners an empty focus path for an inactive window
  (`vendor/gpui-pre/src/window.rs` ~4083), so the input's `on_blur` stops the
  blink. Checked on linux-desktop with a test that deactivates a test window and
  counts the input's notifies: none in 3 s, with no change to `state.rs`.
  (A first reading of `state.rs` alone said the blink went on in an inactive
  window; that was wrong.)

## R1 — first fix tried and dropped

"Stop the blink on deactivation" (2026-12-21) was dropped: the test above passes
without it, so it changes nothing. Not committed.

## R1 — why a blink lays out the whole chat (investigation, 2026-12-21)

- `Input` (`gpui-kit/.../input/input/mod.rs` `RenderOnce`) returns its
  `Entity<InputBaseState>`, so the input state is a child view: uncached, with a
  node in the dispatch tree.
- Each blink: `BlinkCursor` toggles `visible` and notifies. `InputBaseState`
  observes it and notifies (`state.rs` ~993). `App::notify` passes the input
  state's id to `WindowInvalidator::invalidate_view`. At the next draw,
  `Window::mark_view_dirty` puts that view and every ancestor view in
  `dirty_views` (`window.rs` ~2587, `view_path_reversed`). ushi-naruse's cached
  view is an ancestor, so its `prepaint_view` misses (`dirty`), and its whole
  subtree is laid out, prepainted and painted again.
- Ancestors have to be dirtied in GPUI's model. A reused view replays index ranges
  of the last frame (hitboxes, dispatch subtree, deferred draws, line layouts,
  scene operations: `reuse_prepaint` / `reuse_paint`, `window.rs` ~4555 / ~4622),
  and a child's output sits inside its ancestors' ranges. Giving the input its own
  cached view does not change that. Replaying a parent's range with one fresh
  child spliced in would change GPUI's core bookkeeping.
- **Present-only animation already exists in the vendored GPUI.**
  `Svg::with_timed_transformation` inserts a `MonochromeSprite` with a
  `SpriteAnimation`. `Scene::replay` carries it into reused ranges, and
  `Window::advance_scene_animations` sets its pose and alpha from the synced
  animation clock right before a present. When only animations need a frame, the
  frame loop (`window.rs` ~2110) presents without drawing: no layout, prepaint or
  paint. Spinners use it.
- The caret is a plain `paint_quad(fill(..))` in `InputElement::paint`
  (`element.rs` ~4631), drawn when `show_cursor` (focused, window active,
  `BlinkCursor::visible`).
- Pacing: animation frames are rate-limited by a minimum interval
  (`TimedTransformation::with_max_fps`, `frame_pacer.should_defer`, ~2013). They
  are not scheduled at a given time, so at 2 frames a second a step change would
  land up to one interval late, unevenly.

## R1 — cost of a frame in which every mod view is reused (2026-12-21, mac-laptop)

Detached, no agent working before or after. ushi-naruse's `main.js` was swapped for
a stub: an empty view (static), then the same with one `svg(...).spin(900)` (spin),
then static again. herdr-shell's spin layer draws the spinner from the mod's root
and wakes that root every 100 ms. The mod's content view and every other mod view
are reused in those frames: over 31 s of the spin state the trace shows 235 frames,
`root:ushi-naruse` notified 225 times, and 16 misses, all from other mods' own
updates and one refresh.

| State | Herdr % | Frames/s |
|---|---|---|
| static | 4.0 | 0.9 |
| spin | 8.4 | 9.0 |
| static | 4.3 | 2.4 |

(8.4 − 4.15) / (9.0 − 1.65) ≈ **0.6 points of app CPU per frame a second**, for a
frame where all mod views are reused (draw with reuse, plus present).

For comparison, the blink frames in the R0 trace (about 1.9 a second) cost about
3.8 points against the stub, about 2 points per frame a second. So roughly 0.6
of that is the frame itself and 1.4 is laying the chat out again.

Consequence for R1: a caret drawn outside the cached views, as spinners are, would
still cost about 1.2 points at 2 frames a second, over AC3's 1 point. Whether a
present-only frame (no draw) is much cheaper than 0.6 is not measured yet.

## R1 — draw against present in a reused-view frame (2026-12-21, mac-laptop)

Detached, no agent working before or after. `sample Herdr 10` with ushi-naruse
swapped for the static stub, then for the spinner stub (as above). Main thread,
outermost frames only:

| | Samples | `Window::draw` | `Window::present` | Waiting (`mach_msg2_trap`) | QuickJS |
|---|---|---|---|---|---|
| static | 6,083 | 16 (0.3%) | 1 (0.0%) | 5,751 | 314 |
| spin | 4,878 | 183 (3.8%) | 29 (0.6%) | 4,329 | 294 |

The spinner's extra main-thread time is about 3.5% in `draw` and 0.6% in
`present`. So presenting is about 14% of a reused-view frame on the main thread.
`present` includes the Metal renderer (29 samples under `MetalRenderer`). The GPU
and WindowServer are not counted here.

From 0.6 points per frame a second, a present-only frame would cost about 0.1, so a
caret blinking twice a second on present-only frames would cost about 0.2 points of
app CPU. That would meet AC3 (at most 1 point), measured against the stub.
