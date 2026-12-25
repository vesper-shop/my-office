# Development

```sh
cargo run -p my-office --release -- [files]
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
OFFICE_SNAPSHOT=/tmp/shot.png cargo run -p my-office --features snapshot -- file.docx
```

The first build compiles the four engines and takes a while. `snapshot` renders the window
offscreen and quits, so no screen-recording permission is needed.

## Tests

- Adapters: `crates/*/tests/`, the real engine headless: edit, render, save, reopen.
- Views and the workspace: `#[cfg(test)]` beside the code, a headless window driven one event at a
  time.
- Coverage: `cargo llvm-cov --workspace --summary-only`.

## Packaging (macOS)

```sh
scripts/bundle-macos.sh --install
swift scripts/set-default-apps.swift /Applications/Office.app docx xlsx pptx pdf
```

The first builds `Office.app` from `apps/desktop/bundle/` with the system's tools, signs it ad hoc
and installs it. It also builds the four engine CLIs (`wordcraft-cli`, `gridcraft-cli`,
`deckcraft-cli`, `pdfcraft-cli`) at the pinned revisions into the app, and links them into
`~/.local/bin`. The second makes Office the default app for those extensions.

## Engine upgrades

Move one engine's `rev`. For PdfCraft, move the `[patch.crates-io]` revisions with it. Then run the
tests and snapshot a file of that kind.
