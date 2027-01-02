# Working on GTK Look

GTK Look is a Rust and GTK 4 desktop appearance tool. Target Fedora and standalone
Niri first. Read [README.md](README.md) for the current scope and local commands.

- Keep application code here and personal desktop configuration in the dotfiles
  repository. Preserve unrelated changes.
- Use `just install` for local installation. Keep the launcher, executable name,
  Cargo manifest, and user documentation in sync.
- Leave licensing decisions to the project owner. Document tested environments.

## Branch and review workflow

1. Use a feature branch with the `codex/` prefix for agent-created branches
   unless the user asks for a different prefix. Keep follow-up fixes on the
   same branch.
2. Define scope, assumptions, and acceptance checks before implementing. For
   substantial PRs, use separate agents for planning and implementation where
   available and authorized.
3. Review the diff for correctness, security, and maintainability. Use separate
   agents for testing and final review where available and authorized. Fix
   findings and rerun affected checks.
4. Open a PR against `main` with a Conventional Commit title, change summary,
   and validation results. Monitor the required `CI` check for the current head.
   Owner-authored PRs and Cargo-only Dependabot PRs squash-merge automatically
   after validation. For other PRs, use a head-commit guard when merging.
5. Release Please updates the version files and changelog in its own PR.
   Version-only release PRs merge after CI. Release Please then tags the merge
   and publishes the GitHub release. The release workflow attaches Fedora 45
   and Rawhide archives containing the binary, desktop entry, and icon, plus
   checksums. Verify the merge and release, then sync local `main`.

## Implementation

- Treat GSettings preferences, user GTK settings files, and GTK's effective
  settings as distinct sources. Keep the window usable when a schema, key, or
  file is missing or a settings file cannot be parsed.
- Apply each changed setting to GSettings and the GTK 3 and GTK 4 user settings
  files wherever an equivalent key exists. Preserve unrelated settings,
  stylesheets, and assets. Report any target that could not be updated. Keep
  in-session Undo aligned with the settings Apply actually changes.
- Keep theme previews isolated from saved desktop settings until Apply.
  Preserve the existing `.swatch` profiles and their library location.
- Commit `Cargo.lock` and document native dependencies. Keep first-party Rust
  free of unsafe code unless a narrowly scoped integration requires it and its
  invariants are documented.

## Validation

Use `just check`, `just test`, and `just run` for the Podman-backed local loop.
The dev image defines the native build dependencies. The GUI runs on the host.

Run additional checks appropriate to the change:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
cargo build --workspace --locked --offline
cargo doc --workspace --no-deps --locked --offline
```

- Report missing tools and blocked checks. Run `cargo audit --deny unsound
  --deny yanked` after dependency updates when cargo-audit is available.
- Smoke-test window startup and visible settings on Niri. Use an isolated
  settings backend for write tests and a temporary home for installer
  checks.
