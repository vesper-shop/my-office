//! The rows or the columns of the grid, in pixels at 100 % zoom.

use ::spreadsheet::Lines;

pub struct Axis<'a> {
    lines: &'a Lines,
    /// Lines before this one do not scroll.
    frozen: u32,
    scroll: f64,
}

/// Lines that scroll together, and the stretch of the grid they are seen in.
pub struct Pane {
    pub first: u32,
    pub last: u32,
    pub start: f32,
    pub end: f32,
}

impl<'a> Axis<'a> {
    pub fn new(lines: &'a Lines, frozen: u32, scroll: f64) -> Self {
        Self {
            lines,
            frozen,
            scroll,
        }
    }

    fn split(&self) -> f64 {
        self.lines.start(self.frozen)
    }

    pub fn start(&self, line: u32) -> f32 {
        let start = self.lines.start(line);
        let scroll = if line < self.frozen { 0.0 } else { self.scroll };
        (start - scroll) as f32
    }

    pub fn size(&self, line: u32) -> f32 {
        (self.lines.start(line + 1) - self.lines.start(line)) as f32
    }

    pub fn end(&self, line: u32) -> f32 {
        self.start(line) + self.size(line)
    }

    pub fn at(&self, offset: f32) -> u32 {
        let offset = f64::from(offset);
        let in_place = self.frozen > 0 && offset < self.split();
        self.lines.at(if in_place {
            offset
        } else {
            offset + self.scroll
        })
    }

    pub fn visible(&self, pane: &Pane) -> impl Iterator<Item = u32> + use<'a> {
        self.lines.visible(pane.first, pane.last)
    }

    /// The frozen lines, if any, then those that scroll.
    pub fn panes(&self, length: f32) -> Vec<Pane> {
        let split = (self.split() as f32).min(length);
        let mut panes = Vec::with_capacity(2);
        if split > 0.0 {
            panes.push(Pane {
                first: 0,
                last: self.frozen - 1,
                start: 0.0,
                end: split,
            });
        }
        if split < length {
            panes.push(Pane {
                first: self.lines.at(self.split() + self.scroll),
                last: self.at(length),
                start: split,
                end: length,
            });
        }
        panes
    }

    /// Whether `line` is drawn next to the line before it, which the scrolled lines may cover.
    pub fn adjoins(&self, line: u32) -> bool {
        line != self.frozen || self.scroll == 0.0
    }

    /// Reaches past the edge of the pane where the lines go on beyond it.
    pub fn stretch(&self, pane: &Pane, first: u32, last: u32) -> Option<(f32, f32)> {
        const BEYOND: f32 = 4.0;
        if first > pane.last || last < pane.first {
            return None;
        }
        let start = if first < pane.first {
            pane.start - BEYOND
        } else {
            self.start(first)
        };
        let end = if last > pane.last {
            pane.end + BEYOND
        } else {
            self.end(last)
        };
        Some((start, end))
    }

    /// Shows the start of a line that is longer than the view.
    pub fn reveal(&self, line: u32, length: f32) -> f64 {
        if line < self.frozen {
            return self.scroll;
        }
        let (start, end) = (self.lines.start(line), self.lines.start(line + 1));
        self.scroll
            .max(end - f64::from(length))
            .min(start - self.split())
    }

    pub fn bounded(&self, length: f32) -> f64 {
        let last = self.lines.at(f64::MAX);
        let limit = self.lines.start(last + 1) - f64::from(length);
        self.scroll.min(limit).max(0.0)
    }
}
