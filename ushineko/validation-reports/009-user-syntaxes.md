# Validation report: fork spec 009, editor grammars from the app home

- **Spec**: ushineko/specs/009-user-syntaxes.md (asked for by herdr-mods spec 046)
- **Date**: 2026-12-31
- **Status**: all criteria met. Spec COMPLETE.

## Tests

- New: `syntax::tests::grammars_from_the_folder_load_and_broken_ones_are_skipped`
  (a good grammar found by extension and highlighting, a broken one skipped, a
  non-grammar file ignored, no folder giving the defaults).
- The herdr module stubs (render tests, kitchen sink) and the kitchen-sink mod gained
  `syntaxes`, as every herdr function must be declared, registered and called.
- linux-desktop: `cargo test --locked` for the notices test, herdr-shell (745) and
  herdr-app (742 plus integration tests) pass; `bun test scripts/docs.test.ts` and
  `bun scripts/docs.ts check` pass.
- mac-laptop: the same, except `a_readonly_script_editor_remains_selectable`
  (clipboard), which fails there without this change too.
- CI: `ushineko-builds` built linux, macOS and Windows. `ci` failed as on the commits
  before this change (cargo-deny advisories in p521, serde_json, zbus; the kitchen-sink
  TypeScript coverage guard).
- Real window: herdr-mods spec 046 in the sandbox (a .blood file coloured by a grammar
  from `syntaxes/`).

## Security

- New crates: yaml-rust 0.4.5 and linked-hash-map 0.5.6 (MIT/Apache-2.0), through
  syntect's `yaml-load`; THIRD-PARTY-NOTICES regenerated with cargo-about 0.9.3.
  yaml-rust is unmaintained upstream; it parses only grammar files from the user's own
  app folder.
- A grammar that doesn't parse is skipped and logged, never fatal. gitleaks: no leaks
  in the changed files.

## Release safety

- Additive: without a `syntaxes/` folder the defaults load as before. Rollback: revert
  the three spec 009 commits; mods that use `syntaxes()` check for it.
