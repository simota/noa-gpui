# AGENTS.md

## Ask a person first

- Before changing dependencies (`[workspace.dependencies]` in `Cargo.toml`, `Cargo.lock`), `rust-version`, `scripts/verify.sh` or `.github/`.
- Before deleting a test.
- Do not merge a pull request whose required checks fail.

## Documentation index

- Code, tests, and targeted commands per feature: `docs/feature-map.md`
- Current architecture, invariants, and Web/desktop bridges: `docs/architecture.md`
- Noa Style CSS reference: `docs/styling.md`
- Verification command: `./scripts/verify.sh` (`--full` adds wasm clippy, benches, commit check)
