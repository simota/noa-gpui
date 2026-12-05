# AGENTS.md

For the design background see [docs/architecture.md](docs/architecture.md); for where each feature's code and tests live, and the command that runs only them, see [docs/feature-map.md](docs/feature-map.md).

## Ask a person first

- Before changing dependencies (`[workspace.dependencies]` in `Cargo.toml`, `Cargo.lock`), `rust-version`, `scripts/verify.sh` or `.github/`.
- Before deleting a test.
- Do not merge a pull request whose required checks fail.

## Judgment the checks do not make

- Run `./scripts/verify.sh` before finishing, and `./scripts/verify.sh --full` before a pull request.
- A new widget's tests go in the matching group of `crates/ui-core/tests/`, and its example in the matching group of `apps/demo/src/catalog/`.
- Test a widget that captures the pointer by disabling or hiding it mid-press (docs/architecture.md, "The end of a press").
- Check screen changes in the demo: `cargo run -p desktop --release -- --scene=catalog` (or `--scene=minios`). When you cannot run it, say in the report that the screen was not verified.
