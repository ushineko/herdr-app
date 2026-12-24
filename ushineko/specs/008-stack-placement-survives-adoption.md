# 008 — A stack placement survives another window's adoption

> **Note**: This work has no associated issue tracker ticket. Consider creating one for traceability.

> Fork patch (ushineko/herdr-app), like specs 001–007.

## Status: COMPLETE

## Context

A new chat from nested-tabs starts its agent with no pane, then asks
`terminal.keep {place: "stack", pane: <chat>}`. On linux-desktop the agent often
showed split beside the chat instead (2026-12-24): its pane id was `adopt:p:<t>`, the
app's automatic adoption, not the keep's.

`terminal.keep` labels the terminal (`herdr.space`, `herdr.tab`) in the core first,
then places it in the layout. mac-laptop's window shows linux-desktop's machine too:
it saw the labels, with no pane for them in its copy of the layout, and adopted the
terminal, split beside the tab's last pane. Layout writes carry a version; the window
that writes second gets a conflict and takes the other's layout. When the adopting
window wrote first, the stack placement was lost.

## Requirements

- **R1.** A window remembers each stack placement `terminal.keep` asked of it until
  a layout it wrote holding that placement is accepted.
- **R2.** When a layout comes in (or this window adopts), a remembered terminal whose
  pane is an adopted one (`adopt:p:`) is moved into the stack it was asked for: after
  the shown member, the stack showing what it showed. The split's leftover row gives
  way to the pane it held. The new layout is written.
- **R3.** A terminal placed elsewhere on purpose (not an adopted pane), parked, ended,
  or whose stack is gone, is left alone and forgotten.
- **R4.** The split an adoption made around any member (not only `target`) gives way
  to the member it still holds. An emptied adoption split (`adopt:s:`) leaves its
  stack, the stack showing its neighbour: it showed nothing ("a dead chat tab"). One
  left holding a single member gives way to it (an agent that ended left the zsh
  member it was split beside wrapped).

## Acceptance criteria

- [x] AC1 Model tests: an adopted split inside a stack member goes back as a member
  after the chat, the chat still shown; a pane placed on purpose, no pane yet, or a
  stack gone change nothing; a split around another member leaves it whole; an
  emptied adoption split leaves its stack.
- [x] AC2 `cargo test` (herdr-app) passes on mac-laptop.
- [x] AC3 Real window, linux-desktop with mac-laptop's window open: a new chat from a
  pane's + has its agent in the chat's stack, not split beside it (operator, on
  50c0945: "works"; Close both left no wrapped or empty member).

## Rollback

Revert the fork commit and run `ushineko/install-build` (or `just install`).
