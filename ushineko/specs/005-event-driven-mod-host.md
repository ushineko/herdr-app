# 005 — Event-driven mod host: watchTerminal, nextChange, no polling loops

**Issue**: ushineko/herdr-mods#78 (for ushineko/herdr-mods#77)

> Fork patch (ushineko/herdr-app), run day to day first, like specs 001–004.
> If it proves itself, it is proposed upstream: an issue on herdrdev/herdr-app
> first.

## Status: INCOMPLETE

## Context

The herdr-mods chat, ushi-naruse, polls to learn what changed. A 2 s `check()` timer
starts `hc read` and `test -e` processes, and a 300 ms `focusInput()` timer
rebuilds `panes()`. With every chat idle, the mod cost about 10 points of the app's
CPU on mac-laptop (2026-12-20, herdr-mods#77). The operator decided on 2026-12-21
that ushi-naruse becomes fork-only and fully event-driven. That includes the app's
own polling loops that it depends on.

What the host already does (read at HEAD 3de028e):

- **Live reads re-render.** A copy's first read of a snapshot key records the
  key's revision (`src/mods.rs` `reader`/`read`, ~909–977). `publish_changed`
  bumps `REVISIONS[key]` only when the value changed (`src/mods.rs` ~759), and
  `refresh_snapshot_mods` invalidates the copies that read it
  (`src/window.rs` ~2127). Pane focus (`publish_model`), agent status
  (`terminals_listed` / `tend_terminals`) and `setShared` all get there. A
  refresh only invalidates, though, so a copy that isn't drawn may not run
  render until it is shown (inferred, not verified).
- **Awaitable host calls exist.** `nextCommand` (`src/mods.rs` ~1623) uses an
  unbounded per-copy channel. `watchFolder` → `files::next_change`
  (`src/files.rs` ~173) uses bounded(1) waiters with a coalesced pending set
  and can be cancelled. That is the pattern to follow.
- **The app sees all terminal output.** Every tab's terminal panes stay attached,
  hidden tabs included. `TerminalView::ingest` (`src/terminal.rs` ~679) gets
  each byte batch, and `vt.shows_change()` (`src/vt.rs` ~1798, a Ghostty damage
  check) decides whether to redraw. No one outside the view is told.
  `terminalRows()` reads any tracked view, drawn or not.
- **Two polling loops** (`src/window.rs`):
  - **`poll()` every 400 ms** (~756; body ~4687). It handles document flushes,
    the update label and status, bench metrics, a disk re-check every 25th poll
    (`observe`, config, layout, folders), overlay expiry, window activation and
    system dark mode.
  - **The core-event drain every 500 ms** (~849–902). It drains
    `async_channel::Receiver<Stream>` with `try_recv`, and asks `machine.list`
    on every 5th tick or after terminal events.

## Decisions (operator, 2026-12-21)

- **D1.** ushi-naruse is fork-only. Nothing here needs to work on the released
  app.
- **D2.** Fully event-driven: no fixed-interval loop in the host paths below, and
  none in the mod. A one-shot timer for something due at a known time (an
  overlay's expiry, a coalescing window) is allowed. A repeating poll is not.
- **D3.** The app's own loops are in scope (R5, R6).

## Requirements

### Mod API

- **R1. `watchTerminal(address): TerminalWatch`.** A cancellable promise that
  resolves after the terminal's next output: bytes received, or a resize. Its
  view need not be on screen. It resolves at once if output came since the
  copy's last wake for that address. Per (copy, terminal) it keeps a pending
  flag and the time of the last wake; it can be cancelled, and an unloaded
  copy's watches are dropped. Done 2026-12-21.
  - **Rate:** at most one wake per waiter per 150 ms (`WATCH_INTERVAL`), so a
    spinner can't flood a mod. Output inside the interval is delivered at its
    end, by one timer, not dropped.
  - **Same text (2026-12-21, from herdr-mods spec 039's measurement):** a wake
    happens only when the screen's text hash (`Vt::screen_signature`, the rows in
    view) differs from the one at the copy's last wake. Idle agents redraw all the
    time (a cursor, a status line), and ushi-naruse re-read an unchanged screen
    about 15 times a second across its chats. The hash is taken at wake time only,
    so at most every 150 ms per terminal, once for all its watchers.
  - **Damage state:** it doesn't use `shows_change()`. That check runs only for
    views on screen and captures the render state, so calling it for hidden
    views would cost a capture per batch. The watch reports that output arrived.
    The mod reads the screen (`terminalRows`, `readTerminal`) and compares, as
    ushi-naruse already does. A spinner that only changes the title still wakes
    it, at most every 150 ms.
  - **No view:** a terminal with no pane in this window rejects with an error that
    names it. A remote machine's terminal in one of this window's panes has a
    view and is watched like a local one. The check is made at call time; a call
    waiting when its pane closes stays pending until cancelled.
- **R2. `nextChange(): Promise<string[]>`.** Resolves with the snapshot keys
  (`"panes"`, `"focused"`, `"terminals"`, `"window"`, `"shared"`, …) that the
  copy has read and whose revision moved since its last `nextChange()`, or since
  it first read them. A change while no call waits is returned at once by the
  next call. It is woken from every revision bump (`bump`, which
  `publish_changed`, the pane scroll and program-background bumps use), and from
  `setShared` for `"shared"`. Its revisions are kept apart from render's, so
  neither consumes the other's change. It works for copies that aren't drawn. It
  can be cancelled, and is cancelled when the copy closes. Calls pending at once
  in one copy resolve with the same keys. Done 2026-12-21.
- **R3. `readTerminal(address, { lines? })`.** The `terminal.read` RPC made
  inside the app (`Core::call`, `src/hc.rs` ~504) on the background executor, in
  place of the `hc read` subprocess. It resolves with the RPC's result, `{ text,
  complete, how, why }`, not `hc read`'s printed text. That text is `text` plus
  a `[hc] …` note line when the read is partial; the mod gets the same facts as
  fields. No `caller` is sent: `saw` only applies to a caller that is the
  terminal's parent, which the app never is. The window hands its core to
  `mods::set_core` at start and on reconnect. Done 2026-12-21.
- **R4. Typings.** `herdr.d.ts` documents R1–R3 with their limits (rate,
  no-view error, cancellation).

### Host loops

- **R5. Replace `poll()`.** Done 2026-12-21; no repeating `poll()` remains. Each
  duty moved to the event that causes it:
  - **Window activation:** `cx.observe_window_activation` → `activation_changed`
    (sync or clear `looked`, tend if what's looked at changed, telemetry,
    `publish_window`). Called once at start for the first state.
  - **Dark mode:** `observe_window_appearance` → `appearance_changed`.
  - **Overlay expiry:** `expire_overlays_later` sets a timer for the soonest
    `expires` when a toast opens, unless one is already set for then or sooner.
  - **Update label and status:** `crate::update::watch()` wakes a task whenever
    a setter in `update.rs` changed the state (`changed()`).
  - **Bench metrics:** `bench::note_mods` is fed on each window render. It
    matters only with `HERDR_APP_BENCH`, whose own 1 s sampler is test tooling.
  - **Telemetry `observe()`:** on activation, at start, and after each `sync`
    (deferred with the flush). It was every 10 s. The day's figures are maxima,
    and foreground time is kept by telemetry's own clock from the flag.
  - **The disk re-check every 10 s** (config, layout file, mod folders, "in case
    an event was missed") is dropped. File events cover them. If the OS watcher
    can't start (`file_events` is `None`), a toast says edits made outside Herdr
    apply after a restart. There is no polling fallback.
  - **`flush_documents(false)`:** queued once per turn after every `sync`, and
    run when a document round finishes (changes made while it ran). The other
    calls stay: commands (`run_as`), terminal changes, adoptions, divider drags
    and the event loop.
- **R6. Replace the drain loop.** The task waits for the next core event or a
  wake (`core_wake`: a reconnect). After the first event it takes what else
  arrives within 16 ms (`EVENT_BATCH`) and applies the batch once. A closed
  stream is subscribed to again at once. A subscribe that fails is tried again
  after 0.5 s, doubling to 30 s, or at once on a wake. Done 2026-12-21. The
  loop's other per-tick duties moved to events:
  - **"Looking"** (alerts, done becoming idle): `sync` compares what's shown, and
    whether the window is in front, with what `tend_terminals` last saw, and
    tends again when they differ.
  - **Reattach:** a view whose stream was lost emits `TerminalEvent::Lost`; the
    window tends again 500 ms later and reattaches if the core still lists the
    terminal live. A loss on that attach emits again.
  - **Hidden tabs' size:** `fit_hidden_tabs` runs on each window render and
    settles on time (the same geometry for 500 ms, `HIDDEN_FIT_SETTLE`), with
    one timer to look again. A block that changed size requests one more frame,
    so render sees its new bounds.
  - **Git branch** (operator, 2026-12-21): the 60 s re-check (`FOLDER_FALLBACK`)
    is gone. A local repo's HEAD is watched (`files::next_change` on its
    `--absolute-git-dir`; only its own `HEAD` counts, not `logs/HEAD` or a linked
    worktree's), and a change asks again. Remote and WSL repos are asked again
    when a command or an agent's turn ends, as before.
- **R7. `machine.list`** (operator, 2026-12-21): asked after each batch that
  changed terminals or documents, after a (re)subscribe, and after a wake; no
  longer every 2.5 s. A machine whose state changes while it has no terminals
  shows at the next event. A machine event in herdr-core would close that; it is
  not planned (herdr-core is upstream, not forked). Done 2026-12-21.

### Inventory and measurement

- **R0.** Before changing anything:
  - list every duty of the two loops with the code that depends on it, and
    confirm or correct R5 to R7;
  - measure the app's idle CPU on mac-laptop (all chats idle, nothing printing)
    with `top`, as in herdr-mods#77.

  Both go in the validation report.

## Acceptance criteria

- [ ] AC1 R0 inventory and baseline are in the validation report.
- [ ] AC2 `cargo test` covers:
  - `watchTerminal`: resolves on a change, resolves at once with a pending change,
    at most one wake per 150 ms under continuous output, cancel, close-cancels,
    and the no-view error;
  - `nextChange`: a published change wakes it, an unchanged publish doesn't, and
    `setShared` wakes it;
  - the drain task: an event is applied without waiting 500 ms.

  It passes on mac-laptop, linux-desktop and win-vm.
- [ ] AC3 No repeating timer remains in `poll()`'s or the drain loop's duties:
  `grep` finds no `loop { … timer(…) }` for them. The validation report lists
  what replaced each.
- [ ] AC4 Rendering is unchanged: a busy terminal still draws at the shared ~30 Hz
  clock, and typing echoes at once (spec 001 E2E steps on mac-laptop).
- [ ] AC5 Window activation, dark-mode switch, toast expiry, update status, agent
  status and a remote machine joining all still show, each within about 100 ms.
  Checked on mac-laptop, linux-desktop and win-vm.
- [ ] AC6 Idle CPU with the host alone (ushi-naruse unchanged) is no higher than the
  R0 baseline. Numbers are in the validation report.

## Out of scope

- ushi-naruse's own move to these APIs. That is herdr-mods spec 039, rewritten
  against R1–R3.
- Proposing upstream. That waits until this has run day to day.

## Rollback

Revert the fork commits and run `ushineko/install-build`. herdr-mods spec 039
depends on R1–R3, so revert it first.
