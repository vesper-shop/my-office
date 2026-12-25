# Design

Content first: the page, sheet or slide carries the weight; the chrome stays neutral and thin.

## Layout

- **Title bar:** file tabs, which scroll when they outgrow it; the arrow lists them all. `+` opens a
  menu of blank files and Open…. A dirty tab shows a dot, and a spinner shows files being read.
- **Toolbar:** one row of icon buttons per editor. No ribbon; the system menu bar holds the rest.
- **Canvas:** pages and slides on a light grey background; sheets fill the area.
- **Status bar:** position, messages, zoom.
- **Start page:** blank pages in miniature, Open, recent files.

## Color

The palette lives in `apps/desktop/themes/office.json`: neutral greys, one blue accent, 5 px
radius, no shadows, light and dark. Views use theme colors only, except paper white and a
document's own colors. Icons are Lucide; `assets.rs` lists the ones in use.

## Interaction

- Click places the caret or selects; drag extends; double-click selects a word or edits a cell or
  shape.
- Input methods compose at the caret. The caret blinks only while its editor has focus.
- Cells are edited in place; the formula bar mirrors them.
- Selected shapes show resize and rotation handles.
- PDF tools: Select, Highlight, Draw, Add text. Text beyond Latin, Greek and Cyrillic asks for a font.
- Zoom scales pages and sheets; slides always fit the window.
