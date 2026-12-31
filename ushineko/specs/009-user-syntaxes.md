# 009 — Syntax grammars from the app home, and the list for mods

> **Note**: This work has no associated issue tracker ticket. Consider creating one for traceability.

> Fork patch (ushineko/herdr-app), like specs 001–008. Asked for by herdr-mods spec
> 046 (Blood highlighting in its viewer).

## Status: COMPLETE

## Context

The editor (`EditorState`) highlights with syntect, from `SyntaxSet::load_defaults_newlines`
only (`crates/herdr-shell/src/syntax.rs`). A language outside that set (Blood, Zig,
TOML…) shows as plain text, and a mod has no way to add a grammar or to know which
languages the editor colours.

## Requirements

- **R1.** At the first highlight, the editor's grammars are the defaults plus every
  `*.sublime-syntax` file in `<app home>/syntaxes/` (`$HERDR_APP_HOME` honoured). A
  file that doesn't parse is skipped and logged; the rest still load. No folder or no
  files: the defaults, loaded as before (no extra start-up cost).
- **R2.** A grammar from the folder is found as built-in ones are: by its name (token)
  or one of its `file_extensions`. A grammar whose name or extension matches a
  built-in one takes precedence (added last).
- **R3.** `syntaxes()` in the `herdr` module: the editor's grammars,
  `{ name, extensions, user }[]` (`user`: from the folder). Typed in `herdr.d.ts`.
- **R4.** `defaults/AGENTS.md` says where grammars go, that they're read at start,
  and what `syntaxes()` gives.

## Acceptance criteria

- [x] AC1 A herdr-shell test: a grammar folder with one small sublime-syntax and one
  broken file gives a set where the good one is found by extension and highlights a
  keyword, and the broken one is skipped.
- [x] AC2 `cargo test` (herdr-shell, herdr-app) passes on linux-desktop and
  mac-laptop; CI builds linux, macOS and Windows. (linux-desktop: all pass, notices
  included. mac-laptop: all but `a_readonly_script_editor_remains_selectable`, a
  clipboard test that fails there without this change too. `ushineko-builds` run
  53055437303 built all three; the `ci` run failed only as it did before this change:
  cargo-deny advisories in p521, serde_json and zbus, and the kitchen-sink TypeScript
  coverage guard.)
- [x] AC3 Real window (herdr-mods spec 046): `syntaxes()` lists the user grammar and
  a `.blood` file is coloured in the viewer. (Sandbox on linux-desktop, a367ab9: the
  viewer picks `blood` only when `syntaxes()` claims the extension, and the file was
  coloured by the Blood grammar: `needs` as a keyword, which Rust's grammar doesn't
  colour.)
