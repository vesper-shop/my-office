use ::spreadsheet::{Align, Cell, CellView, Range};
use gpui_kit::*;

use super::axis::Pane;
use super::paint::{PADDING, Painter, TEXT, color_of};

/// How many columns out of view a text may start that runs into it.
const REACH: u32 = 20;

/// A cell or a merged area.
pub struct Block {
    pub bounds: Bounds<Pixels>,
    /// Where its text is seen: also in the empty cells it runs into.
    pub reach: Bounds<Pixels>,
    pub merged: bool,
    pub view: CellView,
    pub lines: Vec<WrappedLine>,
}

impl Painter<'_> {
    /// With the cells out of view whose text runs into the pane.
    pub fn blocks(&self, rows: &Pane, columns: &Pane, window: &Window) -> Vec<Block> {
        let grid = &self.grid;
        let first = columns.first.saturating_sub(REACH);
        let last = (columns.last + REACH).min(Range::all().end.col);
        let merges = grid.book.merges(Range::new(
            Cell::new(rows.first, first),
            Cell::new(rows.last, last),
        ));
        let mut blocks: Vec<_> = merges
            .iter()
            .map(|merge| {
                let bounds = grid.range_bounds(*merge);
                let view = self.view(merge.start).unwrap_or_default();
                self.block(merge.start, view, bounds, Some(*merge), window)
            })
            .collect();
        for row in grid.rows.visible(rows) {
            let filled = |column: &u32| !grid.book.is_empty(Cell::new(row, *column));
            let before = (first..columns.first)
                .rev()
                .take_while(|column| grid.columns.adjoins(column + 1))
                .find(filled);
            let after = (columns.last + 1..=last)
                .take_while(|column| grid.columns.adjoins(*column))
                .find(filled);
            let cells = before
                .into_iter()
                .chain(grid.columns.visible(columns))
                .chain(after)
                .map(|column| Cell::new(row, column));
            for cell in cells {
                if merges.iter().any(|merge| merge.contains(cell)) {
                    continue;
                }
                if let Some(view) = self.view(cell) {
                    let bounds = grid.range_bounds(Range::cell(cell));
                    let mut block = self.block(cell, view, bounds, None, window);
                    if !block.view.number && !block.view.wrap {
                        block.reach = self.reach(cell, &block, &merges);
                    }
                    blocks.push(block);
                }
            }
        }
        blocks
    }

    fn view(&self, cell: Cell) -> Option<CellView> {
        let view = self.grid.book.cell(cell);
        match &self.typed {
            Some(typed) if self.grid.book.selection().0 == cell => Some(CellView {
                text: typed.to_string(),
                number: false,
                ..view.unwrap_or_default()
            }),
            _ => view,
        }
    }

    fn block(
        &self,
        cell: Cell,
        view: CellView,
        bounds: Bounds<Pixels>,
        merge: Option<Range>,
        window: &Window,
    ) -> Block {
        let room = bounds.size.width - px(2.0 * PADDING * self.grid.zoom);
        let mut lines = self.lay_out(&view, view.text.clone(), room, window);
        if view.number && width(&lines) > room {
            let digits = (room / self.glyph('0', &view, window)).max(1.0) as usize;
            let rounded = self.grid.book.rounded(cell, digits);
            lines = rounded
                .map(|text| self.lay_out(&view, text, room, window))
                .filter(|lines| width(lines) <= room)
                .unwrap_or_else(|| {
                    let marks = (room / self.glyph('#', &view, window)).max(1.0) as usize;
                    self.lay_out(&view, "#".repeat(marks), room, window)
                });
        }
        Block {
            bounds,
            reach: bounds,
            merged: merge.is_some(),
            view,
            lines,
        }
    }

    fn glyph(&self, glyph: char, view: &CellView, window: &Window) -> Pixels {
        width(&self.lay_out(view, glyph.to_string(), Pixels::MAX, window))
    }

    fn lay_out(
        &self,
        view: &CellView,
        text: String,
        room: Pixels,
        window: &Window,
    ) -> Vec<WrappedLine> {
        // Line breaks show only in cells that wrap.
        let text = if view.wrap {
            text
        } else {
            text.replace(['\n', '\r'], "")
        };
        let mut run = self.run(&text, view.color.map_or(black(), color_of));
        if view.bold {
            run.font.weight = FontWeight::BOLD;
        }
        if view.italic {
            run.font.style = FontStyle::Italic;
        }
        run.underline = view.underline.then(|| UnderlineStyle {
            thickness: px(1.0),
            ..Default::default()
        });
        run.strikethrough = view.strike.then(|| StrikethroughStyle {
            thickness: px(1.0),
            ..Default::default()
        });
        let size = px(TEXT * self.grid.zoom);
        let wrap = view.wrap.then_some(room);
        window
            .text_system()
            .shape_text(text.into(), size, &[run], wrap, None)
            .map(|lines| lines.into_vec())
            // Painting has nobody to report to: a cell whose text fails stays blank.
            .unwrap_or_default()
    }

    fn reach(&self, cell: Cell, block: &Block, merges: &[Range]) -> Bounds<Pixels> {
        let columns = &self.grid.columns;
        let bounds = block.bounds;
        let spare = bounds.size.width - width(&block.lines);
        let padding = px(PADDING * self.grid.zoom);
        let (left, right) = match block.view.align {
            Align::Left => (bounds.left(), bounds.right() - spare + 2.0 * padding),
            Align::Center => (
                bounds.left() + spare / 2.0 - padding,
                bounds.right() - spare / 2.0 + padding,
            ),
            Align::Right => (bounds.left() + spare - 2.0 * padding, bounds.right()),
        };
        let free = |column: u32| {
            let cell = Cell::new(cell.row, column);
            self.grid.book.is_empty(cell) && !merges.iter().any(|merge| merge.contains(cell))
        };
        let mut reach = (columns.start(cell.col), columns.end(cell.col));
        let at = |column: f32| self.grid.area((column, column), (0.0, 0.0)).left();
        for column in cell.col + 1..=Range::all().end.col {
            if at(reach.1) >= right || !columns.adjoins(column) || !free(column) {
                break;
            }
            reach.1 = columns.end(column);
        }
        for column in (0..cell.col).rev() {
            if at(reach.0) <= left || !columns.adjoins(column + 1) || !free(column) {
                break;
            }
            reach.0 = columns.start(column);
        }
        let row = (self.grid.rows.start(cell.row), self.grid.rows.end(cell.row));
        self.grid.area(reach, row)
    }
}

fn width(lines: &[WrappedLine]) -> Pixels {
    lines
        .iter()
        .map(|line| line.width())
        .fold(px(0.0), Pixels::max)
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use serde_json::json;

    use super::super::paint::LINE;
    use super::super::tests::Sheet;
    use super::*;
    use ::spreadsheet::Workbook;

    fn drawn(sheet: &mut Sheet, cell: Cell) -> Option<Block> {
        let view = sheet.view.clone();
        let mut drawn = None;
        sheet.step(|window, cx| {
            let view = view.read(cx);
            let painter = Painter {
                grid: view.grid(),
                origin: view.bounds.origin,
                font: window.text_style().font(),
                typed: None,
            };
            let (width, height) = painter.grid.room(view.bounds.size);
            let rows = painter.grid.rows.panes(height);
            let columns = painter.grid.columns.panes(width);
            let start = painter.grid.range_bounds(Range::cell(cell)).origin;
            let mut blocks = painter.blocks(&rows[0], &columns[0], window);
            blocks.retain(|block| block.bounds.origin == start);
            assert!(blocks.len() <= 1, "a cell drawn twice");
            drawn = blocks.pop();
        });
        drawn
    }

    fn text(block: &Block) -> String {
        let lines = block.lines.iter().map(|line| line.text.to_string());
        lines.collect()
    }

    fn bounds(sheet: &Sheet, range: &str) -> Bounds<Pixels> {
        let range = Range::parse(range).unwrap();
        sheet.view(|view| view.grid().range_bounds(range))
    }

    #[gpui_kit::test]
    fn long_text(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        let long = "a long title that runs on ".repeat(3);
        for (row, cell) in [(0, 3), (1, 1)] {
            book.set(Cell::new(row, 0), &long).unwrap();
            book.set(Cell::new(row, cell), "x").unwrap();
        }
        let mut sheet = Sheet::open(book, cx);
        let title = drawn(&mut sheet, Cell::new(0, 0)).unwrap();
        assert_eq!(text(&title), long);
        assert_eq!(title.reach, bounds(&sheet, "A1:C1"));
        let title = drawn(&mut sheet, Cell::new(1, 0)).unwrap();
        assert_eq!(title.reach, bounds(&sheet, "A2"));
    }

    #[gpui_kit::test]
    fn text_from_a_column_out_of_view(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        let long = "a long title that runs on ".repeat(8);
        book.set(Cell::default(), &long).unwrap();
        let mut sheet = Sheet::open(book, cx);
        sheet.scroll(-200.0, 0.0);
        let title = drawn(&mut sheet, Cell::default()).unwrap();
        assert_eq!(text(&title), long);
    }

    #[gpui_kit::test]
    fn narrow_numbers(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        for (row, input) in ["1234567890123", "0.123456789012", "2026-12-25"]
            .into_iter()
            .enumerate()
        {
            book.set(Cell::new(row as u32, 0), input).unwrap();
        }
        book.run("home.columnWidth", json!({ "cols": "A:A", "width": 60 }))
            .unwrap();
        let mut sheet = Sheet::open(book, cx);
        let [large, long, date] =
            [0, 1, 2].map(|row| text(&drawn(&mut sheet, Cell::new(row, 0)).unwrap()));
        assert_eq!((large.as_str(), long.as_str()), ("1E+12", "0.1235"));
        assert!(date.chars().all(|mark| mark == '#'), "{date}");
    }

    #[gpui_kit::test]
    fn merged_cells(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        book.set(Cell::new(1, 1), "merged").unwrap();
        let merged = Range::parse("B2:D4").unwrap();
        book.select(merged.start, merged).unwrap();
        book.run("home.mergeCenter", json!({})).unwrap();
        let mut sheet = Sheet::open(book, cx);
        let block = drawn(&mut sheet, merged.start).unwrap();
        assert_eq!(text(&block), "merged");
        assert_eq!(block.reach, bounds(&sheet, "B2:D4"));
        assert!(drawn(&mut sheet, Cell::new(2, 2)).is_none());
    }

    #[gpui_kit::test]
    fn wrapped_text(cx: &mut TestAppContext) {
        let mut book = Workbook::new();
        book.set(Cell::default(), "several words in one narrow cell")
            .unwrap();
        book.run("home.wrapText", json!({})).unwrap();
        let mut sheet = Sheet::open(book, cx);
        let block = drawn(&mut sheet, Cell::default()).unwrap();
        assert_eq!(block.reach, bounds(&sheet, "A1"));
        assert!(block.lines[0].size(px(LINE)).height > px(LINE));
    }
}
