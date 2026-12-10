# Office

A light desktop office suite in Rust: documents, spreadsheets, presentations and PDF as tabs in one
window. Built on [GPUI Kit](https://github.com/longbridge/gpui-kit) and the
[WordCraft](https://github.com/storytold/wordcraft), [GridCraft](https://github.com/storytold/gridcraft),
[DeckCraft](https://github.com/storytold/deckcraft) and [PdfCraft](https://github.com/storytold/pdfcraft) engines.

| Kind          | Opens                                 | Engine    |
| ------------- | ------------------------------------- | --------- |
| Documents     | docx doc odt rtf txt md html          | WordCraft |
| Spreadsheets  | xlsx xlsm xlsb xls ods csv tsv        | GridCraft |
| Presentations | pptx pptm potx ppsx ppt odp           | DeckCraft |
| PDF           | pdf                                   | PdfCraft  |

## Run

```sh
cargo run -p my-office --release -- [files]   # Rust 1.95+
scripts/bundle-macos.sh --install             # install Office.app and the engine CLIs
```

| Keys         | Action          |
| ------------ | --------------- |
| ⌘N / ⌘T      | Start page      |
| ⌘O           | Open            |
| ⌘S / ⇧⌘S     | Save / Save As  |
| ⌘W           | Close tab       |
| ⌃Tab / ⇧⌃Tab | Switch tab      |
| ⌘= / ⌘−      | Zoom            |

Editing shortcuts come from each engine.

## Docs

[Architecture](docs/ARCHITECTURE.md) · [Development](docs/DEVELOPMENT.md) ·
[Design](docs/DESIGN.md) · [Code style](docs/STYLEGUIDE.md)
