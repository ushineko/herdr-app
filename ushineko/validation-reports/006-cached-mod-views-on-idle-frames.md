# Validation report — 006 cached mod views on idle frames

Status: COMPLETE (2026-12-22). AC1–AC4 met.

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

## R1 — built (2026-12-21)

**GPUI (`vendor/gpui-pre`):**
- `scene.rs`:
  - `Blink`, a public schedule: shown for `first` from `started_at`, then hidden
    and shown in turn for `interval` each, and shown for good after
    `steady_after`. It has `is_visible_at(now)` and `next_change_after(now)`.
  - `Scene::insert_blinking_quad` records a `PaintOperation::Blink` next to the
    quad, so `Scene::replay` (a reused cached view) carries it.
  - `finish` finds each blink's quad again after sorting, by bounds and mask.
  - `advance_blinks(now)` hides a quad by giving it an empty content mask.
  - `next_blink_change(now)`.
  - The `Quad` GPU struct is unchanged, so no shader changes on any platform.
- `window.rs`:
  - `Window::paint_blinking_quad` (shares `scene_quad` with `paint_quad`).
  - `advance_scene_animations` also advances blinks.
  - `schedule_blink_present` keeps one one-shot timer, for the next change. It
    sets `needs_present` and wakes the platform, so the frame loop's
    present-only branch shows the change with no draw.
  - It is rescheduled after every draw and every present.
- Test hooks (`test-support`): `Window::blink_present_due`,
  `Window::blinking_quads_shown`, and `VisualTestContext::simulate_frame_request`.

**Input (`vendor/gpui-kit`):**
- `BlinkCursor::painted` keeps no timer:
  - `blink()` returns the schedule from the last focus, edit or move, with the
    same phases as the timer: the typing pause, the policy's interval and idle
    timeout, and a policy change mid-blink (new phase, same idle deadline, what
    is left of the pause).
  - start, pause and stop notify; a blink does not.
- `InputBaseState` uses it. `InputElement::paint` paints the caret with
  `paint_blinking_quad`. `show_cursor` means "focused, active, and the cursor is
  running".
- The OTP input keeps the timer cursor: its caret is an element, not a painted
  quad.

**Tests (gpui-base, run with `scripts/test-base` on linux-desktop):**
- `painted_cursor_blinks_on_the_timer_cursors_phases_without_notifying`: one
  script (focus, typing, a policy change during the typing pause, idle, blur,
  focus) runs on a timer cursor and a painted cursor side by side, under four
  policies (default, two idle timeouts, steady). The caret matches every 50 ms,
  and the painted cursor notifies only on those actions. It found one difference
  while being written (the timer clears the typing pause when its policy had
  nothing to schedule), which is now matched.
- `test_a_blink_presents_without_rendering_the_cached_view_around_the_input`: an
  input inside a cached view, focused, presented through frame requests.
  - Six changes in a row show and hide the caret, each a present at its due time.
  - The cached view renders 0 times and the input notifies 0 times.
  - A frame drawn for the root reuses the cached view, and the replayed caret is
    still blinking.
  - Blurring the window leaves no caret and no present due.

  With the input switched back to the timer cursor, it fails: the cached view
  rendered 9 times.
- GPUI's own test suite does not build in this repo (it expects upstream's fonts
  and `util_macros`), so the GPUI changes are tested from gpui-base.
- Results:
  - linux-desktop, full `scripts/test-base`: 1857 passed, 0 failed.
  - mac-laptop, `cargo test --locked -p herdr-app -p herdr-shell`: herdr-app all
    pass. herdr-shell 742 passed, 1 failed: `a_readonly_script_editor_remains_selectable`,
    which failed before this work (it presses ctrl-c, which is not copy on macOS).
  - mac-laptop, `cargo build --release --locked`: builds.
  - Windows: the fork CI on 1d536cb (run 51017114548), job `platform-tests
    (windows-2022)`, passed: `cargo test --locked -p herdr-app`, every test
    target except `shot_pixels`, plus the binaries. It stands in for win-vm
    (operator, 2026-12-22). The same run passed on ubuntu-22.04 and macos-15.
    Its `dependencies` job (cargo-deny) fails on advisories for `p521` and
    serde_json, and with it the summary job `test`. Both failed the same way on
    the commit before R1.

## R1 — AC3 measured (2026-12-22, mac-laptop)

The R1 release build installed, Herdr restarted without `HERDR_APP_CACHE_TRACE`,
a chat's message box focused and the window in front. Detached, as in herdr-mods
spec 039: 0 agents working before and after.

**Main thread, 10 s `sample` with the real ushi-naruse,** against the static stub's
sample from the earlier R1 section (no caret):

| | Samples | `Window::draw` | `Window::present` | Waiting | QuickJS |
|---|---|---|---|---|---|
| ushi-naruse, caret blinking | 5,686 | 14 | 6 | 5,406 | 255 |
| static stub | 6,083 | 16 | 1 | 5,751 | 314 |

Drawing is at the stub's level, and presenting goes up by a few samples: the
blinks are present-only frames.

**App CPU, `top` over 7 samples of 3 s per state:**

| State | Herdr % | WindowServer % |
|---|---|---|
| ushi-naruse | 4.8 | 48.8 |
| no-op stub | 4.2 | 48.3 |
| no-op stub | 4.8 | 49.9 |
| ushi-naruse | 4.7 | 48.4 |

ushi-naruse 4.75 against the stub's 4.5: about **0.25 points** (it was 3.8 before
R1). AC3 met.

Two earlier runs that night are not counted:
- 01:03, 40 s after the restart: 0.5 points, but the message box may not have been
  focused yet.
- 01:34: the operator unplugged a mirrored display during the run (Herdr's first
  reading 8.3%, WindowServer down 12 points over the run).

## R2, R3 and AC4 (2026-12-22)

- **R2, no behaviour change:**
  - views still redraw when their data changes: a blink is the only thing drawn
    differently;
  - the input's caret phases match the timer cursor's under four policies (test);
  - the gpui-base, herdr-app and herdr-shell suites pass as above;
  - the operator checked the real window (AC4).
- **R3:** nothing for mods to change. The caret is drawn inside the input, so
  `defaults/AGENTS.md` is unchanged.
- **AC4:** the operator checked these on mac-laptop with the R1 build, and they
  look as before: typing in a chat with the caret blinking, selecting text,
  hovering buttons, scrolling a chat, and a spinner while an agent works.
- **linux-desktop:** the R1 CI build is installed. Its two sessions pick it up
  when reopened.

**Security:** no new dependencies; no input from outside the process is parsed;
no secrets. **Rollback:** revert the fork commits from 1d536cb on and run
`ushineko/install-build`.
