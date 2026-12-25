use presentation::{Frame, Gesture, Mods, Presentation};
use serde_json::json;

fn edit_title(deck: &mut Presentation) {
    let (w, h) = deck.slide_size();
    deck.pointer(Gesture::DoubleClick, w / 2.0, h * 0.35, false, 4.0);
    assert!(deck.is_editing_text());
}

fn selected(deck: &Presentation) -> Frame {
    deck.overlay().selected.pop().expect("a selected shape")
}

fn title(deck: &mut Presentation) -> String {
    edit_title(deck);
    deck.run("edit.selectAll", json!({})).unwrap();
    let copied = deck.run("edit.copy", json!({})).unwrap();
    copied["text"].as_str().unwrap_or_default().to_string()
}

#[test]
fn first_slide() {
    let deck = Presentation::new();
    assert_eq!(deck.slide_count(), 1);
    assert!(!deck.is_dirty());
    let (w, h) = deck.slide_size();
    let image = deck.render(0, 0.25, true).unwrap();
    assert_eq!(image.width(), (w * 0.25).round() as u32);
    assert_eq!(image.height(), (h * 0.25).round() as u32);
}

#[test]
fn added_slides() {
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
fn dragged_corner_handle() {
    let mut deck = Presentation::new();
    edit_title(&mut deck);
    deck.run("text.exit", json!({})).unwrap();
    let frame = selected(&deck);
    assert!(frame.resizable);
    let [x, y] = frame.handles[4];
    deck.pointer(Gesture::Down, x, y, false, 4.0);
    deck.pointer(Gesture::Drag, x + 40.0, y + 30.0, false, 4.0);
    deck.pointer(Gesture::Up, x + 40.0, y + 30.0, false, 4.0);
    let resized = selected(&deck);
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
fn arrow_keys() {
    let mut deck = Presentation::new();
    deck.run("slide.new", json!({})).unwrap();
    deck.go(0);
    edit_title(&mut deck);
    deck.key("escape", Mods::default()).unwrap();
    let before = selected(&deck).handles[0];
    deck.key("right", Mods::default()).unwrap();
    assert!(selected(&deck).handles[0][0] > before[0]);
    assert_eq!(deck.current_slide(), 0);
    deck.key("escape", Mods::default()).unwrap();
    deck.key("right", Mods::default()).unwrap();
    assert_eq!(deck.current_slide(), 1);
}

#[test]
fn selected_text() {
    let mut deck = Presentation::new();
    edit_title(&mut deck);
    deck.insert("Quarterly").unwrap();
    assert!(deck.overlay().text.is_empty());
    deck.run("edit.selectAll", json!({})).unwrap();
    let frame = selected(&deck);
    let text = deck.overlay().text;
    assert_eq!(text.len(), 1);
    for [x, y] in text[0] {
        assert!((frame.handles[0][0]..=frame.handles[4][0]).contains(&x));
        assert!((frame.handles[0][1]..=frame.handles[4][1]).contains(&y));
    }
}

#[test]
fn composed_text() {
    let mut deck = Presentation::new();
    edit_title(&mut deck);
    deck.compose("ni").unwrap();
    deck.compose("ni hao").unwrap();
    assert!(deck.is_composing());
    assert_eq!(deck.overlay().composition.len(), 1);
    deck.insert("你好").unwrap();
    assert!(!deck.is_composing());
    assert!(deck.overlay().composition.is_empty());
    assert_eq!(title(&mut deck), "你好");
    deck.run("edit.undo", json!({})).unwrap();
    assert_eq!(title(&mut deck), "");
}

#[test]
fn cancelled_composition() {
    let mut deck = Presentation::new();
    edit_title(&mut deck);
    deck.compose("ni").unwrap();
    deck.compose("").unwrap();
    assert!(!deck.is_composing());
    assert_eq!(title(&mut deck), "");
}

#[test]
fn text_typed_over_a_selected_shape() {
    let mut deck = Presentation::new();
    edit_title(&mut deck);
    deck.insert("Old").unwrap();
    deck.key("escape", Mods::default()).unwrap();
    deck.insert("New").unwrap();
    assert_eq!(title(&mut deck), "New");
}

#[test]
fn dragged_marquee() {
    let mut deck = Presentation::new();
    let (w, h) = deck.slide_size();
    deck.pointer(Gesture::Down, 2.0, 2.0, false, 4.0);
    deck.pointer(Gesture::Drag, w - 2.0, h - 2.0, false, 4.0);
    assert_eq!(deck.overlay().marquee, Some([2.0, 2.0, w - 2.0, h - 2.0]));
    deck.pointer(Gesture::Up, w - 2.0, h - 2.0, false, 4.0);
    assert_eq!(deck.overlay().marquee, None);
    assert_eq!(deck.overlay().selected.len(), 2);
}

#[test]
fn slide_keys() {
    let mut deck = Presentation::new();
    deck.run("slide.new", json!({})).unwrap();
    let other = deck.slide_key(1);
    deck.go(0);
    edit_title(&mut deck);
    let mut keys = Vec::new();
    for _ in 0..50 {
        deck.insert("a").unwrap();
        let key = deck.slide_key(0);
        assert!(!keys.contains(&key));
        keys.push(key);
        // The next edit drops this one, and its slide with it.
        deck.run("edit.undo", json!({})).unwrap();
    }
    assert_eq!(deck.slide_key(1), other);
    assert_eq!(deck.slide_key(2), None);
}

#[test]
fn shape_within_a_group() {
    let mut deck = Presentation::new();
    deck.run("edit.selectAll", json!({})).unwrap();
    deck.run("arrange.group", json!({})).unwrap();
    let group = selected(&deck);
    let [x, y] = group.handles[0];
    deck.pointer(Gesture::Down, x + 60.0, y + 30.0, false, 4.0);
    deck.pointer(Gesture::Up, x + 60.0, y + 30.0, false, 4.0);
    deck.pointer(Gesture::DoubleClick, x + 60.0, y + 30.0, false, 4.0);
    let shape = selected(&deck);
    assert!(shape.handles[4][1] < group.handles[4][1]);
}

#[test]
fn saved_formats() {
    let dir = tempfile::tempdir().unwrap();
    for extension in ["pptx", "potx", "ppsx"] {
        let path = dir.path().join("季度").with_extension(extension);
        let mut deck = Presentation::new();
        edit_title(&mut deck);
        deck.insert("季度总结").unwrap();
        deck.run("slide.new", json!({})).unwrap();
        deck.save(&path).unwrap();
        assert!(!deck.is_dirty());
        assert_eq!(deck.path(), Some(path.clone()));
        let mut reopened = Presentation::open(&path).unwrap();
        assert_eq!(reopened.slide_count(), 2, "{extension}");
        assert_eq!(title(&mut reopened), "季度总结", "{extension}");
    }
}
