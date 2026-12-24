# 007 — A textarea that sends on Enter breaks lines only on Shift+Enter

> **Note**: This work has no associated issue tracker ticket. Consider creating one for traceability.

> Fork patch (ushineko/herdr-app), like specs 001–006.

## Status: COMPLETE

## Context

ushi-naruse's message box is a `TextareaState` that sends on `submit`, unless Shift
is held. In a multi-line box, Enter broke the line at the cursor and then fired
`submit`. So a message edited in the middle was sent with a line break where the
cursor was ("nope, just \npush fixes", 2026-12-23). At the end of the text the
break was trimmed away, so it went unseen.

gpui-kit has `submit_on_enter` for this, but:
- mods could not set it (`TextareaState` had no binding);
- with it on, `Input::enter` still called `cx.propagate()`. The keystroke went
  unhandled, and its "\n" then arrived as typed text, which a multi-line input
  inserts. The kit's own test called `enter()` directly, so it never saw this.

## Requirements

- **R1.** `TextareaState.set_submit_on_enter(submit)` for mods, with its typing.
- **R2.** In a multi-line input with `submit_on_enter`, Enter fires `submit` and
  leaves the text as it was. Shift+Enter breaks the line and fires `submit` with
  `shift`. Single-line inputs still propagate Enter (dialogs rely on it).
- **R3.** `defaults/AGENTS.md` says what the option does.

## Acceptance criteria

- [x] AC1 A herdr-shell test types Enter and Shift+Enter into a script's textarea
  with the option on, the cursor mid-text: Enter leaves the text, Shift+Enter
  breaks it at the cursor, both fire `submit`.
- [x] AC2 `cargo test` (herdr-app, herdr-shell) passes on mac-laptop, and
  gpui-base on linux-desktop.
- [x] AC3 Real window: in a chat, Enter with the cursor mid-message sends it
  unbroken; Shift+Enter breaks the line (mac-laptop, 2026-12-24: "here is a test with
  an edit in the middle should not be a broken line" arrived as one line).

## Rollback

Revert the fork commit and run `ushineko/install-build` (or `just install`).
ushi-naruse calls the method only where it exists (`set_submit_on_enter?.()`).
