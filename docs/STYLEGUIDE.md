# Code Style

Start from an observable problem and make the smallest change that fixes it. Check UI behavior
with a test or a snapshot, not only a build.

- One engine, one adapter; one editor, one view under `editor/`. Share a module only when several
  editors use it.
- Use `editor.rs` + `editor/`, not `mod.rs`.
- Views hold presentation state only: scroll, zoom, rasters, drag, composition.
- No `unwrap` outside tests. Ignore an engine error only on purpose, and say why.
- Show user-facing errors in the status bar or a notification.
- Comment the reason, not the code.
- Add a cache, setting or dependency only for a problem it solves.
- UI tests import `core::prelude::v1::test`, because `use super::*` brings GPUI's `test` macro.
