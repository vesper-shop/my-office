use document::Document;

#[test]
fn typing_paginates_and_renders() {
    let mut document = Document::new();
    document.insert("Hello").unwrap();
    assert!(document.is_dirty());
    assert_eq!(document.text().trim_end(), "Hello");
    assert_eq!(document.page_sizes().len(), 1);
    assert_eq!(document.caret().unwrap().page, 0);
    let page = document.render_page(0, 0.5).unwrap();
    assert!(page.width() > 100 && page.height() > 100);
}

#[test]
fn saves_and_reopens_docx() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.docx");
    let mut document = Document::new();
    document.insert("Round trip").unwrap();
    document.save(&path).unwrap();
    assert!(!document.is_dirty());
    assert_eq!(document.path(), Some(path.as_path()));
    let reopened = Document::open(&path).unwrap();
    assert_eq!(reopened.path(), Some(path.as_path()));
}
