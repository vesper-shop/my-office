//! Paints the part of a sheet that is in view, straight to the window: one element per cell
//! would cost a layout of the whole grid for every step it scrolls. Painting has nobody to
//! report an error to, so text that fails stays blank.

use ::spreadsheet::{Align, column_name};
use gpui_kit::component::ActiveTheme;
use gpui_kit::*;

use super::axis::Pane;
use super::blocks::Block;
use super::grid::Grid;

pub const TEXT: f32 = 13.0;
pub const LINE: f32 = 18.0;
pub const PADDING: f32 = 4.0;
const HEADER_TEXT: f32 = 11.0;
const GRIDLINE: Pixels = px(1.0);

pub struct Painter<'a> {
    pub grid: Grid<'a>,
    pub origin: Point<Pixels>,
    pub font: Font,
    /// The active cell's text while it is edited: none under the input in the cell, the typed
    /// text while the formula bar has the input.
    pub typed: Option<SharedString>,
}

impl Painter<'_> {
    pub fn paint(&self, size: Size<Pixels>, window: &mut Window, cx: &mut App) {
        let (width, height) = self.grid.room(size);
        let rows = self.grid.rows.panes(height);
        let columns = self.grid.columns.panes(width);
        for rows in &rows {
            for columns in &columns {
                let area = self
                    .grid
                    .area((columns.start, columns.end), (rows.start, rows.end));
                self.masked(area, window, |window| {
                    self.paint_lines(rows, columns, window);
                    self.paint_cells(rows, columns, window, cx);
                    self.paint_selection(rows, columns, window, cx);
                });
            }
        }
        self.paint_headers(&rows, &columns, window, cx);
    }

    fn masked(&self, area: Bounds<Pixels>, window: &mut Window, paint: impl FnOnce(&mut Window)) {
        let bounds = area + self.origin;
        window.with_content_mask(Some(ContentMask { bounds }), paint);
    }

    fn fill(&self, area: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        window.paint_quad(fill(area + self.origin, color));
    }

    fn paint_lines(&self, rows: &Pane, columns: &Pane, window: &mut Window) {
        let grid = &self.grid;
        for row in grid.rows.visible(rows) {
            let row = (grid.rows.start(row), grid.rows.end(row));
            let mut line = grid.area((columns.start, columns.end), row);
            line.origin.y = line.bottom() - GRIDLINE;
            line.size.height = GRIDLINE;
            self.fill(line, gridline(), window);
        }
        for column in grid.columns.visible(columns) {
            let column = (grid.columns.start(column), grid.columns.end(column));
            let mut line = grid.area(column, (rows.start, rows.end));
            line.origin.x = line.right() - GRIDLINE;
            line.size.width = GRIDLINE;
            self.fill(line, gridline(), window);
        }
    }

    fn paint_cells(&self, rows: &Pane, columns: &Pane, window: &mut Window, cx: &mut App) {
        let blocks = self.blocks(rows, columns, window);
        // No gridline runs through a merged area, or through text that crosses cells.
        for block in &blocks {
            if block.merged || block.reach != block.bounds {
                let mut area = block.reach;
                area.size = area.size - size(GRIDLINE, GRIDLINE);
                self.fill(area, white(), window);
            }
        }
        for block in &blocks {
            if let Some(color) = block.view.fill {
                self.fill(block.bounds, color_of(color), window);
            }
        }
        for block in &blocks {
            self.masked(block.reach, window, |window| {
                self.paint_text(block, window, cx)
            });
        }
    }

    fn paint_text(&self, block: &Block, window: &mut Window, cx: &mut App) {
        let zoom = self.grid.zoom;
        let line_height = px(LINE * zoom);
        let inner = block.bounds.extend(Edges {
            left: px(-PADDING * zoom),
            right: px(-PADDING * zoom),
            ..Default::default()
        });
        let height: Pixels = block
            .lines
            .iter()
            .map(|line| line.size(line_height).height)
            .sum();
        // Text sits at the bottom of its cell; what does not fit is cut below, not above.
        let mut origin = point(
            inner.left(),
            (inner.bottom() - GRIDLINE - height).max(inner.top()),
        );
        let align = match block.view.align {
            Align::Left => TextAlign::Left,
            Align::Center => TextAlign::Center,
            Align::Right => TextAlign::Right,
        };
        for line in &block.lines {
            _ = line.paint(
                origin + self.origin,
                line_height,
                align,
                Some(inner),
                window,
                cx,
            );
            origin.y += line.size(line_height).height;
        }
    }

    pub fn run(&self, text: &str, color: Hsla) -> TextRun {
        TextRun {
            len: text.len(),
            font: self.font.clone(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    fn paint_selection(&self, rows: &Pane, columns: &Pane, window: &mut Window, cx: &App) {
        let grid = &self.grid;
        let (_, range) = grid.book.selection();
        let (Some(rows), Some(columns)) = (
            grid.rows.stretch(rows, range.start.row, range.end.row),
            grid.columns
                .stretch(columns, range.start.col, range.end.col),
        ) else {
            return;
        };
        let mut area = grid.area(columns, rows) + self.origin;
        area.origin -= point(GRIDLINE, GRIDLINE);
        area.size = area.size + size(GRIDLINE, GRIDLINE);
        let ring = cx.theme().ring;
        let inside = if range.is_single() { 0.0 } else { 0.08 };
        window.paint_quad(quad(
            area,
            px(0.0),
            ring.opacity(inside),
            px(2.0),
            ring,
            BorderStyle::Solid,
        ));
    }

    fn paint_headers(&self, rows: &[Pane], columns: &[Pane], window: &mut Window, cx: &mut App) {
        let grid = &self.grid;
        let (_, range) = grid.book.selection();
        for pane in rows {
            let area = grid.row_header((pane.start, pane.end));
            self.masked(area, window, |window| {
                for row in grid.rows.visible(pane) {
                    let area = grid.row_header((grid.rows.start(row), grid.rows.end(row)));
                    let selected = (range.start.row..=range.end.row).contains(&row);
                    self.paint_header(area, (row + 1).to_string(), selected, window, cx);
                }
            });
        }
        for pane in columns {
            let area = grid.column_header((pane.start, pane.end));
            self.masked(area, window, |window| {
                for column in grid.columns.visible(pane) {
                    let stretch = (grid.columns.start(column), grid.columns.end(column));
                    let area = grid.column_header(stretch);
                    let selected = (range.start.col..=range.end.col).contains(&column);
                    self.paint_header(area, column_name(column), selected, window, cx);
                }
            });
        }
        let corner = grid
            .column_header((0.0, 0.0))
            .union(&grid.row_header((0.0, 0.0)));
        self.paint_header(corner, String::new(), false, window, cx);
    }

    fn paint_header(
        &self,
        area: Bounds<Pixels>,
        label: String,
        selected: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme = cx.theme();
        let color = if selected {
            theme.accent
        } else {
            theme.secondary
        };
        let text = theme.foreground;
        let mut background = quad(
            area + self.origin,
            px(0.0),
            color,
            px(0.0),
            gridline(),
            BorderStyle::Solid,
        );
        background.border_widths.right = GRIDLINE;
        background.border_widths.bottom = GRIDLINE;
        window.paint_quad(background);
        let run = self.run(&label, text);
        let line = window.text_system().shape_line(
            label.into(),
            px(HEADER_TEXT * self.grid.zoom),
            &[run],
            None,
        );
        _ = line.paint(
            area.origin + self.origin,
            area.size.height,
            TextAlign::Center,
            Some(area.size.width),
            window,
            cx,
        );
    }
}

/// The sheet is white in both palettes, and so are its lines black.
fn gridline() -> Hsla {
    black().opacity(0.1)
}

pub fn color_of([r, g, b]: [u8; 3]) -> Hsla {
    rgb(u32::from_be_bytes([0, r, g, b])).into()
}
