use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ::presentation::{Gesture, Mods, Presentation, SlideKey};
use gpui_kit::assets::IconName;
use gpui_kit::*;
use serde_json::{Value, json};

use super::caret::Blink;
use super::keys::Shortcuts;
use super::{FileView, separator, status_bar, tool, toolbar};
use crate::actions::{MoveBack, MoveForward};

mod canvas;
mod input;
mod rail;

pub struct PresentationView {
    deck: Presentation,
    focus: FocusHandle,
    keys: Shortcuts,
    rail: UniformListScrollHandle,
    /// Thumbnails keyed by slide content, so only edited slides are drawn again.
    thumbs: HashMap<SlideKey, Arc<RenderImage>>,
    /// The slide on the canvas: (revision, slide, scale) it was drawn for.
    slide: Option<((u64, usize, u32), Arc<RenderImage>)>,
    /// Of the slide, in the window.
    bounds: Bounds<Pixels>,
    marked: Option<String>,
    dragging: bool,
    blink: Entity<Blink>,
}

impl PresentationView {
    pub fn new(deck: Presentation, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let blink = Blink::new(&focus, window, cx);
        // Without a caret on the slide there is nothing to draw twice a second.
        cx.on_focus(&focus, window, |this, _, cx| this.show_caret(cx))
            .detach();
        let view = Self {
            deck,
            blink,
            focus,
            keys: Shortcuts::new(Presentation::shortcuts()),
            rail: UniformListScrollHandle::new(),
            thumbs: HashMap::new(),
            slide: None,
            bounds: Bounds::default(),
            marked: None,
            dragging: false,
        };
        view.show_caret(cx);
        view
    }

    fn show_caret(&self, cx: &mut Context<Self>) {
        let blink = if self.deck.is_editing_text() {
            Blink::restart
        } else {
            Blink::stop
        };
        self.blink.update(cx, blink);
    }

    fn run(&mut self, id: &str, params: Value, cx: &mut Context<Self>) {
        // A command that does not apply (Copy with nothing selected) leaves the deck as it was.
        let _ = super::clipboard::run(id, params, cx, |id, params| self.deck.run(id, params));
        self.show_slide(cx);
    }

    fn show_slide(&mut self, cx: &mut Context<Self>) {
        self.show_caret(cx);
        self.rail
            .scroll_to_item(self.deck.current_slide(), ScrollStrategy::Nearest);
        cx.notify();
    }

    fn go(&mut self, index: usize, cx: &mut Context<Self>) {
        self.deck.go(index);
        self.show_slide(cx);
    }

    fn move_slide(&mut self, step: isize, cx: &mut Context<Self>) {
        let to = self.deck.current_slide().checked_add_signed(step);
        if let Some(to) = to.filter(|to| *to < self.deck.slide_count()) {
            self.run("slide.move", json!({ "to": to }), cx);
        }
    }

    /// Pixels per slide point.
    fn scale(&self) -> f64 {
        f64::from(self.bounds.size.width) / self.deck.slide_size().0
    }

    fn in_window(&self, [x, y]: [f64; 2]) -> Point<Pixels> {
        let at = |length: f64| px((length * self.scale()) as f32);
        self.bounds.origin + point(at(x), at(y))
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let keys = keystroke.modifiers;
        match keystroke.key.as_str() {
            // What these keys do depends on what is selected, which the engine knows.
            "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
            | "backspace" | "delete" | "enter" | "tab" | "escape" => {
                let keys = Mods {
                    shift: keys.shift,
                    alt: keys.alt,
                    cmd: keys.secondary(cx),
                };
                // A key that does not apply (Backspace with nothing selected) does nothing.
                let _ = self.deck.key(&keystroke.key, keys);
                self.show_slide(cx);
            }
            _ => match self.keys.command(keystroke) {
                Some(id) => self.run(id, json!({}), cx),
                None => return,
            },
        }
        cx.stop_propagation();
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let gesture = if event.click_count >= 2 {
            Gesture::DoubleClick
        } else {
            Gesture::Down
        };
        self.dragging = gesture == Gesture::Down;
        self.point(gesture, event.position, event.modifiers, cx);
    }

    fn on_drag(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.dragging && event.pressed_button == Some(MouseButton::Left) {
            self.point(Gesture::Drag, event.position, event.modifiers, cx);
        }
    }

    fn on_release(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        if self.dragging && event.button == MouseButton::Left {
            self.dragging = false;
            self.point(Gesture::Up, event.position, event.modifiers, cx);
        }
    }

    fn point(
        &mut self,
        gesture: Gesture,
        position: Point<Pixels>,
        keys: Modifiers,
        cx: &mut Context<Self>,
    ) {
        let (scale, position) = (self.scale(), position - self.bounds.origin);
        let [x, y] = [position.x, position.y].map(|length| f64::from(length) / scale);
        self.deck.pointer(gesture, x, y, keys.shift, 4.0 / scale);
        self.show_caret(cx);
        cx.notify();
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let command = |id: &'static str, params: Value| {
            cx.listener(move |this, _, _, cx| this.run(id, params.clone(), cx))
        };
        toolbar()
            .child(
                tool("new-slide", IconName::SquarePlus, "New slide")
                    .on_click(command("slide.new", json!({}))),
            )
            .child(
                tool("duplicate", IconName::Copy, "Duplicate slide")
                    .on_click(command("slide.duplicate", json!({}))),
            )
            .child(
                tool("delete", IconName::Trash, "Delete slide")
                    .on_click(command("slide.delete", json!({}))),
            )
            .child(separator(cx))
            .child(tool("undo", IconName::Undo2, "Undo").on_click(command("edit.undo", json!({}))))
            .child(tool("redo", IconName::Redo2, "Redo").on_click(command("edit.redo", json!({}))))
            .child(separator(cx))
            .child(
                tool("text-box", IconName::Type, "Text box")
                    .on_click(command("insert.textBox", json!({}))),
            )
            .child(tool("bold", IconName::Bold, "Bold").on_click(command("format.bold", json!({}))))
            .child(
                tool("italic", IconName::Italic, "Italic")
                    .on_click(command("format.italic", json!({}))),
            )
            .child(
                tool("underline", IconName::Underline, "Underline")
                    .on_click(command("format.underline", json!({}))),
            )
            .child(separator(cx))
            .child(
                tool("left", IconName::TextAlignStart, "Align left")
                    .on_click(command("format.alignLeft", json!({}))),
            )
            .child(
                tool("center", IconName::TextAlignCenter, "Center")
                    .on_click(command("format.alignCenter", json!({}))),
            )
            .child(
                tool("right", IconName::TextAlignEnd, "Align right")
                    .on_click(command("format.alignRight", json!({}))),
            )
    }
}

impl Render for PresentationView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.deck.slide_count() {
            0 => "No slides".to_string(),
            count => format!("Slide {} of {count}", self.deck.current_slide() + 1),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .key_context("Presentation")
            .on_key_down(cx.listener(Self::on_key))
            .on_action(cx.listener(|this, _: &MoveBack, _, cx| this.move_slide(-1, cx)))
            .on_action(cx.listener(|this, _: &MoveForward, _, cx| this.move_slide(1, cx)))
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .min_h_0()
                    .child(self.render_rail(window, cx))
                    .child(self.render_canvas(cx)),
            )
            .child(status_bar(cx).child(status))
    }
}

impl Focusable for PresentationView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FileView for PresentationView {
    fn path(&self) -> Option<PathBuf> {
        self.deck.path()
    }

    fn is_dirty(&self) -> bool {
        self.deck.is_dirty()
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        self.deck.save(path)
    }

    /// Slides always fit the window.
    fn zoom(&mut self, _: i32, _: &mut Window, _: &mut Context<Self>) {}
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use ::presentation::Frame;
    use gpui_kit::test::TestWindowExt;

    use super::*;

    pub struct Deck<'a> {
        cx: &'a mut TestAppContext,
        window: AnyWindowHandle,
        pub view: Entity<PresentationView>,
    }

    impl Deck<'_> {
        pub fn open(deck: Presentation, cx: &mut TestAppContext) -> Deck<'_> {
            let (window, view) =
                crate::test_window(cx, |window, cx| PresentationView::new(deck, window, cx));
            let mut deck = Deck { cx, window, view };
            deck.step(|_, _| {});
            deck
        }

        pub fn step(&mut self, act: impl FnOnce(&mut Window, &mut App)) {
            self.cx
                .update_window(self.window, |_, window, cx| {
                    act(window, cx);
                    window.render_frame(cx);
                })
                .unwrap()
        }

        pub fn press(&mut self, key: &str) {
            self.step(|window, cx| window.press(key, cx));
        }

        pub fn input(&mut self, text: &str) {
            self.step(|window, cx| window.input(text, cx));
        }

        pub fn resize(&mut self, size: Size<Pixels>) {
            self.cx.simulate_window_resize(self.window, size);
        }

        pub fn view<R>(&self, read: impl FnOnce(&PresentationView) -> R) -> R {
            self.view.read_with(self.cx, |view, _| read(view))
        }

        pub fn selected(&self) -> Frame {
            self.view(|view| view.deck.overlay().selected.pop().unwrap())
        }

        pub fn edit_title(&mut self) {
            let title = self.view(|view| {
                let (width, height) = view.deck.slide_size();
                view.in_window([width / 2.0, height * 0.35])
            });
            let double = MouseDownEvent {
                position: title,
                click_count: 2,
                ..Default::default()
            };
            self.step(|window, cx| {
                window.dispatch_event(double.to_platform_input(), cx);
            });
            assert!(self.view(|view| view.deck.is_editing_text()));
        }

        pub fn select_title(&mut self) {
            self.edit_title();
            self.press("escape");
        }

        pub fn title(&mut self) -> String {
            self.edit_title();
            self.press("secondary-a");
            self.press("secondary-c");
            let copied = self.cx.read_from_clipboard().and_then(|item| item.text());
            copied.unwrap_or_default()
        }
    }

    #[gpui_kit::test]
    fn keys_by_selection(cx: &mut TestAppContext) {
        let mut slides = Presentation::new();
        slides.run("slide.new", json!({})).unwrap();
        slides.go(0);
        let mut deck = Deck::open(slides, cx);
        deck.select_title();
        let before = deck.selected().handles[0];
        deck.press("right");
        assert!(deck.selected().handles[0][0] > before[0]);
        deck.press("delete");
        assert!(deck.view(|view| view.deck.overlay().selected.is_empty()));
        assert_eq!(deck.view(|view| view.deck.current_slide()), 0);
        deck.press("right");
        assert_eq!(deck.view(|view| view.deck.current_slide()), 1);
    }

    #[gpui_kit::test]
    fn idle_view(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        let frames = Rc::new(Cell::new(0));
        let counted = frames.clone();
        deck.cx.update(|cx| {
            cx.observe(&deck.view, move |_, _| counted.set(counted.get() + 1))
                .detach()
        });
        let wait = |deck: &mut Deck| {
            deck.cx.executor().advance_clock(Duration::from_secs(5));
            deck.cx.run_until_parked();
            frames.take()
        };
        wait(&mut deck);
        assert_eq!(wait(&mut deck), 0);
        deck.edit_title();
        wait(&mut deck);
        assert!(wait(&mut deck) > 0, "the caret blinks");
    }

    #[gpui_kit::test]
    fn edited_file(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deck.pptx");
        Presentation::new().save(&path).unwrap();
        let mut deck = Deck::open(Presentation::open(&path).unwrap(), cx);
        deck.edit_title();
        deck.input("Quarterly review");
        assert!(deck.view(|view| view.is_dirty()));
        let view = deck.view.clone();
        deck.step(|_, cx| view.update(cx, |view, _| view.save(&path)).unwrap());
        assert!(!deck.view(|view| view.is_dirty()));
        let mut reopened = Deck::open(Presentation::open(&path).unwrap(), deck.cx);
        assert_eq!(reopened.title(), "Quarterly review");
    }
}
