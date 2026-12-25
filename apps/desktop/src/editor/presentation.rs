//! Presentation view: DeckCraft slides with a thumbnail rail, pointer tools and text editing.

use std::cell::Cell as Shared;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use ::presentation::{Gesture, Presentation};
use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::{Value, json};

use super::caret::Blink;
use super::keys::Shortcuts;
use super::raster::render_image;
use super::{FileView, canvas_color, separator, status_bar, tool, toolbar};

const RAIL_W: f32 = 196.0;
const THUMB_W: f32 = 148.0;
const MARGIN: f32 = 40.0;

pub struct PresentationView {
    deck: Presentation,
    focus: FocusHandle,
    keys: Shortcuts,
    rail: UniformListScrollHandle,
    /// Thumbnails keyed by slide content, so only edited slides are drawn again.
    thumbs: HashMap<usize, Arc<RenderImage>>,
    /// The slide on the canvas: (revision, slide, scale) it was drawn for.
    slide: Option<((u64, usize, u32), Arc<RenderImage>)>,
    /// Where the slide and the area around it were last painted.
    bounds: Rc<Shared<Bounds<Pixels>>>,
    area: Rc<Shared<Bounds<Pixels>>>,
    marked: Option<String>,
    dragging: bool,
    blink: Entity<Blink>,
}

impl PresentationView {
    pub fn new(deck: Presentation, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        Self {
            deck,
            blink: Blink::new(&focus, window, cx),
            focus,
            keys: Shortcuts::new(Presentation::shortcuts()),
            rail: UniformListScrollHandle::new(),
            thumbs: HashMap::new(),
            slide: None,
            bounds: Rc::default(),
            area: Rc::default(),
            marked: None,
            dragging: false,
        }
    }

    fn run(&mut self, id: &str, params: Value, cx: &mut Context<Self>) {
        // A command that does not apply (Copy with nothing selected) leaves the deck as it was.
        let _ = super::clipboard::run(id, params, cx, |id, params| self.deck.run(id, params));
        self.blink.update(cx, Blink::restart);
        self.rail
            .scroll_to_item(self.deck.current_slide(), ScrollStrategy::Nearest);
        cx.notify();
    }

    fn go(&mut self, index: usize, cx: &mut Context<Self>) {
        self.deck.go(index);
        self.rail.scroll_to_item(index, ScrollStrategy::Nearest);
        cx.notify();
    }

    /// Points per pixel on the canvas, from the last paint.
    fn to_slide(&self, position: Point<Pixels>) -> (f64, f64, f64) {
        let b = self.bounds.get();
        let (w, _) = self.deck.slide_size();
        let scale = f64::from(f32::from(b.size.width)) / w;
        let local = position - b.origin;
        (
            f64::from(f32::from(local.x)) / scale,
            f64::from(f32::from(local.y)) / scale,
            4.0 / scale,
        )
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let m = &keystroke.modifiers;
        let editing = self.deck.is_editing_text();
        let id = match keystroke.key.as_str() {
            "left" | "right" | "up" | "down" if editing => {
                let to = if m.alt {
                    format!("word{}", capitalize(&keystroke.key))
                } else {
                    keystroke.key.clone()
                };
                self.run("text.move", json!({ "to": to, "extend": m.shift }), cx);
                cx.stop_propagation();
                return;
            }
            "backspace" | "delete" if editing => {
                let dir = if keystroke.key == "delete" {
                    "forward"
                } else {
                    "backward"
                };
                self.run("text.delete", json!({ "dir": dir }), cx);
                cx.stop_propagation();
                return;
            }
            "enter" if editing => {
                self.run("text.insert", json!({ "text": "\n" }), cx);
                cx.stop_propagation();
                return;
            }
            "escape" if editing => "text.exit",
            "backspace" => "edit.delete",
            "up" | "left" | "pageup" if !editing => {
                self.go(self.deck.current_slide().saturating_sub(1), cx);
                cx.stop_propagation();
                return;
            }
            "down" | "right" | "pagedown" if !editing => {
                self.go(
                    (self.deck.current_slide() + 1).min(self.deck.slide_count().saturating_sub(1)),
                    cx,
                );
                cx.stop_propagation();
                return;
            }
            _ => match self.keys.command(keystroke) {
                Some(id) => id,
                None => return,
            },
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
        let (x, y, tolerance) = self.to_slide(event.position);
        let gesture = if event.click_count >= 2 {
            Gesture::DoubleClick
        } else {
            Gesture::Down
        };
        self.deck
            .pointer(gesture, x, y, event.modifiers.shift, tolerance);
        self.dragging = gesture == Gesture::Down;
        self.blink.update(cx, Blink::restart);
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.dragging && event.pressed_button == Some(MouseButton::Left) {
            let (x, y, tolerance) = self.to_slide(event.position);
            self.deck
                .pointer(Gesture::Drag, x, y, event.modifiers.shift, tolerance);
            self.blink.update(cx, Blink::restart);
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.dragging) {
            let (x, y, tolerance) = self.to_slide(event.position);
            self.deck
                .pointer(Gesture::Up, x, y, event.modifiers.shift, tolerance);
            cx.notify();
        }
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

    fn render_rail(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.deck.slide_count();
        let keys: Vec<_> = (0..count).filter_map(|i| self.deck.slide_key(i)).collect();
        for (_, image) in self.thumbs.extract_if(|key, _| !keys.contains(key)) {
            cx.drop_image(image, Some(window));
        }
        let theme = cx.theme();
        let (border, background) = (theme.border, theme.background);
        // Only the thumbnails in view are drawn, so a long deck opens as fast as a short one.
        uniform_list(
            "rail",
            count,
            cx.processor(|this, slides: Range<usize>, window, cx| {
                let (w, h) = this.deck.slide_size();
                let scale = f64::from(THUMB_W * window.scale_factor()) / w;
                let current = this.deck.current_slide();
                let theme = cx.theme().colors;
                slides
                    .map(|i| {
                        let image = this.deck.slide_key(i).and_then(|key| {
                            if let Some(image) = this.thumbs.get(&key) {
                                return Some(image.clone());
                            }
                            let image = render_image(this.deck.render(i, scale, false)?);
                            this.thumbs.insert(key, image.clone());
                            Some(image)
                        });
                        div()
                            .id(("slide", i))
                            .flex()
                            .gap_2()
                            .px_3()
                            .py_1p5()
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| this.go(i, cx)))
                            .child(
                                div()
                                    .w(px(16.0))
                                    .text_xs()
                                    .text_right()
                                    .text_color(theme.muted_foreground)
                                    .child((i + 1).to_string()),
                            )
                            .child(
                                div()
                                    .w(px(THUMB_W))
                                    .h(px(THUMB_W * (h / w) as f32))
                                    .flex_none()
                                    .bg(white())
                                    .rounded_sm()
                                    .border_2()
                                    .border_color(if i == current {
                                        theme.ring
                                    } else {
                                        theme.border.opacity(0.0)
                                    })
                                    .shadow_xs()
                                    .overflow_hidden()
                                    .when_some(image, |d, image| d.child(img(image).size_full())),
                            )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .w(px(RAIL_W))
        .flex_none()
        .h_full()
        .py_2()
        .track_scroll(&self.rail)
        .border_r_1()
        .border_color(border)
        .bg(background)
    }

    fn render_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (w, h) = self.deck.slide_size();
        let fit = {
            let parent = self.area.get().size;
            let sx = (f32::from(parent.width) - 2.0 * MARGIN).max(80.0) / w as f32;
            let sy = (f32::from(parent.height) - 2.0 * MARGIN).max(45.0) / h as f32;
            sx.min(sy)
        };
        let (sw, sh) = (w as f32 * fit, h as f32 * fit);
        let index = self.deck.current_slide();
        let raster_scale = f64::from(fit * window.scale_factor());
        let key = (self.deck.revision(), index, (raster_scale * 1000.0) as u32);
        let image = match &self.slide {
            Some((k, image)) if *k == key => Some(image.clone()),
            _ => {
                if let Some((_, old)) = self.slide.take() {
                    cx.drop_image(old, Some(window));
                }
                self.deck
                    .render(index, raster_scale, true)
                    .map(render_image)
                    .inspect(|image| self.slide = Some((key, image.clone())))
            }
        };
        let overlay = self.deck.overlay();
        let theme = cx.theme();
        let scale = fit as f64;
        let at = |[x, y]: [f64; 2]| point(px((x * scale) as f32), px((y * scale) as f32));
        // Frames turn with their shapes, so their outlines are paths through the corners.
        let outlines: Vec<[Point<Pixels>; 4]> = overlay
            .selected
            .iter()
            .map(|frame| [0, 2, 4, 6].map(|i| at(frame.handles[i])))
            .collect();
        let color = theme.ring;
        let mut marks: Vec<AnyElement> = vec![
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    for corners in &outlines {
                        let mut path = PathBuilder::stroke(px(1.0));
                        path.move_to(bounds.origin + corners[3]);
                        for corner in corners {
                            path.line_to(bounds.origin + *corner);
                        }
                        if let Ok(path) = path.build() {
                            window.paint_path(path, color);
                        }
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .into_any_element(),
        ];
        let knob = |p: Point<Pixels>, size: f32| {
            div()
                .absolute()
                .left(p.x - px(size / 2.0))
                .top(p.y - px(size / 2.0))
                .size(px(size))
                .bg(white())
                .border_1()
                .border_color(theme.ring)
        };
        for frame in overlay.selected.iter().filter(|frame| frame.resizable) {
            marks.extend(frame.handles.map(|h| knob(at(h), 7.0).into_any_element()));
            marks.extend(
                frame
                    .rotate
                    .map(|r| knob(at(r), 9.0).rounded_full().into_any_element()),
            );
        }
        if let Some([x0, y0, _, y1]) = overlay.caret.filter(|_| self.focus.is_focused(window)) {
            let caret = div()
                .absolute()
                .left(px((x0 * scale) as f32))
                .top(px((y0 * scale) as f32))
                .h(px(((y1 - y0) * scale) as f32));
            marks.push(match &self.marked {
                Some(text) => caret
                    .bg(white())
                    .border_b_1()
                    .border_color(black())
                    .text_color(black())
                    .text_size(px(((y1 - y0) * scale * 0.75) as f32))
                    .child(text.clone())
                    .into_any_element(),
                None => caret
                    .w(px(1.5))
                    .when(self.blink.read(cx).visible(), |d| d.bg(theme.caret))
                    .into_any_element(),
            });
        }
        let bounds = self.bounds.clone();
        let area = self.area.clone();
        let entity = cx.entity();
        let focus = self.focus.clone();
        div()
            .flex_1()
            .relative()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(canvas_color(cx))
            .child(
                canvas(move |b, _, _| area.set(b), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .child(
                div()
                    .relative()
                    .w(px(sw))
                    .h(px(sh))
                    .bg(white())
                    .shadow_md()
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                    .on_mouse_move(cx.listener(Self::on_mouse_move))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                    .when_some(image, |d, image| d.child(img(image).size_full()))
                    .children(marks)
                    .child(
                        canvas(
                            move |b, _, _| bounds.set(b),
                            move |b, _, window, cx| {
                                window.handle_input(&focus, ElementInputHandler::new(b, entity), cx)
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    ),
            )
    }
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

impl Render for PresentationView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = format!(
            "Slide {} of {}",
            self.deck.current_slide() + 1,
            self.deck.slide_count()
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .key_context("Presentation")
            .on_key_down(cx.listener(Self::on_key))
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .min_h_0()
                    .child(self.render_rail(window, cx))
                    .child(self.render_canvas(window, cx)),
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

impl EntityInputHandler for PresentationView {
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
        if !text.is_empty() {
            if !self.deck.is_editing_text() {
                // Typing on a selected shape starts editing its text, as in PowerPoint.
                let _ = self.deck.run("text.edit", json!({}));
            }
            if self.deck.is_editing_text() {
                let _ = self.deck.insert(text);
            }
        }
        self.blink.update(cx, Blink::restart);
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
        self.marked = (!text.is_empty() && self.deck.is_editing_text()).then(|| text.to_string());
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let [x0, y0, _, y1] = self.deck.overlay().caret?;
        let b = self.bounds.get();
        let (w, _) = self.deck.slide_size();
        let scale = f64::from(f32::from(b.size.width)) / w;
        Some(Bounds::new(
            b.origin + point(px((x0 * scale) as f32), px((y0 * scale) as f32)),
            size(px(2.0), px(((y1 - y0) * scale) as f32)),
        ))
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
    fn only_the_thumbnails_in_view_are_drawn(cx: &mut TestAppContext) {
        let mut deck = Presentation::new();
        for _ in 0..59 {
            deck.run("slide.new", json!({})).unwrap();
        }
        deck.go(0);
        let (window, view) =
            crate::test_window(cx, |window, cx| PresentationView::new(deck, window, cx));
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            let drawn = view.read(cx).thumbs.len();
            assert!((1..30).contains(&drawn), "{drawn} thumbnails");
            view.update(cx, |view, cx| view.go(59, cx));
            window.render_frame(cx);
            window.render_frame(cx);
            let view = view.read(cx);
            let last = view.deck.slide_key(59).unwrap();
            assert!(view.thumbs.contains_key(&last));
            assert!(view.thumbs.len() < 60);
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn text_typed_into_a_placeholder_reaches_the_slide(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            PresentationView::new(Presentation::new(), window, cx)
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            view.update(cx, |view, cx| {
                let (w, h) = view.deck.slide_size();
                view.deck
                    .pointer(Gesture::DoubleClick, w / 2.0, h * 0.35, false, 4.0);
                window.focus(&view.focus, cx);
            });
            window.render_frame(cx);
            window.input("Hello", cx);
            window.press("backspace", cx);
        })
        .unwrap();
        cx.update(|cx| {
            let view = view.read(cx);
            assert!(view.deck.is_editing_text());
            assert!(view.deck.is_dirty());
            assert!(view.deck.overlay().caret.is_some());
        });
    }

    #[gpui_kit::test]
    fn pointer_coordinates_come_from_where_the_slide_is_drawn(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            PresentationView::new(Presentation::new(), window, cx)
        });
        cx.update_window(window, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.update(|cx| {
            let view = view.read(cx);
            // The slide is centred in its area, so the bounds recorded for hit-testing must be too.
            let (slide, area) = (view.bounds.get(), view.area.get());
            assert!(slide.size.width > px(0.0));
            let offset = slide.center() - area.center();
            assert!(
                offset.x.abs() < px(1.0) && offset.y.abs() < px(1.0),
                "{slide:?} in {area:?}"
            );
        });
    }

    #[gpui_kit::test]
    fn the_input_method_window_follows_the_slide_caret(cx: &mut TestAppContext) {
        let (window, view) = crate::test_window(cx, |window, cx| {
            PresentationView::new(Presentation::new(), window, cx)
        });
        cx.update_window(window, |_, window, cx| {
            window.render_frame(cx);
            view.update(cx, |view, cx| {
                let (w, h) = view.deck.slide_size();
                view.deck
                    .pointer(Gesture::DoubleClick, w / 2.0, h * 0.35, false, 4.0);
                window.focus(&view.focus, cx);
            });
        })
        .unwrap();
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
        let slide = cx.update(|cx| view.read(cx).bounds.get());
        for caret in [before, after] {
            assert!(slide.contains(&caret.origin), "{caret:?} on {slide:?}");
        }
        assert_ne!(after.origin.x, before.origin.x, "{before:?} -> {after:?}");
    }
}
