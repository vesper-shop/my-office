//! Only the thumbnails in view are drawn, so a long deck opens as fast as a short one.

use std::collections::HashSet;
use std::ops::Range;

use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;

use super::PresentationView;
use crate::editor::raster::render_image;
use crate::reorder::{Item, Reordered};

const RAIL_W: f32 = 196.0;
const THUMB_W: f32 = 148.0;

impl PresentationView {
    pub(super) fn render_rail(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = self.deck.slide_count();
        let keys: HashSet<_> = (0..count).filter_map(|i| self.deck.slide_key(i)).collect();
        for (_, image) in self.thumbs.extract_if(|key, _| !keys.contains(key)) {
            cx.drop_image(image, Some(window));
        }
        let theme = cx.theme();
        let (border, background) = (theme.border, theme.background);
        uniform_list("rail", count, cx.processor(Self::render_thumbnails))
            .w(px(RAIL_W))
            .flex_none()
            .h_full()
            .py_2()
            .track_scroll(&self.rail)
            .border_r_1()
            .border_color(border)
            .bg(background)
    }

    fn render_thumbnails(
        &mut self,
        slides: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let (w, h) = self.deck.slide_size();
        let scale = f64::from(THUMB_W * window.scale_factor()) / w;
        let current = self.deck.current_slide();
        let theme = cx.theme().colors;
        slides
            .map(|i| {
                let image = self.deck.slide_key(i).and_then(|key| {
                    if let Some(image) = self.thumbs.get(&key) {
                        return Some(image.clone());
                    }
                    let image = render_image(self.deck.render(i, scale, false)?);
                    self.thumbs.insert(key, image.clone());
                    Some(image)
                });
                let name = SharedString::from(format!("Slide {}", i + 1));
                let slide = div()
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
                    );
                let item = Item {
                    list: "slides",
                    axis: Axis::Vertical,
                    index: i,
                    name,
                };
                let reorder = cx.listener(|this, it: &Reordered, _, cx| {
                    this.run("slide.move", json!({ "from": it.from, "to": it.to }), cx)
                });
                item.reorderable(slide, reorder)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;
    use gpui_kit::test::{TestEventExt, TestWindowExt};

    use super::super::tests::Deck;
    use super::*;
    use ::presentation::Presentation;

    #[gpui_kit::test]
    fn thumbnails_in_view(cx: &mut TestAppContext) {
        let mut slides = Presentation::new();
        for _ in 0..59 {
            slides.run("slide.new", json!({})).unwrap();
        }
        slides.go(0);
        let mut deck = Deck::open(slides, cx);
        let drawn = deck.view(|view| view.thumbs.len());
        assert!((1..30).contains(&drawn), "{drawn} thumbnails");
        deck.press("end");
        deck.step(|_, _| {});
        deck.view(|view| {
            let last = view.deck.slide_key(59).unwrap();
            assert!(view.thumbs.contains_key(&last));
            assert!(view.thumbs.len() < 60);
        });
    }

    #[gpui_kit::test]
    fn thumbnail_of_an_edited_slide(cx: &mut TestAppContext) {
        let mut deck = Deck::open(Presentation::new(), cx);
        let image = |view: &PresentationView| {
            let key = view.deck.slide_key(0).unwrap();
            view.thumbs[&key].id
        };
        let blank = deck.view(image);
        deck.edit_title();
        assert_eq!(deck.view(image), blank);
        deck.input("Title");
        assert_ne!(deck.view(image), blank);
        assert_eq!(deck.view(|view| view.thumbs.len()), 1);
    }

    #[gpui_kit::test]
    fn dragged_thumbnail(cx: &mut TestAppContext) {
        let mut slides = Presentation::new();
        for _ in 0..2 {
            slides.run("slide.new", json!({})).unwrap();
        }
        let keys = [0, 1, 2].map(|i| slides.slide_key(i));
        let mut deck = Deck::open(slides, cx);
        let order = |deck: &Deck| {
            let place = |i| {
                keys.iter()
                    .position(|key| *key == deck.view(|it| it.deck.slide_key(i)))
            };
            (
                [0, 1, 2].map(|i| place(i).unwrap()),
                deck.view(|it| it.deck.current_slide()),
            )
        };
        let first = point(px(RAIL_W / 2.0), px(100.0));
        let last = first + point(px(0.0), px(2.0 * (THUMB_W * 9.0 / 16.0 + 12.0)));
        deck.step(|window, cx| window.drag(first, last, cx));
        assert_eq!(order(&deck), ([1, 2, 0], 2));
        deck.press("secondary-alt-pagedown");
        deck.press("secondary-alt-pageup");
        assert_eq!(order(&deck), ([1, 0, 2], 1));
        deck.press("secondary-z");
        deck.press("secondary-z");
        assert_eq!(order(&deck).0, [0, 1, 2]);
    }

    #[gpui_kit::test]
    fn clicked_thumbnail(cx: &mut TestAppContext) {
        let mut slides = Presentation::new();
        slides.run("slide.new", json!({})).unwrap();
        let mut deck = Deck::open(slides, cx);
        let first = point(px(RAIL_W / 2.0), px(100.0));
        deck.step(|window, cx| {
            window.pointer_down(first, MouseButton::Left, cx);
            window.pointer_up(first, MouseButton::Left, cx);
        });
        assert_eq!(deck.view(|view| view.deck.current_slide()), 0);
        deck.press("down");
        assert_eq!(deck.view(|view| view.deck.current_slide()), 1);
    }
}
