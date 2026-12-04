# Repository Guidelines

Read [Architecture](docs/ARCHITECTURE.md), [Development](docs/DEVELOPMENT.md),
[Design](docs/DESIGN.md) and [Code style](docs/STYLEGUIDE.md) first.

- `apps/desktop` is the GPUI shell; `crates/` holds one GPUI-free adapter per engine. Engines own
  models, layout, rendering, commands and formats; never reimplement them in the shell.
- Prefer an engine command (`run` with its id) over a new adapter method.
- Use an existing crate before writing your own. No `utils`/`helpers` modules or one-line wrappers.
- Dependencies are declared once in the root `Cargo.toml`. Upgrade one engine at a time.
- Commits follow Conventional Commits. If the disk fills up, run `cargo clean`.

Before finishing: `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, a snapshot for visible changes, and the owning doc updated.
