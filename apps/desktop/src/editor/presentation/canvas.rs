use std::sync::Arc;

use ::presentation::Overlay;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::PresentationView;
use crate::editor::canvas_color;
use crate::editor::raster::render_image;

const MARGIN: f32 = 40.0;

impl PresentationView {
    pub(super) fn render_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        div()
            .flex_1()
            .overflow_hidden()
            .bg(canvas_color(cx))
            // Handles reach beyond the slide.
            .when(self.deck.slide_count() > 0, |d| {
                d.on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            })
            .child(container_query(move |area, window, cx| {
                view.update(cx, |view, cx| view.render_slide(area, window, cx))
            }))
    }

    fn render_slide(
        &mut self,
        area: Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (width, height) = self.deck.slide_size();
        let fit = |room: Pixels, length: f64| f64::from(room - px(2.0 * MARGIN)).max(80.0) / length;
        let scale = fit(area.width, width).min(fit(area.height, height));
        let image = self.slide_image(scale * f64::from(window.scale_factor()), window, cx);
        let mut overlay = self.deck.overlay();
        if !self.focus.is_focused(window) || !self.blink.read(cx).visible() {
            overlay.caret = None;
        }
        let view = cx.entity();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .when_some(image, |d, image| {
                d.child(
                    div()
                        .relative()
                        .w(px((width * scale) as f32))
                        .h(px((height * scale) as f32))
                        .bg(white())
                        .shadow_md()
                        .child(img(image).size_full())
                        .child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, _, window, cx| {
                                    view.update(cx, |view, cx| {
                                        view.bounds = bounds;
                                        view.paint_overlay(&overlay, window, cx);
                                        view.listen(window, cx);
                                    });
                                },
                            )
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                        ),
                )
            })
    }

    /// `scale` is in pixels per slide point.
    fn slide_image(
        &mut self,
        scale: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        let index = self.deck.current_slide();
        let key = (self.deck.revision(), index, (scale * 1000.0) as u32);
        if let Some((drawn, image)) = &self.slide
            && *drawn == key
        {
            return Some(image.clone());
        }
        if let Some((_, old)) = self.slide.take() {
            cx.drop_image(old, Some(window));
        }
        let image = render_image(self.deck.render(index, scale, true)?);
        self.slide = Some((key, image.clone()));
        Some(image)
    }

    /// A drag goes on outside the canvas, where only the window hears of it.
    fn listen(&self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        window.handle_input(
            &self.focus,
            ElementInputHandler::new(self.bounds, view.clone()),
            cx,
        );
        window.on_mouse_event({
            let view = view.clone();
            move |event: &MouseMoveEvent, phase, _, cx| {
                if phase.bubble() {
                    view.update(cx, |view, cx| view.on_drag(event, cx));
                }
            }
        });
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() {
                view.update(cx, |view, cx| view.on_release(event, cx));
            }
        });
    }

    fn paint_overlay(&self, overlay: &Overlay, window: &mut Window, cx: &App) {
        let place = |at| self.in_window(at);
        let theme = cx.theme();
        let ring = theme.ring;
        let mut shape = |builder: PathBuilder, corners: &[[f64; 2]], color: Hsla| {
            let corners: Vec<_> = corners.iter().map(|corner| place(*corner)).collect();
            let mut path = builder;
            path.add_polygon(&corners, true);
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        for corners in &overlay.text {
            shape(PathBuilder::fill(), corners, theme.selection);
        }
        for line in &overlay.composition {
            shape(PathBuilder::stroke(px(1.0)), line, black());
        }
        if let Some([x0, y0, x1, y1]) = overlay.caret {
            let line = [[x0, y0], [x1, y1]];
            shape(PathBuilder::stroke(px(1.5)), &line, theme.caret);
        }
        for frame in &overlay.selected {
            let corners = [0, 2, 4, 6].map(|corner| frame.handles[corner]);
            shape(PathBuilder::stroke(px(1.0)), &corners, ring);
        }
        let mut knob = |at: [f64; 2], size: f32, radius: f32| {
            let bounds = Bounds::centered_at(place(at), gpui_kit::size(px(size), px(size)));
            window.paint_quad(quad(
                bounds,
                px(radius),
                white(),
                px(1.0),
                ring,
                BorderStyle::Solid,
            ));
        };
        for frame in overlay.selected.iter().filter(|frame| frame.resizable) {
            for handle in frame.handles {
                knob(handle, 7.0, 0.0);
            }
            if let Some(rotate) = frame.rotate {
                knob(rotate, 9.0, 4.5);
            }
        }
        if let Some([left, top, right, bottom]) = overlay.marquee {
            let bounds = Bounds::from_corners(place([left, top]), place([right, bottom]));
            let inside = ring.opacity(0.08);
            window.paint_quad(quad(
                bounds,
                px(0.0),
                inside,
                px(1.0),
                ring,
                BorderStyle::Solid,
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::{TestEventExt, TestWindowExt};
    use serde_json::json;

    use super::super::tests::Deck;
    use super::*;
    use ::presentation::Presentation;

    #[gpui_kit::test]
    fn slide_position(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        for window in [size(px(1200.0), px(800.0)), size(px(640.0), px(400.0))] {
            deck.resize(window);
            let slide = deck.view(|view| view.bounds);
            let (left, right) = (slide.left() - px(196.0), window.width - slide.right());
            assert!((left - right).abs() < px(1.0), "{slide:?} in {window:?}");
            assert!(left >= px(MARGIN), "{slide:?} in {window:?}");
            assert!(slide.bottom() < window.height, "{slide:?} in {window:?}");
        }
    }

    #[gpui_kit::test]
    fn drag_beyond_the_slide(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        deck.select_title();
        let frame = deck.selected();
        let [x, y] = frame.handles[4];
        let (from, slide) = deck.view(|view| (view.in_window([x, y]), view.bounds));
        let below = point(from.x, slide.bottom() + px(30.0));
        deck.step(|window, cx| {
            window.pointer_down(from, MouseButton::Left, cx);
            window.pointer_move(below, Some(MouseButton::Left), cx);
            window.pointer_up(below, MouseButton::Left, cx);
        });
        let (_, height) = deck.view(|view| view.deck.slide_size());
        assert!(deck.selected().handles[4][1] > height);

        let dropped = deck.selected();
        deck.step(|window, cx| window.pointer_move(from, None, cx));
        assert_eq!(deck.selected(), dropped);

        deck.step(|window, cx| window.drag(below, from, cx));
        assert!((deck.selected().handles[4][1] - y).abs() < 4.0);
    }

    #[gpui_kit::test]
    fn click_beside_the_slide(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        deck.select_title();
        let beside = deck.view(|view| view.bounds.origin) - point(px(20.0), px(0.0));
        deck.step(|window, cx| {
            window.pointer_down(beside, MouseButton::Left, cx);
            window.pointer_up(beside, MouseButton::Left, cx);
        });
        assert!(deck.view(|view| view.deck.overlay().selected.is_empty()));
    }

    #[gpui_kit::test]
    fn marquee_around_the_slide(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        let slide = deck.view(|view| view.bounds);
        let beyond = point(px(20.0), px(20.0));
        let (from, to) = (slide.origin - beyond, slide.bottom_right() + beyond);
        deck.step(|window, cx| {
            window.pointer_down(from, MouseButton::Left, cx);
            window.pointer_move(to, Some(MouseButton::Left), cx);
        });
        assert!(deck.view(|view| view.deck.overlay().marquee.is_some()));
        deck.step(|window, cx| window.pointer_up(to, MouseButton::Left, cx));
        let overlay = deck.view(|view| view.deck.overlay());
        assert_eq!(overlay.marquee, None);
        assert_eq!(overlay.selected.len(), 2);
    }

    #[gpui_kit::test]
    fn deck_without_slides(cx: &mut TestAppContext) {
        let mut empty = Presentation::new();
        empty.run("slide.delete", json!({})).unwrap();
        assert_eq!(empty.slide_count(), 0);
        let mut deck = Deck::open(empty, cx);
        deck.press("down");
        assert!(deck.view(|view| view.slide.is_none()));
        assert_eq!(deck.view(|view| view.bounds), Bounds::default());
        deck.step(|window, cx| window.click("new-slide", cx));
        assert!(deck.view(|view| view.slide.is_some()));
    }
}
