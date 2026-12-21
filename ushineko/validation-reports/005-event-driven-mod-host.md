# Validation report — spec 005, event-driven mod host

Status: in progress. R0–R7 implemented and unit-tested on mac-laptop (2026-12-21). Not yet seen in a real window; linux-desktop and win-vm not run.

## R0 — baseline (mac-laptop, fork 0.1.20-ushineko.2)

Idle as far as possible. The one terminal printing was the agent session doing
this work; Claude Code's spinner redraws while it works, so the agent can't measure
a truly idle app from inside it.

- `top`, 7 × 3 s: the app used **48.0%** on average (47.3–51.7).
- `sample`, 10 s, main thread: 3,121 samples in total, 296 of them waiting in the run loop.
  The main thread was busy about 90% of the time.

| Where the main thread spent its samples | Samples | Share |
|---|---|---|
| QuickJS scheduler resuming mod tasks (`engine::quickjs::scheduler::schedule`) | 866 | 28% |
| … of which: host calls from JS (`RustFunction`); data built for JS (`host_modules::into_js`) | 189; 109 | |
| prepaint / paint of mod views (`Div::prepaint`, `ScriptView` draw) | ~813 | 26% |
| `ScriptView::render` (a mod's render function) | 183 | 6% |
| `flush_documents` | 4 | 0.1% |
| `terminals_listed` / `tend_terminals` | 3 | 0.1% |
| `publish_*` | 1 | 0% |
| `CAMetalLayer nextDrawable` | 4 | 0.1% |

**Finding.** The two host loops cost almost nothing, under 0.3% of the main
thread's samples. The idle cost comes from mod tasks (timers and loops in mods)
and from drawing what they change. So R5 and R6 buy no CPU directly. They are in
scope for D2/D3 (a host with no polling) and so that mods that wait on R1/R2 are
woken at once rather than at the next 400 or 500 ms tick. AC6 (no higher than
baseline) is the right bar for them. The CPU saving belongs to herdr-mods spec 039
and to the other mods with timers: nested-tabs (about 4 points) and spaces-bar
(about 3), measured 2026-12-20.

## R0 — inventory of the polling loops

### `poll()`, every 400 ms (`src/window.rs` ~756, body ~4687)

| Duty | Depends on it | Event replacement |
|---|---|---|
| `flush_documents(false)` | mirror docs (`mirror_sync`): writes the model's document when it differs from the last one written; retries a slot that became `ready()` | Already called after model changes (~900, ~2744, ~3252, ~3434, ~5450). Add calls where a slot becomes ready (reply received, drag ended) and at model mutations not yet covered. **Open:** list the mutations not routed through those calls. |
| `update_label()` / `update::status()` | update badge, settings screen | a notification (channel or callback) from `crate::update` when `READY` or status changes |
| `bench::note_mods(read_metrics())` | bench only | record at the end of a mod run or refresh |
| every 25th poll (10 s): `observe()` telemetry | telemetry | on window activation and on model change, throttled at the source (one-shot) |
| no file events, or every 25th poll: `reload_config`, `check_layout_file`, `sync_folders` | config, layout, folders | file events (`file_events`) already cover these. Without file events, report the error (R5). **Open:** when is `file_events` `None`? |
| overlay expiry | toasts | one-shot timer per overlay with `expires` |
| `window.is_window_active()` change → `sync` / `looked.clear()` / `publish_window` | mods' `appWindow()`, seen state, alerts' `looking` | `cx.observe_window_activation` |
| `is_dark(window.appearance())` change → `apply_look` | system theme | `observe_window_appearance` |

### Core-event drain, every 500 ms (`src/window.rs` ~849–902)

| Duty | Event replacement |
|---|---|
| `events.try_recv()` drain (`async_channel::Receiver<Stream>`) | `events.recv().await`, then drain for 16 ms (R6) |
| re-subscribe after the stream closes | at once on close |
| `machine.list` every 5th tick (2.5 s), or after terminal events | **Open (R7):** after events only, or a herdr-core `machine` event |
| `terminals_listed` (with events) or **`tend_terminals(false)` (every tick, with no events)** | see below |
| `sync` when documents changed; `flush_documents(refresh)` | follows the events |
| `fit_hidden_tabs`: sizes hidden tabs' terminals once the window is "the same at two ticks" | on window bounds or cell change: a one-shot settle timer |

`tend_terminals(false)` is called every 500 ms even when nothing arrived. It:
- reconciles labels and works out `looking`, which is visible and window-active, for alerts and `set_word`;
- calls `reattach_if_needed` on every terminal, retrying lost or ended streams;
- `tell_term`s each view, and `track_folders`.

With no tick, each of these needs a trigger:
- `looking`: a visibility change (tab switch, `sync`) or window activation;
- reattach: the stream's own end or lost event, with a one-shot retry back-off;
- the rest: model change.

**Open:** whether `tell_term` or `track_folders` depend on time.

## R2 — `nextChange()` (2026-12-21)

**Changes**
- `src/mods.rs`:
  - one `bump(key)` for every revision bump, which wakes waiting `nextChange()` calls;
  - `LiveReads` keeps a second revision map for `nextChange()`, apart from render's;
  - `take_changes`, `wake_changes` and `next_change`;
  - `shared()` records a read of `"shared"`, and `set_shared` bumps it;
  - the host export is `cancellable_async_function("nextChange", [])`.
- `defaults/herdr.d.ts` and `api/herdr.d.ts` (regenerated with `just api-update`),
  and `defaults/AGENTS.md`.
- Test stubs: `src/mods/render_tests.rs`, `tests/kitchen_sink.rs` and the
  kitchen-sink fixture.

**Tests** (mac-laptop, Rust 1.97, Zig 0.16.0)

New tests in `mods::tests`:
- `next_change_resolves_on_read_keys_only`: an unread key and an equal publish
  don't wake it; a read key does; a change is returned at once when no call is
  waiting; two pending calls get the same keys; a cancelled call is reclaimed.
- `next_change_does_not_steal_a_pending_render`.
- `next_change_wakes_on_shared_after_shared_was_read`.

Results:
- `cargo test --locked -p herdr-app`: 733 + 8 passed, 0 failed.
- `cargo test --locked -p herdr-shell`: one failure, which is not caused by this change:
  `tests::render::a_readonly_script_editor_remains_selectable` also fails with
  this change stashed (run twice).
- `cargo clippy -p herdr-app`: no warnings in `src/mods.rs`.
- linux-desktop and win-vm: not run yet.

**Security:** no new dependencies; no input from outside the process is
parsed; no secrets.

**Not yet seen in a real window.** That needs this build installed, which
restarts Herdr.

**Known:** `"panes"` also moves on a pane's scroll metrics
(`TerminalEvent::ScrollChanged` → `panes_scrolled`), so a copy that has read
`panes()` wakes when a terminal it shows scrolls. Render already re-runs on it
today. A mod that only needs focus can read `focused()` instead.

## R1 — `watchTerminal(address)` (2026-12-21)

**Changes**
- `src/mods.rs`:
  - `TermWatch` per (copy, terminal), and `WATCH_INTERVAL` (150 ms);
  - `note_terminal_output`, `terminal_watch_due` and `watch_terminal`: pure state
    changes that take `now` and return the timer delays to set;
  - `schedule_terminal_watch`, which sets one-shot timers through `App::spawn`;
  - `terminal_output`, which the view calls;
  - the host export, which checks for a view first.
- `src/terminal.rs` `ingest`: calls `mods::terminal_output` after data or a
  resize, on screen or not. It returns at once when nothing is watched.
- Docs: `herdr.d.ts` (and `api/`) and `AGENTS.md`. Stubs: render tests and the
  kitchen sink.

**Deviation from the spec as first written:** it wakes on output, not on a
damage check. The reason is in R1 (`shows_change` runs only on screen, and
captures the render state).

**Tests** (mac-laptop)

New tests:
- `watch_terminal_wakes_on_output_and_paces_wakes`:
  - another terminal's output doesn't wake it;
  - output wakes it at once;
  - output 50 ms after a wake is deferred to 150 ms, with one timer for further output;
  - output while nothing waits is returned once by the next call.
- `watch_terminal_drops_cancelled_calls_and_unloaded_copies`.

Results:
- `cargo test --locked -p herdr-app`: 735 + 8 passed, 0 failed.
- clippy: no warnings in `src/mods.rs`. The one in `src/terminal.rs` (line 189,
  `type_complexity`) was there before this change.

**Not tested by unit tests:** the no-view rejection, and the timer firing in a
running app. Both need an `App` with panes; to check in a real window.

## R3 — `readTerminal(address, { lines })` (2026-12-21)

**Changes**
- `src/mods.rs`:
  - a thread-local `CORE`, set by `set_core`;
  - `read_terminal_params`, which checks `lines`;
  - the host export, which runs `core.call("terminal.read")` on the background
    executor.
- `src/window.rs` `note_core`, which runs at start and on reconnect, calls
  `mods::set_core`.
- Docs: `herdr.d.ts` (and `api/`) and `AGENTS.md`. Stubs: render tests and the
  kitchen sink (the fixture calls it).

**Result shape:** the RPC's own object, not `hc read`'s printed text (see R3).
ushi-naruse reads `.text`.

**Tests** (mac-laptop)
- `read_terminal_params_default_and_check_lines`: lines defaults to 0; 80 is
  passed through; null counts as 0; negative and fractional values are rejected.
- `cargo test --locked -p herdr-app`: 736 + 8 passed, 0 failed.
- clippy: no warnings in the lines changed. The `src/window.rs` warnings at 917,
  1478, 2787, 2851, 2907, 2956, 2977 and 4050 were there before.

**Not tested by unit tests:** the call against a live core. To check in a real
window: compare its `text` with `hc read` for the same terminal.

## R6 and R7 — the core-event loop (2026-12-21)

**Changes** (`src/window.rs`, unless noted)
- **The loop** waits on `first_of(events.recv(), core_woken.recv())`. After an
  event, `EVENT_BATCH` (16 ms) passes, then whatever else has arrived is drained
  as one batch.
- **Subscribe retry:** 0.5 s doubling to 30 s, or at once on a wake. `reconnected`
  sends `core_wake`.
- **`machine.list`** is asked when terminals or documents changed, after a
  subscribe, or after a wake (R7).
- **"Looking":** `sync` defers a `tend_terminals` when `looking()` (the shown
  terminals, and whether the window is in front) differs from `looking_at`,
  which `tend_terminals` records.
- **Reattach:** `src/terminal.rs` emits `TerminalEvent::Lost` on a lost stream or
  a failed attach. The window tends again after `REATTACH_AFTER` (500 ms).
- **Hidden tabs:** `HiddenFit::Seen` carries the time; `fit_hidden_tabs` runs in
  render, settles after `HIDDEN_FIT_SETTLE` (500 ms) and returns whether it is
  settling; render sets one timer. The block-bounds canvas requests a frame
  when a block's size changes.
- **Git branch:**
  - `folder_info` also asks `--absolute-git-dir`;
  - `FolderCheck` has `git_dir` and `stale` (it loses `at`);
  - `watch_head` watches local git folders, and `head_changed` filters for the
    folder's own `HEAD`;
  - `recheck` drops the 60 s fallback.

**Tests** (mac-laptop)
- New:
  - `first_of_takes_whichever_is_ready_and_prefers_the_left`, which includes an
    event beating a wake sent at the same time;
  - `only_the_watched_folders_own_head_counts`: `HEAD` counts; the folder itself
    counts as refresh-all; `logs/HEAD`, a worktree's `HEAD` and a ref don't.
- Changed:
  - `a_folder_is_asked_again_only_when_its_answer_could_have_changed` now covers
    `stale` instead of the timer;
  - `hidden_tabs_follow` backdates the settle instead of calling twice.
- `cargo test --locked -p herdr-app`: 738 + 8 passed, 0 failed.
- clippy: no new warnings. Those in `src/terminal.rs` (189, 1148, 2584 before
  the change) and in `src/window.rs` were there before.

**Not tested by unit tests:**
- the loop against a live core: an event applied without waiting 500 ms
  (AC2's last item). It needs a core fixture with a subscription; to check in a
  real window: an agent's status change shows within about 100 ms;
- a checkout in another app updating the branch;
- reattach after a lost stream.

## R5 — `poll()` (2026-12-21)

**Changes**
- `src/window.rs`: `poll()` is split into four handlers, `update_changed`,
  `close_expired_overlays` / `expire_overlays_later`, `activation_changed` and
  `appearance_changed`, which are driven by:
  - `update::watch()`;
  - a toast opening;
  - `observe_window_activation`;
  - `observe_window_appearance`.

  Also:
  - `sync` queues `flush_documents` and `observe()` once per turn (`flush_due`);
  - a finished document round flushes;
  - render feeds `bench::note_mods`;
  - a toast warns when file watching couldn't start;
  - the fields `polls`, plus new `expiry_at`, `flush_due` and `_observers`.
- `src/update.rs`: `watch()` and `changed()`. `changed()` is called after each
  change to `READY`, `CORE`, `CHECKED`, `CHECKING` and `RUNNING`.

**Timers left in `src/window.rs`** (`grep timer(`). Each runs once, after an
event or until a known time:
- file events batched for 80 ms after the first;
- core events batched for 16 ms (`EVENT_BATCH`);
- the subscribe retry (0.5 s doubling to 30 s);
- the core reconnect back-off (`reconnect_wait`), after the core closed;
- the reattach 500 ms after a lost stream;
- a toast's expiry;
- the hidden-tab settle (500 ms).

**Tests** (mac-laptop)
- `cargo test --locked -p herdr-app`: 738 + 8 passed, 0 failed.
- clippy: the 8 `src/window.rs` warnings are the ones there before (lines moved);
  none in `src/update.rs`.

**Not tested by unit tests:**
- toast expiry, update badge and dark-mode switch in a running app;
- what a missed file event would now leave unapplied (AC5 lists what to look at).

## R2 follow-up: key filter and scroll key (2026-12-21, for spec 039)

- `nextChange(keys?)` waits on the named keys only; unnamed changes stay
  pending for a call that names them.
- A pane's scroll bumps `"panes.scroll"`, not `"panes"`, so a mod that waits
  on `"panes"` isn't woken by every scroll. Render still sees scrolls: `read`
  of `panes` records both keys.
- New test: `next_change_waits_on_the_keys_named_only`.
- `cargo test --locked -p herdr-app`: 739 + 8 passed.

## R1 follow-up: wake on changed text only (2026-12-21, for spec 039)

- **Why:** measured with ushi-naruse moved onto the new APIs. Idle agents' terminals
  print all the time without changing their text, and the chats re-read their
  screens about 15 times a second.
- **Change:** `Vt::screen_signature` / `TerminalView::screen_signature` hash the
  rows in view. Each `TermWatch` keeps the hash from its copy's last wake (`seen`,
  set when the watch is first made), and `wake` drops output that leaves it the
  same. The hash is asked lazily, once per wake decision for all of a terminal's
  watchers (`once`).
- **New test:** `watch_terminal_ignores_output_that_leaves_the_screen_as_it_was`.
  The other watch tests take a "fresh" signature.
- `cargo test --locked -p herdr-app`: 740 + 8 passed. clippy: none in
  `src/mods.rs`; the `src/vt.rs` warnings were there before.

## Fix: crash at start with the same-text check (2026-12-21)

- **What happened:** 802d779 crashed at start on mac-laptop (SIGABRT, GPUI
  `double_lease_panic`). `TerminalView::ingest` called `mods::terminal_output`,
  which hashed the screen through `PANE_VIEWS`, reading the entity that was being
  updated. Herdr was down about 90 s, with three crash reports at
  15:47:17–15:47:44, until the fixed build was installed.
- **Fix:** the view passes its own hash (a closure over its `grid`).
  `screen_signature` through the entity stays for the timer and the host call,
  which run outside the view's update.
- **Test:** `terminal::tests::output_to_a_watched_view_wakes_its_watcher_without_leasing_it_twice`.
  It fails on the old path (checked by putting it back) and passes with the fix.
  `cargo test --locked -p herdr-app`: 741 + 8 passed.
- **Lesson:** a change on the output path needs a test that runs `ingest` with a
  watcher before it is installed.

## Next

R2 `nextChange()` first, the smallest piece. Then R1 `watchTerminal`, R3
`readTerminal`, then R6 and R5 (R6 before R5, as R5's open points depend on what
the drain feeds).
