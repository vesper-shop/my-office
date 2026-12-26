# Architecture

A thin GPUI shell over four Craft engines. Each engine owns its model, layout, rasterizer, formats,
undo and a catalog of commands with stable ids (`format.bold`, `cell.set`). The shell draws what the
engine produces and sends input back as commands.

| Part                  | Owns                                                              |
| --------------------- | ----------------------------------------------------------------- |
| `crates/document`     | WordCraft: page rasters, caret and selection rectangles           |
| `crates/spreadsheet`  | GridCraft: grid geometry, cell text and style, selection          |
| `crates/presentation` | DeckCraft: slide rasters, gestures and keys, selection marks      |
| `crates/pdf`          | PdfCraft: page rasters, page operations, marks and text           |
| `apps/desktop`        | The application                                                   |
| `update`              | Finding, installing and restarting into a newer release           |
| `workspace`           | Tabs, start page, open, save, close                               |
| `editor`              | Reading files, the `FileView` contract, toolbar, status bar       |
| `editor/*`            | One view per engine, and the pieces they share                    |
| `reorder`             | Dragging file tabs, sheets and slides into another order          |

Dependencies point one way: `workspace` → `editor` → views → one adapter each. Adapters never depend on
GPUI and are tested headless in `tests/`.

- Files are read, and documents laid out, in parallel in the background; a view is made on the main
  thread once its file is ready.
- Pages, slides and thumbnails are engine rasters, drawn only when visible and cached up to 256 MB. A
  document or PDF keeps none while its tab is hidden. Sheets are drawn natively, visible cells only.
- Saving over a change on disk asks first, and a format that its engine only reads is saved as another.
- Copy and paste carry the engine's `{text}` to the system clipboard.
- Finder can open files before the window exists; `main.rs` queues them.
- An installed app looks for a newer release when it starts, and downloads it only when told to. It asks
  about unsaved files before it installs and restarts.
- Only macOS shows menus by itself. Elsewhere a button in the title bar opens the same ones.
- Installing does not make Office the default for any file. The macOS and Linux packages list the types it
  opens; the Windows installer could only take them over, so it leaves them alone.
- Engines are pinned Git revisions. `[patch.crates-io]` makes them all use PdfCraft's PDF stack.
