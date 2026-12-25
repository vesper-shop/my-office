//! Spreadsheets on the GridCraft engine.
//!
//! The engine owns workbooks, formulas, recalculation, number formats and file formats. This
//! crate exposes what the shell draws and edits: sheet geometry in pixels at 100 % zoom, the
//! formatted text and basic style of a cell, the selection and cell input.

use std::path::{Path, PathBuf};

use gridcraft_engine::Session;
use gridcraft_engine::core::{CellRef, RangeRef};
use gridcraft_engine::model::{HAlign, PatternType};
use serde_json::{Value, json};

pub use gridcraft_engine::core::CellRef as Cell;

/// Workbook formats the engine opens. Plain text and HTML, which it also reads, open as documents.
pub const EXTENSIONS: &[&str] = &[
    "xlsx", "xlsm", "xltx", "xltm", "xls", "xlt", "xlsb", "ods", "csv", "tsv", "slk",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// What a cell shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellView {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub align: Align,
    /// Text colour; `None` is automatic.
    pub color: Option<[u8; 3]>,
    /// Solid fill; `None` shows the grid.
    pub fill: Option<[u8; 3]>,
}

pub struct Workbook {
    session: Session,
}

impl Workbook {
    pub fn new() -> Self {
        let mut session = Session::new();
        session.new_workbook();
        Self { session }
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let mut session = Session::new();
        session
            .execute("file.open", json!({ "path": path.to_string_lossy() }))
            .map_err(|e| e.to_string())?;
        Ok(Self { session })
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        self.run("file.saveAs", json!({ "path": path.to_string_lossy() }))
            .map(drop)
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.session.doc().ok()?.path.as_ref().map(PathBuf::from)
    }

    pub fn is_dirty(&self) -> bool {
        self.session.doc().is_ok_and(|doc| doc.is_dirty())
    }

    pub fn revision(&self) -> u64 {
        self.session.doc().map_or(0, |doc| doc.revision)
    }

    pub fn sheets(&self) -> Vec<String> {
        self.session
            .doc()
            .map(|doc| doc.wb.sheets.iter().map(|s| s.name.clone()).collect())
            .unwrap_or_default()
    }

    pub fn active_sheet(&self) -> usize {
        self.session.doc().map_or(0, |doc| doc.wb.active_sheet())
    }

    pub fn activate_sheet(&mut self, index: usize) {
        let _ = self.run("sheet.activate", json!({ "sheet": index }));
    }

    pub fn add_sheet(&mut self) {
        let _ = self.run("home.insertSheet", json!({}));
    }

    /// Column width in pixels at 100 % zoom (0 when hidden).
    pub fn column_width(&self, col: u32) -> f32 {
        self.session.doc().map_or(64.0, |doc| {
            doc.wb.sheets[doc.wb.active_sheet()].col_width(col)
        })
    }

    /// Row height in pixels at 100 % zoom (0 when hidden).
    pub fn row_height(&self, row: u32) -> f32 {
        self.session.doc().map_or(20.0, |doc| {
            doc.wb.sheets[doc.wb.active_sheet()].row_height(row)
        })
    }

    /// The column `x` pixels from the sheet's left edge at 100 % zoom.
    pub fn column_at(&self, x: f32) -> u32 {
        self.session.doc().map_or(0, |doc| {
            doc.wb.sheets[doc.wb.active_sheet()].col_at(f64::from(x))
        })
    }

    /// The row `y` pixels from the sheet's top edge at 100 % zoom.
    pub fn row_at(&self, y: f32) -> u32 {
        self.session.doc().map_or(0, |doc| {
            doc.wb.sheets[doc.wb.active_sheet()].row_at(f64::from(y))
        })
    }

    /// Where a column starts, in pixels at 100 % zoom.
    pub fn column_left(&self, col: u32) -> f32 {
        self.session.doc().map_or(0.0, |doc| {
            doc.wb.sheets[doc.wb.active_sheet()].col_left(col) as f32
        })
    }

    /// Where a row starts, in pixels at 100 % zoom.
    pub fn row_top(&self, row: u32) -> f32 {
        self.session.doc().map_or(0.0, |doc| {
            doc.wb.sheets[doc.wb.active_sheet()].row_top(row) as f32
        })
    }

    /// The last used row and column, at least the first screenful.
    pub fn extent(&self) -> (u32, u32) {
        let used = self
            .session
            .doc()
            .ok()
            .and_then(|doc| doc.wb.sheets[doc.wb.active_sheet()].used_range());
        used.map_or((0, 0), |r| (r.end.row, r.end.col))
    }

    pub fn cell(&self, row: u32, col: u32) -> Option<CellView> {
        let doc = self.session.doc().ok()?;
        let wb = &doc.wb;
        let sheet = &wb.sheets[wb.active_sheet()];
        let at = CellRef::new(row, col);
        let text = gridcraft_engine::display::cell_text(wb, sheet, at);
        let cell = sheet.cell(at);
        if text.is_empty() && cell.is_none() {
            return None;
        }
        let style = wb.styles.get(cell.map(|c| c.style).unwrap_or_default());
        let numeric = cell.is_some_and(|c| c.value.is_number());
        let align = match style.align.h {
            HAlign::Center | HAlign::CenterAcross | HAlign::Distributed => Align::Center,
            HAlign::Right => Align::Right,
            HAlign::General if numeric => Align::Right,
            _ => Align::Left,
        };
        let fill = (style.fill.pattern == PatternType::Solid)
            .then(|| style.fill.fg.resolve(&wb.theme))
            .flatten();
        Some(CellView {
            text,
            bold: style.font.bold,
            italic: style.font.italic,
            underline: style.font.underline != Default::default(),
            align,
            color: style.font.color.resolve(&wb.theme),
            fill,
        })
    }

    /// What the formula bar shows for a cell: its formula, or its value as typed.
    pub fn input(&self, row: u32, col: u32) -> String {
        let Ok(doc) = self.session.doc() else {
            return String::new();
        };
        let sheet = &doc.wb.sheets[doc.wb.active_sheet()];
        gridcraft_engine::display::edit_text(&doc.wb, sheet, CellRef::new(row, col))
    }

    /// The active cell and the bounds of the selection: (row, col), (top, left, bottom, right).
    pub fn selection(&self) -> ((u32, u32), (u32, u32, u32, u32)) {
        let Ok(doc) = self.session.doc() else {
            return ((0, 0), (0, 0, 0, 0));
        };
        let active = doc.selection.active;
        let b = doc.selection.bounds();
        (
            (active.row, active.col),
            (b.start.row, b.start.col, b.end.row, b.end.col),
        )
    }

    pub fn select(&mut self, row: u32, col: u32, extend: bool) {
        let at = CellRef::new(row, col);
        let params = if extend {
            let anchor = self.session.doc().map(|d| d.selection.anchor).unwrap_or(at);
            json!({ "range": RangeRef::new(anchor, at).a1(), "active": anchor.a1() })
        } else {
            json!({ "range": at.a1() })
        };
        let _ = self.run("selection.set", params);
    }

    /// Enters text, a number or `=formula` into a cell.
    pub fn set(&mut self, row: u32, col: u32, input: &str) -> Result<(), String> {
        self.run(
            "cell.set",
            json!({ "cell": CellRef::new(row, col).a1(), "input": input }),
        )
        .map(drop)
    }

    pub fn run(&mut self, id: &str, params: Value) -> Result<Value, String> {
        self.session.execute(id, params).map_err(|e| e.to_string())
    }

    /// Default shortcuts as the engine declares them (`Cmd+B`), with their command ids.
    pub fn shortcuts() -> Vec<(&'static str, &'static str)> {
        gridcraft_engine::command_specs()
            .iter()
            .filter_map(|spec| {
                Some((
                    if cfg!(target_os = "macos") {
                        spec.shortcut_mac.or(spec.shortcut)
                    } else {
                        spec.shortcut
                    }?,
                    spec.id,
                ))
            })
            .collect()
    }
}

impl Default for Workbook {
    fn default() -> Self {
        Self::new()
    }
}

/// `A`, `B`, … `AA` for a zero-based column.
pub fn column_name(col: u32) -> String {
    let a1 = CellRef::new(0, col).a1();
    a1.trim_end_matches(|c: char| c.is_ascii_digit())
        .to_string()
}
