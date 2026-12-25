# Repository Guidelines

Read [Architecture](docs/ARCHITECTURE.md) and [Design](docs/DESIGN.md) first.

- Engines own models, layout, rendering, commands and formats; never reimplement them in the shell.
  Prefer an engine command (`run` with its id) over a new adapter method.
- One engine, one adapter; one editor, one view, which holds presentation state only. Share a module
  only when several editors use it.
- Use an existing crate before writing your own. No `utils`/`helpers` modules or one-line wrappers.
- Use `editor.rs` + `editor/`, not `mod.rs`. No `unwrap` outside tests.
- Show user-facing errors in the status bar or a notification. Ignore an engine error only on purpose,
  and say why. Comments give the reason, not the code.
- Add a cache, setting or dependency only for a problem it solves. Dependencies are declared once in
  the root `Cargo.toml`.
- UI tests import `core::prelude::v1::test`, because `use super::*` brings GPUI's `test` macro.
- Commits follow Conventional Commits.

Before finishing: `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, a snapshot of visible changes, and the owning doc updated. A snapshot is
rendered offscreen to `/tmp/shot-light.png` and `/tmp/shot-dark.png`:

```sh
OFFICE_SNAPSHOT=/tmp/shot cargo run -p my-office --features snapshot -- file.docx
```

To upgrade an engine, move its `rev`, one engine at a time. For PdfCraft, move the
`[patch.crates-io]` revisions with it. Then run the tests and snapshot a file of that kind.

To release, raise `version` in `apps/desktop/Cargo.toml`, run the `Release` workflow and publish its
draft. The secret `TAURI_SIGNING_PRIVATE_KEY` signs updates for the public key in `update.rs`; installed
copies accept no other key, so never replace the pair.
