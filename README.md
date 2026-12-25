<img src="apps/desktop/bundle/icon.svg" width="96" alt="">

# Office

A light desktop office suite in Rust on [GPUI Kit](https://github.com/longbridge/gpui-kit): documents,
spreadsheets, presentations and PDF as tabs in one window.

| Opens                           | Engine                                             |
| ------------------------------- | -------------------------------------------------- |
| docx doc odt rtf txt md html    | [WordCraft](https://github.com/storytold/wordcraft) |
| xlsx xlsm xlsb xls ods csv tsv  | [GridCraft](https://github.com/storytold/gridcraft) |
| pptx pptm potx ppsx ppt         | [DeckCraft](https://github.com/storytold/deckcraft) |
| pdf                             | [PdfCraft](https://github.com/storytold/pdfcraft)   |

```sh
cargo run -p my-office --release -- [files]   # Rust 1.95+, and a long first build
scripts/bundle-macos.sh --install             # Office.app and the engine CLIs, on macOS
swift scripts/set-default-apps.swift /Applications/Office.app docx xlsx pptx pdf   # make it the default
```

[Releases](https://github.com/vesper-shop/my-office/releases) have the app for macOS, Windows and Linux, and
installed copies update from there, except the `.deb`. The packages have no paid certificate, so the first
launch needs **System Settings → Privacy & Security → Open Anyway** on macOS and **More info → Run anyway**
on Windows.

[Architecture](docs/ARCHITECTURE.md) · [Design](docs/DESIGN.md)
