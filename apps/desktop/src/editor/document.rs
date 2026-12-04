//! Word-processing view: WordCraft pages with a caret, selection and input-method text.

use std::ops::Range;
use std::path::{Path, PathBuf};

use ::document::{Document, Format};
use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};

use super::caret::Blink;
use super::keys::Shortcuts;
use super::pages::{Pages, page_rect};
use super::{FileView, canvas_color, separator, status_bar, toggle, tool, toolbar};

pub struct DocumentView {
    doc: Document,
    pages: Pages,
    focus: FocusHandle,
    keys: Shortcuts,
    /// Input-method composition not yet committed to the document.
    marked: Option<String>,
    selecting: bool,
    format: Format,
    blink: Entity<Blink>,
}

impl DocumentView {
    pub fn new(doc: Document, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let blink = Blink::new(&focus, window, cx);
        window.focus(&focus, cx);
        let mut view = Self {
            doc,
            pages: Pages::new(),
            focus,
            keys: Shortcuts::new(Document::shortcuts()),
            marked: None,
            selecting: false,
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

    /// After any change: refresh the toolbar state and keep the caret in view.
    fn edited(&mut self, cx: &mut Context<Self>) {
        self.blink.update(cx, Blink::restart);
        self.format = self.doc.format();
        if let Some(caret) = self.doc.caret() {
            self.pages.reveal(caret.page);
        }
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.keys.command(&event.keystroke) else {
            return;
        };
        cx.stop_propagation();
        self.run(id, json!({}), cx);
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
        match event.click_count {
            2 => _ = self.doc.run("select.word", json!({})),
            3 => _ = self.doc.run("select.paragraph", json!({})),
            _ => self.selecting = true,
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
        toolbar(cx)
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

    fn render_page(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scale = self.pages.px_per_pt();
        let mut overlay: Vec<AnyElement> = self
            .doc
            .selection()
            .into_iter()
            .filter(|r| r.page == index)
            .map(|r| {
                page_rect(r.x, r.y, r.width, r.height, scale)
                    .bg(cx.theme().selection)
                    .into_any_element()
            })
            .collect();
        if self.focus.is_focused(window)
            && let Some(caret) = self.doc.caret().filter(|c| c.page == index)
        {
            let rect = page_rect(caret.x, caret.y, caret.width, caret.height, scale);
            overlay.push(match &self.marked {
                Some(text) => rect
                    .w_auto()
                    .bg(white())
                    .border_b_1()
                    .border_color(cx.theme().foreground)
                    .text_size(px(caret.height * scale * 0.75))
                    .child(text.clone())
                    .into_any_element(),
                None => rect
                    .w(px(1.5))
                    .when(self.blink.read(cx).visible(), |d| d.bg(cx.theme().caret))
                    .into_any_element(),
            });
        }
        let doc = &mut self.doc;
        self.pages.page(
            index,
            window,
            |raster_scale| doc.render_page(index, raster_scale),
            overlay,
        )
    }
}

impl Render for DocumentView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (id, rev) = self.doc.revision();
        self.pages.sync(
            id.wrapping_mul(31).wrapping_add(rev),
            self.doc.page_sizes(),
            window,
            cx,
        );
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
                    .child(
                        list(self.pages.list.clone(), cx.processor(Self::render_page)).size_full(),
                    )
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

    fn zoom(&mut self, direction: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.pages.step_zoom(direction, window, cx);
        cx.notify();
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

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        cx.notify();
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
    fn typing_and_shortcuts_reach_the_engine(cx: &mut TestAppContext) {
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
    fn copy_and_paste_go_through_the_system_clipboard(cx: &mut TestAppContext) {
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
    fn the_caret_blinks_and_typing_shows_it(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            DocumentView::new(Document::new(), window, cx)
        });
        let interval = cx.update(|cx| cx.theme().cursor_blink.interval()).unwrap();
        let visible =
            |cx: &mut TestAppContext| cx.update(|cx| view.read(cx).blink.read(cx).visible());
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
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
    fn clicks_are_measured_from_where_the_page_is_drawn(cx: &mut TestAppContext) {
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
    fn the_input_method_window_follows_the_caret(cx: &mut TestAppContext) {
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
}
