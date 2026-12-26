//! Spreadsheets on the GridCraft engine. Lines are measured in pixels at 100 % zoom.

use std::path::{Path, PathBuf};

use gridcraft_engine::model::{Sheet, Visibility};
use gridcraft_engine::{DocState, Session, display, io::FileKind};
use serde_json::{Value, json};

pub use self::cell::{Align, CellView};
pub use gridcraft_engine::core::{CellRef as Cell, RangeRef as Range};
pub use gridcraft_engine::model::LineIndex as Lines;

mod cell;

/// Plain text and HTML, which the engine also reads, open as documents.
pub const EXTENSIONS: &[&str] = &[
    "xlsx", "xlsm", "xltx", "xltm", "xls", "xlt", "xlsb", "ods", "csv", "tsv", "slk",
];
pub const READ_ONLY: &[&str] = &["xls", "xlt", "xlsb", "ods", "slk"];

pub struct Workbook {
    session: Session,
    geometry: Geometry,
}

/// Kept until the sheet changes, because building it visits every row that is hidden or has a
/// height of its own.
struct Geometry {
    /// The revision and the sheet, once one has been measured.
    of: Option<(u64, usize)>,
    rows: Lines,
    columns: Lines,
}

impl Geometry {
    fn new(of: Option<(u64, usize)>, sheet: &Sheet) -> Self {
        let end = Range::all().end;
        Self {
            of,
            rows: Lines::new(&sheet.rows, sheet.default_row_height, end.row + 1),
            columns: Lines::new(&sheet.cols, sheet.default_col_width, end.col + 1),
        }
    }
}

impl Workbook {
    pub fn new() -> Self {
        let mut session = Session::new();
        session.new_workbook();
        Self::with(session)
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let mut session = Session::new();
        session
            .execute("file.open", json!({ "path": path.to_string_lossy() }))
            .map_err(|e| e.to_string())?;
        // The engine forgets where a format that it only reads came from.
        let doc = session.doc_mut().map_err(|e| e.to_string())?;
        doc.path = Some(path.to_string_lossy().into_owned());
        Ok(Self::with(session))
    }

    fn with(session: Session) -> Self {
        let mut book = Self {
            session,
            geometry: Geometry::new(None, &Sheet::new("")),
        };
        book.measure();
        book
    }

    fn measure(&mut self) {
        if let Ok(doc) = self.session.doc() {
            let of = Some((doc.revision, doc.wb.active_sheet()));
            if self.geometry.of != of {
                self.geometry = Geometry::new(of, &doc.wb.sheets[doc.wb.active_sheet()]);
            }
        }
    }

    fn sheet(&self) -> Option<&Sheet> {
        self.session.doc().ok()?.wb.active()
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        let path = path.to_string_lossy();
        self.run("file.saveAs", json!({ "path": path }))?;
        // The engine never takes a text file for the workbook's own. It is, as long as it holds
        // every sheet.
        let text = matches!(
            FileKind::from_path(&path),
            Some(FileKind::Csv | FileKind::Tsv)
        );
        let doc = self.session.doc_mut().map_err(|e| e.to_string())?;
        if text && doc.wb.sheets.len() == 1 {
            doc.saved = doc.wb.clone();
            doc.path = Some(path.into_owned());
        }
        Ok(())
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.session.doc().ok()?.path.as_ref().map(PathBuf::from)
    }

    pub fn is_dirty(&self) -> bool {
        self.session.doc().is_ok_and(|doc| doc.is_dirty())
    }

    /// Index and name, without the hidden sheets.
    pub fn sheets(&self) -> Vec<(usize, String)> {
        let Ok(doc) = self.session.doc() else {
            return Vec::new();
        };
        let sheets = doc.wb.sheets.iter().enumerate();
        sheets
            .filter(|(_, sheet)| sheet.visibility == Visibility::Visible)
            .map(|(index, sheet)| (index, sheet.name.clone()))
            .collect()
    }

    pub fn active_sheet_id(&self) -> Option<u64> {
        self.sheet().map(|sheet| sheet.uid.get())
    }

    pub fn active_sheet(&self) -> usize {
        self.session.doc().map_or(0, |doc| doc.wb.active_sheet())
    }

    pub fn rows(&self) -> &Lines {
        &self.geometry.rows
    }

    pub fn columns(&self) -> &Lines {
        &self.geometry.columns
    }

    /// How many rows and columns do not scroll.
    pub fn frozen(&self) -> (u32, u32) {
        self.sheet()
            .and_then(|sheet| sheet.freeze)
            .unwrap_or_default()
    }

    /// The last used row and column.
    pub fn end(&self) -> Cell {
        self.sheet()
            .and_then(Sheet::used_range)
            .map_or_else(Cell::default, |used| used.end)
    }

    pub fn merges(&self, range: Range) -> Vec<Range> {
        let merges = self.sheet().map_or(&[][..], |sheet| &sheet.merges);
        merges
            .iter()
            .filter(|merge| merge.intersects(&range))
            .copied()
            .collect()
    }

    /// A cell with only a style is empty too.
    pub fn is_empty(&self, at: Cell) -> bool {
        self.sheet()
            .and_then(|sheet| sheet.value_ref(at))
            .is_none_or(|value| value.is_empty())
    }

    pub fn is_checkbox(&self, at: Cell) -> bool {
        self.session.doc().is_ok_and(|doc| {
            let style = doc.wb.active().map(|sheet| sheet.style_id(at));
            style.is_some_and(|id| doc.wb.styles.get(id).num_fmt.as_str() == "checkbox")
        })
    }

    /// `None` for a cell that shows nothing.
    pub fn cell(&self, at: Cell) -> Option<CellView> {
        let book = &self.session.doc().ok()?.wb;
        CellView::new(book, book.active()?, at)
    }

    /// `None` if the format of the cell does not allow rounding.
    pub fn rounded(&self, at: Cell, width: usize) -> Option<String> {
        let book = &self.session.doc().ok()?.wb;
        cell::rounded(book, book.active()?, at, width)
    }

    /// The formula of a cell, or its value as typed.
    pub fn input(&self, at: Cell) -> String {
        let book = self.session.doc().ok().map(|doc| &doc.wb);
        book.and_then(|book| Some(display::edit_text(book, book.active()?, at)))
            .unwrap_or_default()
    }

    /// The active cell and the bounds of the selection.
    pub fn selection(&self) -> (Cell, Range) {
        self.session.doc().map_or_else(
            |_| Default::default(),
            |doc| (doc.selection.active, doc.selection.bounds()),
        )
    }

    /// Cells merged into one count as one.
    pub fn is_one_cell_selected(&self) -> bool {
        let one = |doc: &DocState| {
            let selection = &doc.selection;
            let merged = |sheet| selection.is_one_merged_cell(sheet);
            selection.is_single_cell() || doc.wb.active().is_some_and(merged)
        };
        self.session.doc().is_ok_and(one)
    }

    /// The corner that Shift and an arrow key move.
    pub fn moving_end(&self) -> Cell {
        self.session
            .doc()
            .map_or_else(|_| Cell::default(), |doc| doc.selection.moving_end())
    }

    pub fn select(&mut self, active: Cell, range: Range) -> Result<(), String> {
        let params = json!({ "range": range.a1(), "active": active.a1() });
        self.run("selection.set", params)?;
        // The command anchors the selection at its top left corner.
        let doc = self.session.doc_mut().map_err(|e| e.to_string())?;
        doc.selection.anchor = active;
        Ok(())
    }

    pub fn set(&mut self, at: Cell, input: &str) -> Result<(), String> {
        self.run("cell.set", json!({ "cell": at.a1(), "input": input }))
            .map(drop)
    }

    pub fn run(&mut self, id: &str, params: Value) -> Result<Value, String> {
        let result = self.session.execute(id, params).map_err(|e| e.to_string());
        self.measure();
        result
    }

    /// Shortcuts as the engine writes them (`Cmd+B`), with their command ids.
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
    let a1 = Cell::new(0, col).a1();
    a1.trim_end_matches(|c: char| c.is_ascii_digit())
        .to_string()
}
