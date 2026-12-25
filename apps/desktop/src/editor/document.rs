//! Word-processing view: WordCraft pages with a caret, selection and input-method text.

use std::ops::Range;
use std::path::{Path, PathBuf};

use ::document::{Document, Format, PageRect};
use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::RgbaImage;
use serde_json::{Value, json};

use super::caret::Blink;
use super::keys::Shortcuts;
use super::pages::{PageView, Pages, page_list, page_rect};
use super::{FileView, canvas_color, separator, status_bar, toggle, tool, toolbar};

pub struct DocumentView {
    doc: Document,
    pages: Pages,
    focus: FocusHandle,
    keys: Shortcuts,
    /// Input-method composition not yet committed to the document.
    marked: Option<String>,
    selecting: bool,
    selection: Vec<PageRect>,
    format: Format,
    blink: Entity<Blink>,
}

impl DocumentView {
    pub fn new(doc: Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let blink = Blink::new(&focus, window, cx);
        let mut view = Self {
            doc,
            pages: Pages::new(),
            focus,
            keys: Shortcuts::new(Document::shortcuts()),
            marked: None,
            selecting: false,
            selection: Vec::new(),
            format: Format::default(),
            blink,
        };
        view.format = view.doc.format();
        view
    }

    fn run(&mut self, id: &str, params: Value, cx: &mut Context<Self>) {
        if super::clipboard::run(id, params, cx, |id, params| self.doc.run(id, params)).is_ok() {
            self.edited(cx);
        }
    }

    fn edited(&mut self, cx: &mut Context<Self>) {
        self.blink.update(cx, Blink::restart);
        self.format = self.doc.format();
        if let Some(c) = self.doc.caret() {
            self.pages.reveal(c.page, c.x, c.y, c.width, c.height);
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let Some((id, params)) = self
            .keys
            .command(keystroke)
            .map(|id| (id, json!({})))
            .or_else(|| Some((self.keys.extension(keystroke)?, json!({ "extend": true }))))
        else {
            return;
        };
        cx.stop_propagation();
        self.run(id, params, cx);
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let Some((page, x, y)) = self.pages.hit(event.position) else {
            return;
        };
        self.doc.place(page, x, y, event.modifiers.shift);
        self.selecting = event.click_count == 1;
        match event.click_count {
            2 => _ = self.doc.run("select.word", json!({})),
            3 => _ = self.doc.run("select.paragraph", json!({})),
            _ => {}
        }
        self.edited(cx);
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selecting || event.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        if let Some((page, x, y)) = self.pages.hit(event.position) {
            self.doc.place(page, x, y, true);
            self.blink.update(cx, Blink::restart);
            cx.notify();
        }
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let command =
            |id: &'static str| cx.listener(move |this, _, _, cx| this.run(id, json!({}), cx));
        let f = &self.format;
        toolbar()
            .child(tool("undo", IconName::Undo2, "Undo").on_click(command("edit.undo")))
            .child(tool("redo", IconName::Redo2, "Redo").on_click(command("edit.redo")))
            .child(separator(cx))
            .child(toggle("bold", IconName::Bold, "Bold", f.bold).on_click(command("format.bold")))
            .child(
                toggle("italic", IconName::Italic, "Italic", f.italic)
                    .on_click(command("format.italic")),
            )
            .child(
                toggle("underline", IconName::Underline, "Underline", f.underline)
                    .on_click(command("format.underline")),
            )
            .child(
                toggle("strike", IconName::Strikethrough, "Strikethrough", f.strike)
                    .on_click(command("format.strikethrough")),
            )
            .child(separator(cx))
            .child(
                tool("left", IconName::TextAlignStart, "Align left")
                    .on_click(command("para.alignLeft")),
            )
            .child(
                tool("center", IconName::TextAlignCenter, "Center")
                    .on_click(command("para.alignCenter")),
            )
            .child(
                tool("right", IconName::TextAlignEnd, "Align right")
                    .on_click(command("para.alignRight")),
            )
            .child(
                tool("justify", IconName::TextAlignJustify, "Justify")
                    .on_click(command("para.justify")),
            )
            .child(separator(cx))
            .child(tool("bullets", IconName::List, "Bullets").on_click(command("para.bullets")))
            .child(
                tool("numbering", IconName::ListOrdered, "Numbering")
                    .on_click(command("para.numbering")),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(f.style.clone()),
            )
    }
}

impl PageView for DocumentView {
    fn pages(&mut self) -> &mut Pages {
        &mut self.pages
    }

    fn page_image(&mut self, page: usize, scale: f32) -> Option<RgbaImage> {
        self.doc.render_page(page, scale)
    }

    fn page_overlay(
        &mut self,
        page: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let scale = self.pages.px_per_pt();
        let mut overlay: Vec<AnyElement> = self
            .selection
            .iter()
            .filter(|r| r.page == page)
            .map(|r| {
                page_rect(r.x, r.y, r.width, r.height, scale)
                    .bg(cx.theme().selection)
                    .into_any_element()
            })
            .collect();
        if self.focus.is_focused(window)
            && let Some(caret) = self.doc.caret().filter(|c| c.page == page)
        {
            let rect = page_rect(caret.x, caret.y, caret.width, caret.height, scale);
            overlay.push(match &self.marked {
                Some(text) => rect
                    .w_auto()
                    .bg(white())
                    .border_b_1()
                    .border_color(black())
                    .text_color(black())
                    .text_size(px(caret.height * scale * 0.75))
                    .child(text.clone())
                    .into_any_element(),
                None => rect
                    .w(px(1.5))
                    .when(self.blink.read(cx).visible(), |d| d.bg(cx.theme().caret))
                    .into_any_element(),
            });
        }
        overlay
    }
}

impl Render for DocumentView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, rev) = self.doc.revision();
        self.pages
            .sync(id.wrapping_mul(31).wrapping_add(rev), self.doc.page_sizes());
        self.selection = self.doc.selection();
        let status = format!(
            "Page {} of {}",
            self.pages.current() + 1,
            self.pages.count()
        );
        let zoom = format!("{:.0}%", self.pages.zoom() * 100.0);
        let entity = cx.entity();
        let focus = self.focus.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .key_context("Document")
            .on_key_down(cx.listener(Self::on_key))
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex_1()
                    .relative()
                    .bg(canvas_color(cx))
                    .cursor(CursorStyle::IBeam)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                    .on_mouse_move(cx.listener(Self::on_mouse_move))
                    .child(page_list(&self.pages, cx))
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, cx| {
                                window.handle_input(
                                    &focus,
                                    ElementInputHandler::new(bounds, entity),
                                    cx,
                                )
                            },
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
            .child(
                status_bar(cx)
                    .child(status)
                    .child(div().flex_1())
                    .child(zoom),
            )
    }
}

impl Focusable for DocumentView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FileView for DocumentView {
    fn path(&self) -> Option<PathBuf> {
        self.doc.path().map(Path::to_path_buf)
    }

    fn is_dirty(&self) -> bool {
        self.doc.is_dirty()
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        self.doc.save(path)
    }

    fn zoom(&mut self, direction: i32, _: &mut Window, cx: &mut Context<Self>) {
        self.pages.step_zoom(direction);
        cx.notify();
    }

    fn hide(&mut self) {
        self.pages.hide();
    }
}

/// The document's text is not exposed to the platform: the input method composes against an
/// empty context and commits through the engine's `text.insert`.
impl EntityInputHandler for DocumentView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.marked.clone().unwrap_or_default())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.marked.as_ref().map_or(0, |m| m.encode_utf16().count());
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|m| 0..m.encode_utf16().count())
    }

    /// The platform ends a composition, as when the input source changes: its text stays.
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.marked.take() {
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = None;
        if !text.is_empty() && self.doc.insert(text).is_ok() {
            self.edited(cx);
        }
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = (!text.is_empty()).then(|| text.to_string());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let caret = self.doc.caret()?;
        self.pages
            .window_rect(caret.page, caret.x, caret.y, caret.width, caret.height)
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt;

    use super::*;

    #[gpui_kit::test]
    fn typing_and_shortcuts(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            DocumentView::new(Document::new(), window, cx)
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            window.input("Hello 世界", cx);
            window.press("backspace", cx);
            window.press(
                if cfg!(target_os = "macos") {
                    "cmd-b"
                } else {
                    "ctrl-b"
                },
                cx,
            );
        })
        .unwrap();
        cx.update(|cx| {
            let view = view.read(cx);
            assert_eq!(view.doc.text().trim_end(), "Hello 世");
            assert!(view.format.bold);
            assert!(view.is_dirty());
        });
    }

    #[gpui_kit::test]
    fn system_clipboard(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            DocumentView::new(Document::new(), window, cx)
        });
        let key = |k: &str| {
            format!(
                "{}-{k}",
                if cfg!(target_os = "macos") {
                    "cmd"
                } else {
                    "ctrl"
                }
            )
        };
        let mut step = |f: &dyn Fn(&mut Window, &mut App)| {
            cx.update_window(window, |_, window, cx| f(window, cx))
                .unwrap()
        };
        step(&|window, cx| window.render_frame(cx));
        step(&|window, cx| window.input("Hi", cx));
        step(&|window, cx| window.press(&key("a"), cx));
        step(&|window, cx| window.press(&key("c"), cx));
        step(&|window, cx| window.press("right", cx));
        step(&|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(" there".into())));
        step(&|window, cx| window.press(&key("v"), cx));
        cx.update(|cx| {
            assert_eq!(view.read(cx).doc.text().trim_end(), "Hi there");
        });
    }

    #[gpui_kit::test]
    fn caret_blink(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            DocumentView::new(Document::new(), window, cx)
        });
        let interval = cx.update(|cx| cx.theme().cursor_blink.interval()).unwrap();
        let visible =
            |cx: &mut TestAppContext| cx.update(|cx| view.read(cx).blink.read(cx).visible());
        cx.update_window(window, |_, window, cx| {
            window.activate_window();
            window.render_frame(cx);
        })
        .unwrap();
        assert!(visible(cx));
        cx.executor().advance_clock(interval);
        cx.run_until_parked();
        assert!(!visible(cx));
        cx.update_window(window, |_, window, cx| window.input("a", cx))
            .unwrap();
        assert!(visible(cx));
    }

    #[gpui_kit::test]
    fn click_position(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            DocumentView::new(Document::new(), window, cx)
        });
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.update(|cx| {
            // The first page sits one gap below the 40 px toolbar; a hit at its top-left corner is
            // the page's origin.
            let top_left = point(px(0.0), px(40.0 + crate::editor::pages::GAP));
            let pages = &view.read(cx).pages;
            let hit = (0..2000).find_map(|x| pages.hit(top_left + point(px(x as f32), px(0.5))));
            let (page, x, y) = hit.expect("the first page is under the toolbar");
            assert_eq!(page, 0);
            assert!(x.abs() < 1.0 && y.abs() < 1.0, "({x}, {y})");
        });
    }

    #[gpui_kit::test]
    fn input_method_window(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            DocumentView::new(Document::new(), window, cx)
        });
        // Where macOS asks to put the candidate window.
        let ime = |cx: &mut TestAppContext| {
            cx.update_window(window, |_, window, cx| {
                window.render_frame(cx);
                view.update(cx, |view, cx| {
                    view.bounds_for_range(0..0, Bounds::default(), window, cx)
                })
            })
            .unwrap()
            .expect("a caret")
        };
        let before = ime(cx);
        cx.update_window(window, |_, window, cx| window.input("Hello", cx))
            .unwrap();
        let after = ime(cx);
        let page = cx.update(|cx| {
            view.update(cx, |view, _| {
                let (w, h) = view.doc.page_sizes()[0];
                view.pages.window_rect(0, 0.0, 0.0, w, h).unwrap()
            })
        });
        for caret in [before, after] {
            assert!(caret.size.height > px(0.0));
            assert!(
                page.contains(&caret.origin) && page.contains(&caret.bottom_left()),
                "{caret:?} on {page:?}"
            );
        }
        assert!(
            after.origin.x > before.origin.x + px(10.0),
            "{before:?} -> {after:?}"
        );
        assert_eq!(after.origin.y, before.origin.y);
    }

    fn paged(cx: &mut TestAppContext, count: usize) -> (AnyWindowHandle, Entity<DocumentView>) {
        let mut doc = Document::new();
        for page in 1..=count {
            doc.insert(&format!("Page {page}")).unwrap();
            if page < count {
                doc.run("text.pageBreak", json!({})).unwrap();
            }
        }
        let (window, view) =
            crate::test_window(cx, |window, cx| DocumentView::new(doc, window, cx));
        step(cx, window, |window, cx| window.render_frame(cx));
        (window, view)
    }

    fn step(
        cx: &mut TestAppContext,
        window: AnyWindowHandle,
        act: impl FnOnce(&mut Window, &mut App),
    ) {
        cx.update_window(window, |_, window, cx| {
            act(window, cx);
            window.render_frame(cx);
        })
        .unwrap();
    }

    fn wheel(cx: &mut TestAppContext, window: AnyWindowHandle, x: f32, y: f32) {
        step(cx, window, |window, cx| {
            let scroll = ScrollEvent {
                position: window.bounds().size.center(),
                delta: ScrollDelta::Pixels(point(px(x), px(y))),
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::Scroll(scroll), cx);
        });
    }

    fn text(cx: &mut TestAppContext, view: &Entity<DocumentView>) -> String {
        cx.update(|cx| view.read(cx).doc.text()).trim_end().into()
    }

    fn caret(
        cx: &mut TestAppContext,
        window: AnyWindowHandle,
        view: &Entity<DocumentView>,
    ) -> (usize, Bounds<Pixels>) {
        let (page, caret) = cx.update(|cx| {
            view.update(cx, |view, _| {
                let c = view.doc.caret().unwrap();
                let place = view.pages.window_rect(c.page, c.x, c.y, c.width, c.height);
                (c.page, place.unwrap())
            })
        });
        step(cx, window, |window, _| {
            let bottom = window.viewport_size().height - px(30.0);
            assert!(
                caret.top() >= px(40.0) && caret.bottom() <= bottom,
                "{caret:?} is out of view"
            );
        });
        (page, caret)
    }

    #[gpui_kit::test]
    fn shift_selection(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 1);
        let word = if cfg!(target_os = "macos") {
            "alt-shift-left"
        } else {
            "ctrl-shift-left"
        };
        step(cx, window, |window, cx| window.press(word, cx));
        step(cx, window, |window, cx| window.input("one", cx));
        assert_eq!(text(cx, &view), "Page one");
    }

    #[gpui_kit::test]
    fn tab_key(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 1);
        step(cx, window, |window, cx| window.press("tab", cx));
        step(cx, window, |window, cx| window.input("end", cx));
        assert_eq!(text(cx, &view), "Page 1\tend");
    }

    #[gpui_kit::test]
    fn composition_ended_by_the_platform(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 1);
        step(cx, window, |window, cx| {
            view.update(cx, |view, cx| {
                view.replace_and_mark_text_in_range(None, "你好", None, window, cx);
                view.unmark_text(window, cx);
            })
        });
        assert_eq!(text(cx, &view), "Page 1你好");
    }

    #[gpui_kit::test]
    fn drifting_double_click(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 1);
        let word = caret(cx, window, &view).1.origin + point(px(-45.0), px(5.0));
        step(cx, window, |window, cx| {
            for click_count in [1, 2] {
                let press = MouseDownEvent {
                    position: word,
                    click_count,
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::MouseDown(press), cx);
            }
            let drift = MouseMoveEvent {
                position: word + point(px(1.0), px(0.0)),
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            };
            window.dispatch_event(PlatformInput::MouseMove(drift), cx);
        });
        step(cx, window, |window, cx| window.input("Sheet ", cx));
        assert_eq!(text(cx, &view), "Sheet 1");
    }

    #[gpui_kit::test]
    fn caret_in_view(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 6);
        step(cx, window, |window, cx| window.press("home", cx));
        assert_eq!(caret(cx, window, &view).0, 5);
        for page in 6..9 {
            step(cx, window, |window, cx| {
                view.update(cx, |view, cx| view.run("text.pageBreak", json!({}), cx));
                window.render_frame(cx);
            });
            assert_eq!(caret(cx, window, &view).0, page);
        }
        for _ in 0..4 {
            step(cx, window, |window, cx| window.press("pageup", cx));
            caret(cx, window, &view);
        }
    }

    #[gpui_kit::test]
    fn scroll_position_while_typing(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 6);
        step(cx, window, |window, cx| window.press("home", cx));
        wheel(cx, window, 0.0, -100.0);
        let before = caret(cx, window, &view).1;
        step(cx, window, |window, cx| window.input("X", cx));
        let after = caret(cx, window, &view).1;
        assert!((after.top() - before.top()).abs() < px(1.0));
    }

    #[gpui_kit::test]
    fn click_position_after_scrolling(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 12);
        for _ in 0..8 {
            wheel(cx, window, 0.0, -700.0);
            step(cx, window, |window, cx| {
                let at = window.bounds().size.center();
                let pages = &view.read(cx).pages;
                if let Some((page, x, y)) = pages.hit(at) {
                    let place = pages.window_rect(page, x, y, 0.0, 0.0).unwrap().origin;
                    assert!((place - at).magnitude() < 1.0);
                    assert!(page.abs_diff(pages.current()) <= 1);
                }
            });
        }
        assert!(cx.update(|cx| view.read(cx).pages.current()) > 4);
    }

    #[gpui_kit::test]
    fn place_after_zooming(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 8);
        wheel(cx, window, 0.0, -5000.0);
        let middle = |cx: &mut TestAppContext| {
            let at = cx
                .update_window(window, |_, window, _| window.bounds().size.center())
                .unwrap();
            cx.update(|cx| view.read(cx).pages.hit(at)).unwrap()
        };
        let (page, _, y) = middle(cx);
        assert!(page > 0);
        for direction in [1, 1, 1, -1] {
            step(cx, window, |window, cx| {
                view.update(cx, |view, cx| view.zoom(direction, window, cx))
            });
            let zoomed = middle(cx);
            assert_eq!(zoomed.0, page);
            assert!((zoomed.2 - y).abs() < 30.0, "{y} -> {}", zoomed.2);
        }
    }

    #[gpui_kit::test]
    fn page_wider_than_the_window(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 1);
        step(cx, window, |window, cx| {
            view.update(cx, |view, cx| (0..8).for_each(|_| view.zoom(1, window, cx)))
        });
        let page = |cx: &mut TestAppContext| {
            cx.update(|cx| {
                view.update(cx, |view, _| {
                    let (w, h) = view.doc.page_sizes()[0];
                    view.pages.window_rect(0, 0.0, 0.0, w, h).unwrap()
                })
            })
        };
        let width = cx
            .update_window(window, |_, window, _| window.viewport_size().width)
            .unwrap();
        assert!(page(cx).size.width > width);
        wheel(cx, window, 5000.0, 0.0);
        assert!(page(cx).left() >= px(0.0));
        wheel(cx, window, -5000.0, 0.0);
        assert!(page(cx).right() <= width);
    }
}
