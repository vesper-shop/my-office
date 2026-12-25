use document::Document;

#[test]
fn typed_pages() {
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
fn saved_text() {
    let dir = tempfile::tempdir().unwrap();
    for (name, kept) in [
        ("note.docx", true),
        ("note.odt", true),
        ("note.rtf", true),
        ("note.txt", false),
        ("note.md", false),
        ("note.html", false),
    ] {
        let path = dir.path().join(name);
        let mut document = Document::new();
        document.insert("Round trip 往返").unwrap();
        document.save(&path).unwrap();
        // Formats that lose something are written as copies: the document is still unsaved.
        assert_eq!(document.is_dirty(), !kept, "{name}");
        assert_eq!(document.path(), kept.then_some(path.as_path()), "{name}");
        let reopened = Document::open(&path).unwrap();
        assert_eq!(reopened.text().trim_end(), "Round trip 往返", "{name}");
        assert_eq!(reopened.path(), Some(path.as_path()));
    }
}

#[test]
fn other_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.docx");
    std::fs::write(&path, "not a document").unwrap();
    assert!(Document::open(&path).is_err());
    assert!(Document::open(&dir.path().join("missing.docx")).is_err());
}
