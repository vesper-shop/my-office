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
