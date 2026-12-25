use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdf::{Pdf, Stroke};
use tempfile::TempDir;

const ONE_PAGE: &str = "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

fn one_page() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("one.pdf");
    std::fs::write(&path, ONE_PAGE).unwrap();
    (dir, path)
}

fn annotations(path: &Path) -> usize {
    let mut session = pdfcraft_engine::Session::new();
    let bytes = Arc::new(std::fs::read(path).unwrap());
    let id = session.open("out.pdf", None, bytes, None).unwrap();
    session.get(id).unwrap().info.annotations.len()
}

#[test]
fn edited_file() {
    let (dir, path) = one_page();
    let mut pdf = Pdf::open(&path).unwrap();
    assert_eq!(pdf.page_sizes(), vec![(200.0, 100.0)]);
    let page = pdf.render_page(0, 1.0).unwrap();
    assert_eq!((page.width(), page.height()), (200, 100));

    pdf.rotate(0, 90).unwrap();
    assert!(pdf.is_dirty());
    assert_eq!(pdf.page_sizes(), vec![(100.0, 200.0)]);
    assert_eq!(pdf.render_page(0, 1.0).unwrap().width(), 100);
    pdf.duplicate(0).unwrap();
    assert_eq!(pdf.page_sizes().len(), 2);

    let out = dir.path().join("out.pdf");
    pdf.save(&out).unwrap();
    assert!(!pdf.is_dirty());
    assert_eq!(Pdf::open(&out).unwrap().page_sizes().len(), 2);
}

#[test]
fn file_replaced_whole() {
    let (dir, path) = one_page();
    let before = dir.path().join("before.pdf");
    std::fs::hard_link(&path, &before).unwrap();
    let mut pdf = Pdf::open(&path).unwrap();
    pdf.duplicate(0).unwrap();
    pdf.save(&path).unwrap();
    assert_eq!(Pdf::open(&path).unwrap().page_sizes().len(), 2);
    assert_eq!(std::fs::read_to_string(&before).unwrap(), ONE_PAGE);

    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();
    pdf.duplicate(0).unwrap();
    assert!(pdf.save(&path).unwrap_err().contains("read-only"));
    assert!(pdf.is_dirty());
}

#[test]
fn drawn_and_typed_comments() {
    let (dir, path) = one_page();
    let mut pdf = Pdf::open(&path).unwrap();
    let blank = pdf.render_page(0, 1.0).unwrap();
    pdf.draw(0, Stroke::Ink, &[[20.0, 20.0], [60.0, 40.0], [100.0, 20.0]])
        .unwrap();
    pdf.draw(0, Stroke::Highlight, &[[20.0, 70.0], [120.0, 70.0]])
        .unwrap();
    pdf.type_text(0, [120.0, 30.0], "Hi").unwrap();
    let refused = pdf.type_text(0, [120.0, 60.0], "已审阅").unwrap_err();
    assert!(refused.contains("can't draw"), "{refused}");
    assert!(pdf.is_dirty());
    let marked = pdf.render_page(0, 1.0).unwrap();
    // Ink is drawn where it was put: near the top-left of the page, y down.
    let inked = (36..45).any(|x| (26..35).any(|y| marked.get_pixel(x, y) != blank.get_pixel(x, y)));
    assert!(inked);
    let typed =
        (122..135).any(|x| (32..42).any(|y| marked.get_pixel(x, y) != blank.get_pixel(x, y)));
    assert!(typed);
    assert_eq!(marked.get_pixel(190, 95), blank.get_pixel(190, 95));

    let out = dir.path().join("out.pdf");
    pdf.save(&out).unwrap();
    // The pen and highlighter marks are comments; the text is page content.
    assert_eq!(annotations(&out), 2);
}

#[test]
fn fonts_by_script() {
    let (dir, path) = one_page();
    let mut pdf = Pdf::open(&path).unwrap();
    let blank = pdf.render_page(0, 1.0).unwrap();
    assert!(pdf.type_text(0, [20.0, 30.0], "你好").is_err());
    assert!(pdf.use_font(0, b"not a font".to_vec()).is_err());
    pdf.use_font(0, pdfcraft_fonts::INTER_REGULAR.to_vec())
        .unwrap();
    assert!(pdf.type_text(0, [20.0, 30.0], "你好").is_err());
    pdf.type_text(0, [20.0, 30.0], "Привет").unwrap();
    let typed = pdf.render_page(0, 1.0).unwrap();
    assert!((20..60).any(|x| (30..44).any(|y| typed.get_pixel(x, y) != blank.get_pixel(x, y))));
    let out = dir.path().join("out.pdf");
    pdf.save(&out).unwrap();
    assert!(Pdf::open(&out).is_ok());
}
