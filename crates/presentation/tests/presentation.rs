use presentation::{Gesture, Presentation};
use serde_json::json;

#[test]
fn new_presentation_renders_its_first_slide() {
    let deck = Presentation::new();
    assert_eq!(deck.slide_count(), 1);
    assert!(!deck.is_dirty());
    let (w, h) = deck.slide_size();
    let image = deck.render(0, 0.25, true).unwrap();
    assert_eq!(image.width(), (w * 0.25).round() as u32);
    assert_eq!(image.height(), (h * 0.25).round() as u32);
}

#[test]
fn slides_are_added_and_typed_into() {
    let mut deck = Presentation::new();
    deck.run("slide.new", json!({})).unwrap();
    assert_eq!(deck.slide_count(), 2);
    assert_eq!(deck.current_slide(), 1);
    let (w, h) = deck.slide_size();
    deck.pointer(Gesture::DoubleClick, w / 2.0, h * 0.2, false, 4.0);
    assert!(deck.is_editing_text());
    deck.insert("Title").unwrap();
    assert!(deck.overlay().caret.is_some());
    assert!(deck.is_dirty());
}

#[test]
fn dragging_a_corner_handle_resizes_the_shape() {
    let mut deck = Presentation::new();
    let (w, h) = deck.slide_size();
    deck.pointer(Gesture::DoubleClick, w / 2.0, h * 0.35, false, 4.0);
    deck.run("text.exit", json!({})).unwrap();
    let frame = deck
        .overlay()
        .selected
        .pop()
        .expect("the placeholder is selected");
    assert!(frame.resizable);
    let [x, y] = frame.handles[4];
    deck.pointer(Gesture::Down, x, y, false, 4.0);
    deck.pointer(Gesture::Drag, x + 40.0, y + 30.0, false, 4.0);
    deck.pointer(Gesture::Up, x + 40.0, y + 30.0, false, 4.0);
    let resized = deck.overlay().selected.pop().unwrap();
    assert_eq!(resized.handles[0], frame.handles[0]);
    // The engine may snap the edge to a guide a few points away.
    assert!(
        (resized.handles[4][0] - (x + 40.0)).abs() < 4.0,
        "{resized:?}"
    );
    assert!(
        (resized.handles[4][1] - (y + 30.0)).abs() < 4.0,
        "{resized:?}"
    );
}

#[test]
fn saves_pptx() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deck.pptx");
    let mut deck = Presentation::new();
    deck.run("slide.new", json!({})).unwrap();
    deck.save(&path).unwrap();
    assert!(!deck.is_dirty());
    assert_eq!(deck.path(), Some(path.clone()));
    assert_eq!(Presentation::open(&path).unwrap().slide_count(), 2);
}
