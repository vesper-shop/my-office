//! A vertical run of fixed-size pages (documents, PDF) rendered lazily as they scroll into view.
//!
//! Rasters are cached per page for one document revision and one zoom; anything else drops them
//! from the GPU atlas. Page bounds from the last paint map pointer positions to page points.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use image::RgbaImage;

use super::raster::render_image;

/// Space between pages and around them, in pixels.
pub const GAP: f32 = 20.0;
const POINT: f32 = 96.0 / 72.0;
const ZOOM_STEPS: &[f32] = &[
    0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];

pub struct Pages {
    pub list: ListState,
    zoom: f32,
    sizes: Vec<(f32, f32)>,
    revision: u64,
    scale: f32,
    images: HashMap<usize, Arc<RenderImage>>,
    bounds: Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>,
}

impl Pages {
    pub fn new() -> Self {
        Self {
            list: ListState::new(0, ListAlignment::Top, px(1200.0)),
            zoom: 1.0,
            sizes: Vec::new(),
            revision: 0,
            scale: 0.0,
            images: HashMap::new(),
            bounds: Rc::default(),
        }
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn px_per_pt(&self) -> f32 {
        self.zoom * POINT
    }

    pub fn count(&self) -> usize {
        self.sizes.len()
    }

    /// Takes the document's current pages; a new revision invalidates every raster.
    pub fn sync(
        &mut self,
        revision: u64,
        sizes: Vec<(f32, f32)>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if revision != self.revision {
            self.revision = revision;
            self.clear(window, cx);
        }
        if sizes != self.sizes {
            self.list.reset(sizes.len());
            self.sizes = sizes;
        }
    }

    pub fn step_zoom(&mut self, direction: i32, window: &mut Window, cx: &mut App) {
        let next = if direction > 0 {
            ZOOM_STEPS.iter().find(|z| **z > self.zoom + 0.001)
        } else {
            ZOOM_STEPS.iter().rev().find(|z| **z < self.zoom - 0.001)
        };
        if let Some(zoom) = next {
            self.zoom = *zoom;
            self.clear(window, cx);
            self.list.reset(self.sizes.len());
        }
    }

    /// The page at the top of the viewport.
    pub fn current(&self) -> usize {
        self.list
            .logical_scroll_top()
            .item_ix
            .min(self.sizes.len().saturating_sub(1))
    }

    pub fn reveal(&self, page: usize) {
        self.list.scroll_to_reveal_item(page);
    }

    /// A window position as (page, x, y) in page points, if it is over a page.
    pub fn hit(&self, position: Point<Pixels>) -> Option<(usize, f32, f32)> {
        let scale = self.px_per_pt();
        self.bounds
            .borrow()
            .iter()
            .find(|(_, b)| b.contains(&position))
            .map(|(page, b)| {
                let local = position - b.origin;
                (
                    *page,
                    f32::from(local.x) / scale,
                    f32::from(local.y) / scale,
                )
            })
    }

    /// A rectangle in page points as window bounds, if the page was painted.
    pub fn window_rect(
        &self,
        page: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) -> Option<Bounds<Pixels>> {
        let scale = self.px_per_pt();
        let origin = self.bounds.borrow().get(&page)?.origin;
        Some(Bounds::new(
            origin + point(px(x * scale), px(y * scale)),
            size(px(w * scale), px(h * scale)),
        ))
    }

    /// One page: its raster with `overlay` (positioned in page pixels) on top.
    pub fn page(
        &mut self,
        index: usize,
        window: &mut Window,
        render: impl FnOnce(f32) -> Option<RgbaImage>,
        overlay: Vec<AnyElement>,
    ) -> AnyElement {
        let Some(&(w, h)) = self.sizes.get(index) else {
            return div().into_any_element();
        };
        let scale = self.px_per_pt() * window.scale_factor();
        if scale != self.scale {
            self.scale = scale;
            for (_, image) in self.images.drain() {
                window.drop_image(image).ok();
            }
        }
        let image = match self.images.get(&index) {
            Some(image) => Some(image.clone()),
            None => render(scale).map(render_image).inspect(|image| {
                self.images.insert(index, image.clone());
            }),
        };
        let bounds = self.bounds.clone();
        let (width, height) = (px(w * self.px_per_pt()), px(h * self.px_per_pt()));
        div()
            .w_full()
            .flex()
            .justify_center()
            .pt(px(GAP))
            .when(index + 1 == self.sizes.len(), |d| d.pb(px(GAP)))
            .child(
                div()
                    .relative()
                    .w(width)
                    .h(height)
                    .bg(white())
                    .shadow_sm()
                    .when_some(image, |d, image| d.child(img(image).size_full()))
                    .children(overlay)
                    .child(
                        canvas(
                            move |b, _, _| bounds.borrow_mut().insert(index, b),
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                    ),
            )
            .into_any_element()
    }

    fn clear(&mut self, window: &mut Window, cx: &mut App) {
        for (_, image) in self.images.drain() {
            cx.drop_image(image, Some(window));
        }
        self.bounds.borrow_mut().clear();
    }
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
