# Design

Content first: the page, sheet or slide carries the weight; the chrome stays neutral and thin.

- **Window:** a warm grey surface with one rounded card, the editor. No lines between its parts.
- **Title bar:** file tabs, and `+` for blank files and Open…. A dirty tab shows a dot.
- **Toolbar:** one row of icon buttons per editor. No ribbon; the system menu bar holds the rest.
- **Canvas:** pages and slides on a light grey background; sheets fill the area. Zoom scales pages and
  sheets; slides always fit the window.
- **Status bar:** position, messages, zoom, and a workbook's sheets.
- **Start page:** the logo, blank pages in miniature, Open and the recent files.
- **Order:** file tabs, sheets and slides are dragged into another order. A line shows where one will go.
- **Color:** `themes/office.json`, light and dark. Warm neutrals, sand for what is selected on paper.
  Views use theme colors only, except for paper and a document's own colors.
- **Icons:** Lucide; `assets.rs` lists the ones in use.
- **Logo:** `bundle/icon.svg`, two pages on a light tile that shows on a dark Dock. The bundle script
  renders it.
