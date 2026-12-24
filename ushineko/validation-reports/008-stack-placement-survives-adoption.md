# Validation report — spec 008: a stack placement survives another window's adoption

Date: 2026-12-24

## Cause (found in linux-desktop's layout document)

Every recent new-chat agent in `~/.local/state/herdr-core/default/docs.json` sat in an
adopted pane, `adopt:p:t4y` … `adopt:p:t52`: a row `adopt:s:<t>` inside the chat's
stack member, the chat and the agent split side by side. `t51` among them, though the
linux-desktop window had stacked it (a nested-tabs log showed it a member at index 1,
not shown). mac-laptop's window lists `njv-cachyos-default` as a connected machine.

`terminal.keep` sets the labels in the core, then places the pane once the reply comes
(`start_terminal_change`, `apply_terminal_change`). A window that sees the labels with
no pane in its layout adopts the terminal (`adopt_layout`: split beside the tab's last
pane). The versioned `doc.set` keeps the first write; the second window takes it on a
conflict ("Layout changed elsewhere").

## Change

- `Model::restack` (src/model.rs): where a terminal asked into a stack is (`Done`,
  `Waiting`, `Gone`), and the move of an adopted pane (`adopt:p:`) into that stack
  (`Moved`): the pane is removed, the member left as a row of one gives way to the pane
  it held (`Node::unwrap_member`, src/layout.rs, the stack's shown member and
  `doc_active` following), and the agent joins after the shown member.
- `AppWindow` (src/window.rs): `kept_stacks` holds each placement `terminal.keep` asked
  for; `restack_kept` runs after the keep is applied, after this window adopts, and
  after a layout comes in; a move is written at once. A placement is forgotten when a
  write of this window holding it is accepted, or when it is `Gone` (parked, ended,
  placed on purpose, stack closed).

## Follow-up (linux-desktop, 11:43, first build)

The first build moved `t54` back, but its adoption had split the tab's own terminal
(`t2n`), not the chat: `t2n` stayed wrapped in `adopt:s:t54` as an extra member. An
older `adopt:s:t52`, emptied when its panes closed, was the stack's shown member and
drew nothing. Now `restack` unwraps the split it emptied, whichever member it held,
and `collapse` drops an emptied `adopt:s:` split from a stack (other stack members keep
their identity, as before).

## Follow-up (linux-desktop, 12:1x, second build)

`t57`'s adoption split wrapped the zsh member `t53`; when `t57` ended (Close both),
`adopt:s:t57` was left holding `t53` alone, an extra layer. `collapse` now also lets
a one-member `adopt:s:` split in a stack give way to that member, whichever path
emptied it (`an_emptied_adoption_split_leaves_its_stack` extended). 745 passed.

## Tests

- New: `a_stack_placement_adopted_by_another_screen_goes_back_into_its_stack`,
  `a_stack_placement_moved_on_purpose_or_gone_is_left_alone` (window.rs tests; the
  real `adopt_layout` makes the split); `an_adopted_split_beside_another_member_leaves_that_member_whole`,
  `an_emptied_adoption_split_leaves_its_stack`. All pass; the last two fail without
  their change.
- mac-laptop `cargo test --locked --no-fail-fast -p herdr-app`: 745 passed, 0 failed
  (unit), integration binaries all pass (api_lock 2, others 1–2 each).
- Two windows racing aren't reproduced in a test: AC3 is the real-window check.

## Code quality

No dead code. `restack` keeps the decision on the model (testable without a window);
the window only calls it.

## Security

No new input, command or file access: the change reorders panes of the window's own
layout. No secrets.

## Rollback

Revert the commit; `ushineko/install-build`.
