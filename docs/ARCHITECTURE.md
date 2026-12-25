# Architecture

A thin GPUI shell over four Craft engines. Each engine owns its model, layout, rasterizer, formats,
undo and a catalog of commands with stable ids (`format.bold`, `cell.set`). The shell draws what
the engine produces and sends input back as commands.

```text
GPUI events ──► view ──► adapter.run("command.id") ──► engine
                  ▲                                      │
                  └──── rasters and caret geometry ◄─────┘
```

## Crates

| Crate                 | Engine    | The shell gets                                   |
| --------------------- | --------- | ------------------------------------------------ |
| `crates/document`     | WordCraft | Page rasters, caret and selection rectangles     |
| `crates/spreadsheet`  | GridCraft | Grid geometry, cell text and style, selection    |
| `crates/presentation` | DeckCraft | Slide rasters, pointer gestures, shape frames    |
| `crates/pdf`          | PdfCraft  | Page rasters, page operations, marks and text    |

Adapters depend on their engine, never on GPUI, and are tested headless in `tests/`.

## Desktop

| Module               | Owns                                                       |
| -------------------- | ---------------------------------------------------------- |
| `main.rs`            | Start-up and quitting, files from arguments and Finder     |
| `theme.rs`           | The palette in `themes/office.json`                        |
| `workspace.rs`       | Tabs, start page, open, save, close; `recent.rs`           |
| `editor.rs`          | Reading files, `FileView` contract, toolbar, status bar    |
| `editor/*.rs`        | One view per engine, plus the pieces they share: `pages` (paged canvas), `raster`, `caret`, `keys` (engine shortcuts), `clipboard` |

Dependencies point one way: `workspace` → `editor` → views → one adapter each.

- Files are read in parallel on background threads; a view is made on the main thread once its file
  is ready.
- Pages, slides and thumbnails are engine rasters, drawn only when visible. `pages.rs` caches pages
  per revision and zoom, up to 256 MB. Sheets are drawn natively, visible cells only.
- Text input goes through GPUI's input handler, so input methods compose in place.
- Copy and paste carry the engine's `{text}` to the system clipboard.
- Finder opens files with an event that can arrive before the window; `main.rs` queues it. Closing
  the window quits, so there is always one to open them in.

Engines are pinned Git revisions. The root `[patch.crates-io]` makes every engine use PdfCraft's PDF
stack.
