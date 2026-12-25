use serde_json::json;
use spreadsheet::{Align, Cell, Range, Workbook, column_name};

fn at(a1: &str) -> Cell {
    Cell::parse(a1).unwrap()
}

fn text(book: &Workbook, a1: &str) -> String {
    book.cell(at(a1)).unwrap_or_default().text
}

fn select(book: &mut Workbook, a1: &str) {
    let range = Range::parse(a1).unwrap();
    book.select(range.start, range).unwrap();
}

#[test]
fn recalculated_formulas() {
    let mut book = Workbook::new();
    book.set(at("A1"), "2").unwrap();
    book.set(at("A2"), "3").unwrap();
    book.set(at("A3"), "=A1*A2").unwrap();
    assert_eq!(text(&book, "A3"), "6");
    assert_eq!(book.input(at("A3")), "=A1*A2");
    assert!(book.is_dirty());
    assert_eq!(column_name(27), "AB");
}

#[test]
fn alignment_by_value() {
    let mut book = Workbook::new();
    for (row, (input, align)) in [
        ("文字", Align::Left),
        ("2", Align::Right),
        ("=1/0", Align::Center),
        ("TRUE", Align::Center),
    ]
    .into_iter()
    .enumerate()
    {
        let cell = Cell::new(row as u32, 0);
        book.set(cell, input).unwrap();
        assert_eq!(book.cell(cell).unwrap().align, align, "{input}");
    }
}

#[test]
fn styles_of_whole_columns() {
    let mut book = Workbook::new();
    book.set(at("B2"), "2").unwrap();
    select(&mut book, "B:B");
    book.run("home.bold", json!({})).unwrap();
    book.run("home.alignLeft", json!({})).unwrap();
    book.run("home.fillColor", json!({ "color": "#FFFF00" }))
        .unwrap();
    book.set(at("B9"), "9").unwrap();
    let cell = book.cell(at("B9")).unwrap();
    assert!(cell.bold);
    assert_eq!(cell.align, Align::Left);
    let empty = book.cell(at("B20")).unwrap();
    assert_eq!(empty.fill, Some([255, 255, 0]));
    assert!(!book.cell(at("A1")).unwrap_or_default().bold);
}

#[test]
fn numbers_rounded_to_a_width() {
    let mut book = Workbook::new();
    book.set(at("A1"), "=2/3").unwrap();
    book.set(at("A2"), "1234567").unwrap();
    book.set(at("A3"), "2026-12-25").unwrap();
    assert_eq!(book.rounded(at("A1"), 6).as_deref(), Some("0.6667"));
    assert_ne!(book.rounded(at("A2"), 4).as_deref(), Some("1234"));
    assert_eq!(book.rounded(at("A3"), 4), None);
}

#[test]
fn backward_selection() {
    let mut book = Workbook::new();
    book.select(at("C4"), Range::parse("B2:C4").unwrap())
        .unwrap();
    assert_eq!(book.selection(), (at("C4"), Range::parse("B2:C4").unwrap()));
    assert_eq!(book.moving_end(), at("B2"));
    book.run("selection.move", json!({ "dc": -1, "extend": true }))
        .unwrap();
    assert_eq!(book.selection(), (at("C4"), Range::parse("A2:C4").unwrap()));
}

#[test]
fn hidden_sheets() {
    let mut book = Workbook::new();
    book.run("home.insertSheet", json!({})).unwrap();
    book.run("home.insertSheet", json!({})).unwrap();
    book.run("sheet.hide", json!({ "sheet": 1 })).unwrap();
    let sheets: Vec<_> = book.sheets().into_iter().map(|(index, _)| index).collect();
    assert_eq!(sheets, [0, 2]);
}

#[test]
fn line_positions() {
    let mut book = Workbook::new();
    select(&mut book, "B3");
    book.run("home.rowHeight", json!({ "height": 60 })).unwrap();
    book.run("home.columnWidth", json!({ "width": 130 }))
        .unwrap();
    select(&mut book, "D5");
    book.run("home.hideRows", json!({})).unwrap();
    book.run("home.hideColumns", json!({})).unwrap();
    let size = |lines: &spreadsheet::Lines, line| lines.start(line + 1) - lines.start(line);
    assert!(size(book.rows(), 2) > size(book.rows(), 0));
    assert!(size(book.columns(), 1) > size(book.columns(), 0));
    assert_eq!(size(book.rows(), 4), 0.0);
    assert_eq!(size(book.columns(), 3), 0.0);
    assert_eq!(book.rows().at(book.rows().start(4)), 5);
}

#[test]
fn saved_formats() {
    let dir = tempfile::tempdir().unwrap();
    for extension in ["xlsx", "xlsm", "csv", "tsv"] {
        let path = dir.path().join("预算").with_extension(extension);
        let mut book = Workbook::new();
        book.set(at("A1"), "名称, \"quoted\"").unwrap();
        book.set(at("B1"), "1.5").unwrap();
        book.save(&path).unwrap();
        assert!(!book.is_dirty(), "{extension}");
        assert_eq!(book.path(), Some(path.clone()));
        let reopened = Workbook::open(&path).unwrap();
        assert_eq!(text(&reopened, "A1"), "名称, \"quoted\"", "{extension}");
        assert_eq!(text(&reopened, "B1"), "1.5", "{extension}");
    }
}

/// A text file holds one sheet, so the others are still to be saved.
#[test]
fn sheets_missing_from_a_text_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Workbook::new();
    book.run("home.insertSheet", json!({})).unwrap();
    book.set(at("A1"), "1").unwrap();
    book.save(&dir.path().join("book.csv")).unwrap();
    assert!(book.is_dirty());
}
