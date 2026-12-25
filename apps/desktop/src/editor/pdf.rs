//! PDF view: PdfCraft pages with page operations, freehand marks, typed text and undo.

use std::path::{Path, PathBuf};

use ::pdf::{Pdf, Stroke, TEXT_SIZE};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::pages::Pages;
use super::{FileView, canvas_color, separator, status_bar, toggle, tool, toolbar};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Mark(Stroke),
    Text,
}

pub struct PdfView {
    pdf: Pdf,
    pages: Pages,
    focus: FocusHandle,
    error: Option<String>,
    tool: Tool,
    /// The mark being drawn: its page and points so far, in page points.
    stroke: Option<(usize, Vec<[f64; 2]>)>,
    /// Where text is being typed: page and top-left corner in page points.
    typing: Option<(usize, [f64; 2])>,
    text: Entity<InputState>,
    /// Text the engine refused, kept to place again once a font that draws it is chosen.
    refused: Option<(usize, [f64; 2], String)>,
    _subscription: Subscription,
}

impl PdfView {
    pub fn new(pdf: Pdf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| InputState::new(window, cx));
        let subscription = cx.subscribe_in(&text, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.place_text(window, cx);
            }
        });
        Self {
            pdf,
            pages: Pages::new(),
            focus: cx.focus_handle(),
            error: None,
            tool: Tool::Select,
            stroke: None,
            typing: None,
            text,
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
                self.place_text(window, cx);
                self.typing = Some((page, [f64::from(x), f64::from(y)]));
                self.text.update(cx, |text, cx| {
                    text.set_value("", window, cx);
                    text.focus(window, cx);
                });
                // The press would otherwise focus the view and take focus from the new input.
                cx.stop_propagation();
            }
            _ => window.focus(&self.focus, cx),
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

    /// Puts typed text on its page, if there is any, and closes the input.
    fn place_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((page, at)) = self.typing.take() else {
            return;
        };
        let text = self.text.read(cx).value().trim().to_string();
        if !text.is_empty() {
            self.error = self.pdf.type_text(page, at, &text).err();
            self.refused = self.error.is_some().then_some((page, at, text));
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Asks for a font file, then places the refused text in it.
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
        let Some((page, at, text)) = self.refused.take() else {
            return;
        };
        let placed = std::fs::read(path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|font| self.pdf.use_font(page, font))
            .and_then(|()| self.pdf.type_text(page, at, &text));
        if let Err(error) = placed {
            self.error = Some(error);
            self.refused = Some((page, at, text));
        } else {
            self.error = None;
        }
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
        let page = self.pages.current();
        if self.typing.is_some() {
            if k.key == "escape" {
                self.typing = None;
                window.focus(&self.focus, cx);
                cx.notify();
            }
            return;
        }
        match (
            k.key.as_str(),
            k.modifiers.platform || k.modifiers.control,
            k.modifiers.shift,
        ) {
            ("z", true, false) => self.edit(cx, |pdf, _| pdf.undo()),
            ("z", true, true) | ("y", true, false) => self.edit(cx, |pdf, _| pdf.redo()),
            ("pagedown" | "right", false, _) => self
                .pages
                .reveal((page + 1).min(self.pages.count().saturating_sub(1))),
            ("pageup" | "left", false, _) => self.pages.reveal(page.saturating_sub(1)),
            ("home", _, _) => self.pages.reveal(0),
            ("end", _, _) => self.pages.reveal(self.pages.count().saturating_sub(1)),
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
                        move |this, _, window, cx| {
                            this.place_text(window, cx);
                            this.tool = choice;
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

    fn render_page(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scale = self.pages.px_per_pt();
        let mut overlay = Vec::new();
        if let (Tool::Mark(kind), Some((page, points))) = (self.tool, &self.stroke)
            && *page == index
        {
            overlay.push(stroke_preview(kind, points.clone(), scale));
        }
        if let Some((_, [x, y])) = self.typing.filter(|(page, _)| *page == index) {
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
                        Input::new(&self.text)
                            .xsmall()
                            .appearance(false)
                            .text_color(black()),
                    )
                    .into_any_element(),
            );
        }
        let pdf = &mut self.pdf;
        self.pages.page(
            index,
            window,
            |scale| pdf.render_page(index, scale),
            overlay,
        )
    }
}

impl Render for PdfView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.pages.sync(
            self.pdf.revision() as u64,
            self.pdf.page_sizes(),
            window,
            cx,
        );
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
                    .child(
                        list(self.pages.list.clone(), cx.processor(Self::render_page)).size_full(),
                    ),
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
        self.pdf.is_dirty()
    }

    fn save(&mut self, path: &Path) -> Result<(), String> {
        self.pdf.save(path)
    }

    fn zoom(&mut self, direction: i32, window: &mut Window, cx: &mut Context<Self>) {
        self.pages.step_zoom(direction, window, cx);
        cx.notify();
    }
}

/// The mark being drawn, as the engine will draw it.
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
    fn text_and_ink_are_put_on_the_page(cx: &mut TestAppContext) {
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
}
