use ::spreadsheet::{Cell, Range, Workbook};
use gpui_kit::*;

use super::axis::Axis;

const ROW_HEADER: f32 = 48.0;
const COLUMN_HEADER: f32 = 22.0;

/// Positions are from the grid's corner, in window pixels.
pub struct Grid<'a> {
    pub book: &'a Workbook,
    pub rows: Axis<'a>,
    pub columns: Axis<'a>,
    pub zoom: f32,
}

/// What a press on the grid selects, and dragging on extends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Cells,
    Rows,
    Columns,
    Sheet,
}

impl Part {
    pub fn range(self, from: Cell, to: Cell) -> Range {
        let end = Range::all().end;
        match self {
            Part::Cells => Range::new(from, to),
            Part::Rows => Range::new(Cell::new(from.row, 0), Cell::new(to.row, end.col)),
            Part::Columns => Range::new(Cell::new(0, from.col), Cell::new(end.row, to.col)),
            Part::Sheet => Range::all(),
        }
    }
}

impl<'a> Grid<'a> {
    pub fn new(book: &'a Workbook, scroll: Point<f64>, zoom: f32) -> Self {
        let (rows, columns) = book.frozen();
        Self {
            book,
            rows: Axis::new(book.rows(), rows, scroll.y),
            columns: Axis::new(book.columns(), columns, scroll.x),
            zoom,
        }
    }

    /// What is left for cells, at 100 % zoom.
    pub fn room(&self, size: Size<Pixels>) -> (f32, f32) {
        (
            f32::from(size.width) / self.zoom - ROW_HEADER,
            f32::from(size.height) / self.zoom - COLUMN_HEADER,
        )
    }

    pub fn bounded(&self, size: Size<Pixels>) -> Point<f64> {
        let (width, height) = self.room(size);
        point(self.columns.bounded(width), self.rows.bounded(height))
    }

    pub fn reveal(&self, cell: Cell, size: Size<Pixels>) -> Point<f64> {
        let (width, height) = self.room(size);
        point(
            self.columns.reveal(cell.col, width),
            self.rows.reveal(cell.row, height),
        )
    }

    /// How many rows Page Up and Page Down pass.
    pub fn page(&self, size: Size<Pixels>) -> u32 {
        let panes = self.rows.panes(self.room(size).1);
        panes
            .last()
            .map_or(1, |pane| (pane.last - pane.first).max(1))
    }

    pub fn hit(&self, position: Point<Pixels>) -> (Part, Cell) {
        let x = f32::from(position.x) / self.zoom - ROW_HEADER;
        let y = f32::from(position.y) / self.zoom - COLUMN_HEADER;
        let part = match (x < 0.0, y < 0.0) {
            (false, false) => Part::Cells,
            (true, false) => Part::Rows,
            (false, true) => Part::Columns,
            (true, true) => Part::Sheet,
        };
        let cell = Cell::new(self.rows.at(y), self.columns.at(x));
        let merges = self.book.merges(Range::cell(cell));
        // Only the first of the merged cells has a value.
        (part, merges.first().map_or(cell, |merge| merge.start))
    }

    /// With the cells merged into it.
    pub fn bounds(&self, cell: Cell) -> Bounds<Pixels> {
        let merges = self.book.merges(Range::cell(cell));
        self.range_bounds(merges.first().copied().unwrap_or(Range::cell(cell)))
    }

    pub fn range_bounds(&self, range: Range) -> Bounds<Pixels> {
        self.area(
            (
                self.columns.start(range.start.col),
                self.columns.end(range.end.col),
            ),
            (
                self.rows.start(range.start.row),
                self.rows.end(range.end.row),
            ),
        )
    }

    /// A stretch of columns by a stretch of rows, both from the first cell at 100 % zoom.
    pub fn area(&self, (left, right): (f32, f32), (top, bottom): (f32, f32)) -> Bounds<Pixels> {
        let at = |x: f32, y: f32| {
            point(
                px((ROW_HEADER + x) * self.zoom),
                px((COLUMN_HEADER + y) * self.zoom),
            )
        };
        Bounds::from_corners(at(left, top), at(right, bottom))
    }

    pub fn row_header(&self, rows: (f32, f32)) -> Bounds<Pixels> {
        self.area((-ROW_HEADER, 0.0), rows)
    }

    pub fn column_header(&self, columns: (f32, f32)) -> Bounds<Pixels> {
        self.area(columns, (-COLUMN_HEADER, 0.0))
    }
}
