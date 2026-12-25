use serde_json::json;
use spreadsheet::{Align, Workbook, column_name};

#[test]
fn formulas_recalculate() {
    let mut book = Workbook::new();
    book.set(0, 0, "2").unwrap();
    book.set(1, 0, "3").unwrap();
    book.set(2, 0, "=A1*A2").unwrap();
    assert_eq!(book.cell(2, 0).unwrap().text, "6");
    assert_eq!(book.cell(2, 0).unwrap().align, Align::Right);
    assert_eq!(book.input(2, 0), "=A1*A2");
    assert!(book.is_dirty());
    assert_eq!(column_name(27), "AB");
}

#[test]
fn selection_extends_from_anchor() {
    let mut book = Workbook::new();
    book.select(1, 1, false);
    book.select(3, 2, true);
    assert_eq!(book.selection(), ((1, 1), (1, 1, 3, 2)));
}

#[test]
fn saves_xlsx() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xlsx");
    let mut book = Workbook::new();
    book.set(0, 0, "hello").unwrap();
    book.save(&path).unwrap();
    assert!(!book.is_dirty());
    assert_eq!(book.path(), Some(path.clone()));
    let reopened = Workbook::open(&path).unwrap();
    assert_eq!(reopened.cell(0, 0).unwrap().text, "hello");
}

#[test]
fn positions_agree_with_the_sizes_of_the_lines_before_them() {
    let mut book = Workbook::new();
    book.select(2, 1, false);
    book.run("home.rowHeight", json!({ "height": 60 })).unwrap();
    book.run("home.columnWidth", json!({ "width": 30 }))
        .unwrap();
    book.select(4, 3, false);
    book.run("home.hideRows", json!({})).unwrap();
    book.run("home.hideColumns", json!({})).unwrap();
    assert_ne!(book.row_height(2), book.row_height(0));
    assert_eq!(book.row_height(4), 0.0);

    let (mut top, mut left) = (0.0, 0.0);
    for line in 0..12 {
        let (height, width) = (book.row_height(line), book.column_width(line));
        assert!((book.row_top(line) - top).abs() < 0.01);
        assert!((book.column_left(line) - left).abs() < 0.01);
        if height > 0.0 {
            assert_eq!(book.row_at(top + height / 2.0), line);
        }
        if width > 0.0 {
            assert_eq!(book.column_at(left + width / 2.0), line);
        }
        top += height;
        left += width;
    }
    assert_eq!(book.row_at(-5.0), 0);
}
