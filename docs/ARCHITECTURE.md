# Architecture

A thin GPUI shell over four Craft engines. Each engine owns its model, layout, rasterizer, formats,
undo and a catalog of commands with stable ids (`format.bold`, `cell.set`). The shell draws what the
engine produces and sends input back as commands.

| Part                  | Owns                                                              |
| --------------------- | ----------------------------------------------------------------- |
| `crates/document`     | WordCraft: page rasters, caret and selection rectangles           |
| `crates/spreadsheet`  | GridCraft: grid geometry, cell text and style, selection          |
| `crates/presentation` | DeckCraft: slide rasters, pointer gestures, shape frames          |
| `crates/pdf`          | PdfCraft: page rasters, page operations, marks and text           |
| `apps/desktop`        | The application                                                   |
| `workspace`           | Tabs, start page, open, save, close                               |
| `editor`              | Reading files, the `FileView` contract, toolbar, status bar       |
| `editor/*`            | One view per engine, and the pieces they share                    |

Dependencies point one way: `workspace` → `editor` → views → one adapter each. Adapters never depend on
GPUI and are tested headless in `tests/`.

- Files are read in parallel in the background; a view is made on the main thread once its file is
  ready.
- Pages, slides and thumbnails are engine rasters, drawn only when visible and cached up to 256 MB.
  Sheets are drawn natively, visible cells only.
- Copy and paste carry the engine's `{text}` to the system clipboard.
- Finder can open files before the window exists; `main.rs` queues them.
- Engines are pinned Git revisions. `[patch.crates-io]` makes them all use PdfCraft's PDF stack.
