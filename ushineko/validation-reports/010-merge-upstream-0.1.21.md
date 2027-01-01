# Validation report: fork spec 010, upstream 0.1.21 merged

- **Spec**: ushineko/specs/010-merge-upstream-0.1.21.md
- **Date**: 2026-12-31
- **Status**: all criteria met. Spec COMPLETE.
- **Commits**: 0d7381c (merge), 0317998 (notices).

## Tests

- linux-desktop, 0317998: `cargo test --locked` for herdr-shell, herdr-app, the
  integration tests and notices pass; `bun test scripts/docs.test.ts` and
  `bun scripts/docs.ts check` pass. The fork's `newer()` tests (a fork version sorts
  after its upstream release) are kept in upstream's `src/update.rs`.
- mac-laptop: run on spec 011's merge, which contains this one (see its report).
- CI, 0317998: `ushineko-builds` built linux, macOS and Windows; `ci`'s macOS and
  Windows test jobs passed; it failed on the cargo-deny advisories and the
  kitchen-sink TypeScript guard, as on the commits before.
- Sandbox (linux-desktop): nested tabs (stack, switching, the chat's split chip),
  a `.blood` file coloured, no mod errors. The update modes, hidden on a build from
  source, were seen by the operator on mac-laptop's installed CI build (spec 011).

## Code

- `src/update.rs` is upstream's file (the `UPDATER` state machine and modes) plus the
  fork's layer: `WATCHERS`/`watch()` and `changed()` at each state change, a manual
  check waking the loop, and the fork-aware `newer()`.
- CHANGELOG keeps every entry by date; Cargo.toml keeps `0.1.20-ushineko.3`.

## Security

- Dependencies come from upstream's lock (serde_json 1.0.157); cargo-deny runs in CI
  (results above). THIRD-PARTY-NOTICES regenerated with cargo-about 0.9.3.
- gitleaks (linux-desktop) over every file changed since 77a71da: no leaks.

## Release safety

- Rollback: revert the merge commit (`git revert -m 1 0d7381c`) and the notices commit.
