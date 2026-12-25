//! The list that draws the pages in view: the engine's raster, and what its editor lays over it.

use std::sync::Arc;

use gpui_kit::component::scroll::{ScrollableElement as _, ScrollbarAxis};
use gpui_kit::component::v_virtual_list;
use gpui_kit::*;
use image::RgbaImage;

use super::{GAP, Pages};

pub trait PageView: Render {
    fn pages(&mut self) -> &mut Pages;
    fn page_image(&mut self, page: usize, scale: f32) -> Option<RgbaImage>;
    /// What lies over a page, placed in page pixels.
    fn page_overlay(
        &mut self,
        page: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement>;
}

pub fn page_list<V: PageView>(pages: &Pages, cx: &Context<V>) -> impl IntoElement {
    div()
        .size_full()
        .relative()
        .child(
            v_virtual_list(
                cx.entity(),
                "pages",
                pages.rows.clone(),
                |view, shown, window, cx| {
                    shown.map(|page| page_row(view, page, window, cx)).collect()
                },
            )
            .with_item_to_measure_index(pages.widest)
            .track_scroll(&pages.scroll),
        )
        .scrollbar(&pages.scroll, ScrollbarAxis::Both)
}

fn page_row<V: PageView>(
    view: &mut V,
    page: usize,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Div {
    let overlay = view.page_overlay(page, window, cx);
    let pages = view.pages();
    let (width, height) = pages.sizes[page];
    let entity = cx.entity();
    div()
        .w_full()
        .min_w(pages.rows[page].width + px(2.0 * GAP))
        .flex()
        .justify_center()
        .pt(px(GAP))
        .child(
            div()
                .relative()
                .flex_none()
                .w(px(width * pages.px_per_pt()))
                .h(px(height * pages.px_per_pt()))
                .bg(white())
                .shadow_sm()
                .child(
                    canvas(
                        move |bounds, window, cx| {
                            window
                                .content_mask()
                                .bounds
                                .intersects(&bounds)
                                .then(|| {
                                    entity.update(cx, |view, _| page_raster(view, page, window))
                                })
                                .flatten()
                        },
                        |bounds, image, window, _| {
                            if let Some(image) = image {
                                // Without room in the atlas the page stays white.
                                window
                                    .paint_image(
                                        bounds,
                                        bounds,
                                        Corners::default(),
                                        image,
                                        0,
                                        false,
                                    )
                                    .ok();
                            }
                        },
                    )
                    .size_full(),
                )
                .children(overlay),
        )
}

fn page_raster<V: PageView>(
    view: &mut V,
    page: usize,
    window: &Window,
) -> Option<Arc<RenderImage>> {
    let pages = view.pages();
    let scale = pages.px_per_pt() * window.scale_factor();
    let revision = pages.revision;
    let mut rasters = std::mem::take(&mut pages.rasters);
    let image = rasters.page(page, revision, scale, || view.page_image(page, scale));
    view.pages().rasters = rasters;
    image
}

/// A rectangle in page points, positioned over a page drawn at `scale` pixels per point.
pub fn page_rect(x: f32, y: f32, w: f32, h: f32, scale: f32) -> Div {
    div()
        .absolute()
        .left(px(x * scale))
        .top(px(y * scale))
        .w(px(w * scale))
        .h(px(h * scale))
}
