# Validation report — 007 textarea submit on Enter

Status: AC1 and AC2 met (2026-12-23). AC3 (real window) needs the build installed.

## Cause

`Input::enter` (`vendor/gpui-kit/.../input/base/state.rs`): in a multi-line input,
Enter inserted "\n" unless `submit_on_enter`, and fired `PressEnter` (a mod's
`submit`) either way. With `submit_on_enter` it called `cx.propagate()`: the
keystroke went unhandled, and its "\n" arrived as typed text, which a multi-line
input inserts. So with or without the option, Enter broke the line at the cursor.

## Change

- `state.rs` `enter`: a multi-line input that submits on Enter no longer
  propagates the key. Single-line inputs still do.
- herdr-shell: `TextareaState.set_submit_on_enter(submit)` (`entity_api.rs`
  binding, `mod.rs` method), its typing (`typings.rs`), and `api/gpui-kit.d.ts`
  regenerated with `just api-update` (only that method added).
- `defaults/AGENTS.md`: one sentence on the option.
- herdr-mods ushi-naruse calls `this.input.set_submit_on_enter?.(true)` (a
  separate commit there).

## Tests

- New: `a_textarea_that_submits_on_enter_breaks_lines_only_on_shift_enter`
  (herdr-shell `tests/render.rs`). A script's textarea with the option on, the
  cursor after "nope, just ": a real Enter keystroke leaves "nope, just push
  fixes"; Shift+Enter makes "nope, just \npush fixes"; both fire `submit`, the
  second with `shift`. Without the `state.rs` change it fails with the line
  broken by Enter.
- mac-laptop `cargo test --locked --no-fail-fast -p herdr-app -p herdr-shell`:
  herdr-app all pass (741 unit tests, `api_lock` after the baseline update).
  herdr-shell 743 passed, 1 failed: `a_readonly_script_editor_remains_selectable`,
  which failed before this work (it presses ctrl-c, not copy on macOS).
- linux-desktop `scripts/test-base` (gpui-base): 1857 passed, 0 failed.

**Security:** no new dependencies; no new input parsed; no secrets.
