//! PDF view: PdfCraft pages with page operations, freehand marks, typed text and undo.

use std::path::{Path, PathBuf};

use ::pdf::{Pdf, Stroke, TEXT_SIZE};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::RgbaImage;

use super::pages::{PageView, Pages, page_list};
use super::{FileView, canvas_color, separator, status_bar, toggle, tool, toolbar};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Mark(Stroke),
    Text,
}

/// Text put on a page, with its top-left corner in page points.
struct Typed {
    page: usize,
    at: [f64; 2],
    text: String,
}

pub struct PdfView {
    pdf: Pdf,
    pages: Pages,
    focus: FocusHandle,
    error: Option<String>,
    tool: Tool,
    /// The mark being drawn: its page and points so far, in page points.
    stroke: Option<(usize, Vec<[f64; 2]>)>,
    typing: Option<Typed>,
    input: Entity<InputState>,
    /// Text the engine refused, kept to place again once a font that draws it is chosen.
    refused: Option<Typed>,
    _subscription: Subscription,
}

impl PdfView {
    pub fn new(pdf: Pdf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let subscription =
            cx.subscribe_in(
                &input,
                window,
                |this, input, event, window, cx| match event {
                    InputEvent::Change => {
                        if let Some(typed) = &mut this.typing {
                            typed.text = input.read(cx).value().trim().to_string();
                            cx.notify();
                        }
                    }
                    InputEvent::PressEnter { .. } => {
                        this.place_text(cx);
                        window.focus(&this.focus, cx);
                    }
                    InputEvent::Blur => this.place_text(cx),
                    InputEvent::Focus => {}
                },
            );
        Self {
            pdf,
            pages: Pages::new(),
            focus: cx.focus_handle(),
            error: None,
            tool: Tool::Select,
            stroke: None,
            typing: None,
            input,
            refused: None,
            _subscription: subscription,
        }
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hit = self.pages.hit(event.position);
        match (self.tool, hit) {
            (Tool::Mark(_), Some((page, x, y))) => {
                self.stroke = Some((page, vec![[f64::from(x), f64::from(y)]]));
                window.focus(&self.focus, cx);
            }
            (Tool::Text, Some((page, x, y))) => {
                self.place_text(cx);
                self.typing = Some(Typed {
                    page,
                    at: [f64::from(x), f64::from(y)],
                    text: String::new(),
                });
                self.input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                    input.focus(window, cx);
                });
                // The press would otherwise focus the view and take focus from the new input.
                cx.stop_propagation();
            }
            (_, hit) => {
                window.focus(&self.focus, cx);
                if let Some((page, ..)) = hit {
                    self.pages.pick(page);
                }
            }
        }
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some((page, points)) = self.stroke.as_mut() else {
            return;
        };
        if let Some((_, x, y)) = self.pages.hit(event.position).filter(|(p, _, _)| p == page) {
            points.push([f64::from(x), f64::from(y)]);
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (Tool::Mark(kind), Some((page, mut points))) = (self.tool, self.stroke.take()) else {
            return;
        };
        if points.len() == 1 {
            points.push(points[0]);
        }
        self.error = self.pdf.draw(page, kind, &points).err();
        cx.notify();
    }

    fn place_text(&mut self, cx: &mut Context<Self>) {
        if self.typing.is_some() {
            self.error = self.place_typed().err();
            cx.notify();
        }
    }

    fn place_typed(&mut self) -> Result<(), String> {
        let Some(typed) = self.typing.take().filter(|typed| !typed.text.is_empty()) else {
            return Ok(());
        };
        self.refused = None;
        self.pdf
            .type_text(typed.page, typed.at, &typed.text)
            .inspect_err(|_| self.refused = Some(typed))
    }

    fn choose_font(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Use Font".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.use_font(&path, cx)).ok();
        })
        .detach();
    }

    fn use_font(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(typed) = self.refused.take() else {
            return;
        };
        self.error = std::fs::read(path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|font| self.pdf.use_font(typed.page, font))
            .and_then(|()| self.pdf.type_text(typed.page, typed.at, &typed.text))
            .inspect_err(|_| self.refused = Some(typed))
            .err();
        cx.notify();
    }

    fn edit(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Pdf, usize) -> Result<(), String>,
    ) {
        let page = self.pages.current();
        self.error = edit(&mut self.pdf, page).err();
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        if self.typing.is_some() {
            if k.key == "escape" {
                self.typing = None;
                window.focus(&self.focus, cx);
                cx.notify();
            }
            return;
        }
        let page = self.pages.current();
        let line = window.line_height();
        let screen = self.pages.view_height() - line;
        match (
            k.key.as_str(),
            k.modifiers.platform || k.modifiers.control,
            k.modifiers.shift,
        ) {
            ("z", true, false) => self.edit(cx, |pdf, _| pdf.undo()),
            ("z", true, true) | ("y", true, false) => self.edit(cx, |pdf, _| pdf.redo()),
            ("down", false, _) => self.pages.scroll_by(line),
            ("up", false, _) => self.pages.scroll_by(-line),
            ("pagedown", false, _) => self.pages.scroll_by(screen),
            ("pageup", false, _) => self.pages.scroll_by(-screen),
            ("right", false, _) => self.pages.go_to(page + 1),
            ("left", false, _) => self.pages.go_to(page.saturating_sub(1)),
            ("home", _, _) => self.pages.go_to(0),
            ("end", _, _) => self.pages.go_to(self.pages.count()),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        toolbar()
            .child(
                tool("undo", IconName::Undo2, "Undo")
                    .on_click(cx.listener(|this, _, _, cx| this.edit(cx, |pdf, _| pdf.undo()))),
            )
            .child(
                tool("redo", IconName::Redo2, "Redo")
                    .on_click(cx.listener(|this, _, _, cx| this.edit(cx, |pdf, _| pdf.redo()))),
            )
            .child(separator(cx))
            .child(
                tool("rotate-left", IconName::RotateCcw, "Rotate page left").on_click(
                    cx.listener(|this, _, _, cx| this.edit(cx, |pdf, page| pdf.rotate(page, -90))),
                ),
            )
            .child(
                tool("rotate-right", IconName::RotateCw, "Rotate page right").on_click(
                    cx.listener(|this, _, _, cx| this.edit(cx, |pdf, page| pdf.rotate(page, 90))),
                ),
            )
            .child(
                tool("duplicate", IconName::Copy, "Duplicate page").on_click(
                    cx.listener(|this, _, _, cx| this.edit(cx, |pdf, page| pdf.duplicate(page))),
                ),
            )
            .child(tool("delete", IconName::Trash, "Delete page").on_click(
                cx.listener(|this, _, _, cx| this.edit(cx, |pdf, page| pdf.delete(page))),
            ))
            .child(separator(cx))
            .children(
                [
                    ("select", IconName::MousePointer2, "Select", Tool::Select),
                    (
                        "highlight",
                        IconName::Highlighter,
                        "Highlight",
                        Tool::Mark(Stroke::Highlight),
                    ),
                    ("pen", IconName::PenLine, "Draw", Tool::Mark(Stroke::Ink)),
                    ("text", IconName::Type, "Add text", Tool::Text),
                ]
                .map(|(id, icon, tooltip, choice)| {
                    toggle(id, icon, tooltip, self.tool == choice).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.place_text(cx);
                            this.tool = choice;
                            cx.notify();
                        },
                    ))
                }),
            )
            .child(separator(cx))
            .child(
                tool("zoom-out", IconName::ZoomOut, "Zoom out")
                    .on_click(cx.listener(|this, _, window, cx| this.zoom(-1, window, cx))),
            )
            .child(
                tool("zoom-in", IconName::ZoomIn, "Zoom in")
                    .on_click(cx.listener(|this, _, window, cx| this.zoom(1, window, cx))),
            )
    }
}

impl PageView for PdfView {
    fn pages(&mut self) -> &mut Pages {
        &mut self.pages
    }

    fn page_image(&mut self, page: usize, scale: f32) -> Option<RgbaImage> {
        self.pdf.render_page(page, scale)
    }

    fn page_overlay(
        &mut self,
        page: usize,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let scale = self.pages.px_per_pt();
        let mut overlay = Vec::new();
        if let (Tool::Mark(kind), Some((marked, points))) = (self.tool, &self.stroke)
            && *marked == page
        {
            overlay.push(stroke_preview(kind, points.clone(), scale));
        }
        if let Some(typed) = self.typing.as_ref().filter(|typed| typed.page == page) {
            let [x, y] = typed.at;
            overlay.push(
                div()
                    .absolute()
                    .left(px(x as f32 * scale))
                    .top(px(y as f32 * scale))
                    .min_w(px(160.0))
                    .border_1()
                    .border_dashed()
                    .border_color(cx.theme().ring)
                    .text_size(px(TEXT_SIZE as f32 * scale))
                    .child(
                        Input::new(&self.input)
                            .xsmall()
                            .appearance(false)
                            .text_color(black()),
                    )
                    .into_any_element(),
            );
        }
        overlay
    }
}

impl Render for PdfView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.pages
            .sync(self.pdf.revision() as u64, self.pdf.page_sizes());
        let status = format!(
            "Page {} of {}",
            self.pages.current() + 1,
            self.pages.count()
        );
        let zoom = format!("{:.0}%", self.pages.zoom() * 100.0);
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .key_context("Pdf")
            .on_key_down(cx.listener(Self::on_key))
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex_1()
                    .bg(canvas_color(cx))
                    .map(|d| match self.tool {
                        Tool::Select => d,
                        Tool::Mark(_) => d.cursor(CursorStyle::Crosshair),
                        Tool::Text => d.cursor_text(),
                    })
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                    .on_mouse_move(cx.listener(Self::on_mouse_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .child(page_list(&self.pages, cx)),
            )
            .child(
                status_bar(cx)
                    .child(status)
                    .when_some(self.error.clone(), |d, e| {
                        d.child(div().text_color(cx.theme().danger).child(e))
                    })
                    .when(self.refused.is_some(), |d| {
                        d.child(
                            Button::new("use-font")
                                .label("Use a font…")
                                .ghost()
                                .xsmall()
                                .tooltip("Choose an openly licensed font (OFL, Apache) that has these characters")
                                .on_click(cx.listener(|this, _, window, cx| this.choose_font(window, cx))),
                        )
                    })
                    .child(div().flex_1())
                    .child(zoom),
            )
    }
}

impl Focusable for PdfView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FileView for PdfView {
    fn path(&self) -> Option<PathBuf> {
        self.pdf.path()
    }

    fn is_dirty(&self) -> bool {
        let typed = self.typing.as_ref();
        self.pdf.is_dirty() || typed.is_some_and(|typed| !typed.text.is_empty())
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        self.place_typed()?;
        self.pdf.save(path)
    }

    fn zoom(&mut self, direction: i32, _: &mut Window, cx: &mut Context<Self>) {
        self.pages.step_zoom(direction);
        cx.notify();
    }

    fn hide(&mut self) {
        self.pages.hide();
    }
}

fn stroke_preview(kind: Stroke, points: Vec<[f64; 2]>, scale: f32) -> AnyElement {
    let ([r, g, b], opacity, width) = kind.look();
    let color = Rgba {
        r: r as f32,
        g: g as f32,
        b: b as f32,
        a: opacity as f32,
    };
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let at = |[x, y]: [f64; 2]| {
                bounds.origin + point(px(x as f32 * scale), px(y as f32 * scale))
            };
            let mut path = PathBuilder::stroke(px((width as f32 * scale).max(1.0)));
            path.move_to(at(points[0]));
            for p in &points[1..] {
                path.line_to(at(*p));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt;

    use super::*;

    const ONE_PAGE: &str = "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

    #[gpui_kit::test]
    fn text_and_ink(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("my-office-pdf-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("one.pdf");
        std::fs::write(&path, ONE_PAGE).unwrap();
        let pdf = Pdf::open(&path).unwrap();
        let (window, view) =
            crate::test_window(cx, move |window, cx| PdfView::new(pdf, window, cx));
        let on_page = |cx: &mut TestAppContext, x: f32, y: f32| {
            cx.update(|cx| view.read(cx).pages.window_rect(0, x, y, 0.0, 0.0))
                .unwrap()
                .origin
        };
        let step = |cx: &mut TestAppContext, f: &dyn Fn(&mut Window, &mut App)| {
            cx.update_window(window, |_, window, cx| f(window, cx))
                .unwrap()
        };
        step(cx, &|window, cx| window.render_frame(cx));

        step(cx, &|window, cx| window.click("text", cx));
        let at = on_page(cx, 40.0, 40.0);
        step(cx, &move |window, cx| window.drag(at, at, cx));
        step(cx, &|window, cx| window.input("Signed", cx));
        step(cx, &|window, cx| window.press("enter", cx));
        cx.update(|cx| {
            let view = view.read(cx);
            assert!(view.typing.is_none());
            assert!(view.pdf.is_dirty(), "{:?}", view.error);
        });

        cx.update(|cx| {
            view.update(cx, |view, _| view.pdf.undo().unwrap());
            assert!(!view.read(cx).pdf.is_dirty());
        });
        step(cx, &|window, cx| window.click("pen", cx));
        let (from, to) = (on_page(cx, 20.0, 100.0), on_page(cx, 200.0, 140.0));
        step(cx, &move |window, cx| window.drag(from, to, cx));
        cx.update(|cx| {
            let view = view.read(cx);
            assert!(view.stroke.is_none());
            assert!(view.pdf.is_dirty(), "{:?}", view.error);
        });

        step(cx, &|window, cx| window.click("text", cx));
        let at = on_page(cx, 40.0, 60.0);
        step(cx, &move |window, cx| window.drag(at, at, cx));
        step(cx, &|window, cx| window.input("你好", cx));
        step(cx, &|window, cx| window.press("enter", cx));
        assert!(cx.update(|cx| view.read(cx).refused.is_some()));
        let font = dir.join("Inter.ttf");
        std::fs::write(&font, pdfcraft_fonts::INTER_REGULAR).unwrap();
        cx.update(|cx| view.update(cx, |view, cx| view.use_font(&font, cx)));
        cx.update(|cx| {
            let view = view.read(cx);
            assert!(view.refused.is_some(), "Inter has no Chinese either");
            assert!(view.error.is_some());
        });
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn paged(
        cx: &mut TestAppContext,
        count: usize,
        height: u32,
    ) -> (AnyWindowHandle, Entity<PdfView>) {
        let kids: String = (0..count)
            .map(|page| format!("{} 0 R ", page + 3))
            .collect();
        let pages: String = (0..count)
            .map(|page| {
                format!(
                    "{} 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 {height}]>>endobj\n",
                    page + 3
                )
            })
            .collect();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pages.pdf");
        let file = format!(
            "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[{kids}]/Count {count}>>endobj\n{pages}trailer<</Root 1 0 R>>\n%%EOF\n"
        );
        std::fs::write(&path, file).unwrap();
        let pdf = Pdf::open(&path).unwrap();
        let (window, view) =
            crate::test_window(cx, move |window, cx| PdfView::new(pdf, window, cx));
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

    fn place(cx: &mut TestAppContext, view: &Entity<PdfView>) -> (usize, Pixels) {
        cx.update(|cx| {
            let pages = &view.read(cx).pages;
            let first = pages.window_rect(0, 0.0, 0.0, 0.0, 0.0).unwrap();
            (pages.current(), first.top())
        })
    }

    #[gpui_kit::test]
    fn page_keys(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 5, 792);
        let (_, top) = place(cx, &view);
        let screen = cx.update(|cx| view.read(cx).pages.view_height());
        step(cx, window, |window, cx| window.press("pagedown", cx));
        let scrolled = top - place(cx, &view).1;
        assert!(scrolled > screen * 0.8 && scrolled < screen);
        step(cx, window, |window, cx| window.press("pageup", cx));
        assert_eq!(place(cx, &view), (0, top));
        for page in 1..5 {
            step(cx, window, |window, cx| window.press("right", cx));
            assert_eq!(place(cx, &view).0, page);
        }
        step(cx, window, |window, cx| window.press("left", cx));
        assert_eq!(place(cx, &view).0, 3);
        step(cx, window, |window, cx| window.press("home", cx));
        assert_eq!(place(cx, &view), (0, top));
        step(cx, window, |window, cx| window.press("down", cx));
        assert!(place(cx, &view).1 < top);
    }

    #[gpui_kit::test]
    fn last_of_several_pages_in_view(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 6, 200);
        step(cx, window, |window, cx| window.press("end", cx));
        assert_eq!(place(cx, &view).0, 5);
        step(cx, window, |window, cx| window.click("delete", cx));
        assert_eq!(place(cx, &view).0, 4);
    }

    #[gpui_kit::test]
    fn scroll_position_after_a_change(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 5, 792);
        for _ in 0..3 {
            step(cx, window, |window, cx| window.press("right", cx));
        }
        let before = place(cx, &view);
        step(cx, window, |window, cx| window.click("duplicate", cx));
        assert_eq!(place(cx, &view), before);
        assert_eq!(cx.update(|cx| view.read(cx).pages.count()), 6);
    }

    #[gpui_kit::test]
    fn stroke_beyond_the_page(cx: &mut TestAppContext) {
        let (window, view) = paged(cx, 1, 792);
        step(cx, window, |window, cx| window.click("pen", cx));
        step(cx, window, |window, cx| {
            let from = window.bounds().size.center();
            window.drag(from, point(from.x, px(5.0)), cx);
        });
        cx.update(|cx| {
            assert!(view.read(cx).stroke.is_none());
            assert!(view.read(cx).pdf.is_dirty());
        });
    }
}
