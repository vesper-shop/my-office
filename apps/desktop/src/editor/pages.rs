//! A vertical run of fixed-size pages (documents, PDF): where each one is, how far they are
//! scrolled and which one is current.

use std::rc::Rc;

use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::*;

mod list;

pub use self::list::{PageView, page_list, page_rect};
use super::raster::Rasters;

/// Space between pages and around them, in pixels.
pub const GAP: f32 = 20.0;
const POINT: f32 = 96.0 / 72.0;
const ZOOM_STEPS: &[f32] = &[
    0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];

pub struct Pages {
    scroll: VirtualListScrollHandle,
    zoom: f32,
    /// Page sizes in points.
    sizes: Vec<(f32, f32)>,
    tops: Vec<Pixels>,
    rows: Rc<Vec<Size<Pixels>>>,
    widest: usize,
    revision: u64,
    rasters: Rasters,
    /// A place on a page, in points, to bring into view once the pages are up to date.
    target: Option<(usize, Bounds<f32>)>,
    /// The page last picked by a click or a key, and the scroll offset it holds for.
    picked: Option<(usize, Point<Pixels>)>,
}

impl Pages {
    pub fn new() -> Self {
        Self {
            scroll: VirtualListScrollHandle::new(),
            zoom: 1.0,
            sizes: Vec::new(),
            tops: Vec::new(),
            rows: Rc::default(),
            widest: 0,
            revision: 0,
            rasters: Rasters::default(),
            target: None,
            picked: None,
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

    pub fn sync(&mut self, revision: u64, sizes: Vec<(f32, f32)>) {
        self.revision = revision;
        if sizes != self.sizes {
            self.sizes = sizes;
            self.measure();
        }
        if let Some((page, place)) = self.target.take()
            && let Some(area) = self.area(page)
        {
            let start = area.origin + place.origin.map(px) * self.px_per_pt();
            let end = start + Point::from(place.size).map(px) * self.px_per_pt();
            let (view, offset) = (self.scroll.bounds().size, self.scroll.offset());
            let nearest = |offset: Pixels, view: Pixels, start: Pixels, end: Pixels| {
                offset.min(view - end - px(GAP)).max(px(GAP) - start)
            };
            self.scroll.set_offset(point(
                nearest(offset.x, view.width, start.x, end.x),
                nearest(offset.y, view.height, start.y, end.y),
            ));
        }
    }

    fn measure(&mut self) {
        let scale = self.px_per_pt();
        let last = self.sizes.len().saturating_sub(1);
        let mut top = px(0.0);
        self.tops.clear();
        let mut rows = Vec::with_capacity(self.sizes.len());
        for (page, (width, height)) in self.sizes.iter().enumerate() {
            let gaps = if page == last { 2.0 } else { 1.0 } * GAP;
            rows.push(size(px(width * scale), px(height * scale + gaps)));
            self.tops.push(top + px(GAP));
            top += rows[page].height;
        }
        self.widest = (0..rows.len())
            .max_by(|a, b| rows[*a].width.cmp(&rows[*b].width))
            .unwrap_or_default();
        self.rows = Rc::new(rows);
    }

    fn height(&self) -> Pixels {
        match (self.tops.last(), self.rows.last()) {
            (Some(top), Some(row)) => *top - px(GAP) + row.height,
            _ => px(0.0),
        }
    }

    /// Where a page is in the list, before scrolling.
    fn area(&self, page: usize) -> Option<Bounds<Pixels>> {
        let (width, height) = *self.sizes.get(page)?;
        let size = size(width, height).map(|side| px(side * self.px_per_pt()));
        let left = (self.scroll.bounds().size.width - size.width) / 2.0;
        Some(Bounds::new(point(left.max(px(GAP)), self.tops[page]), size))
    }

    pub fn step_zoom(&mut self, direction: i32) {
        let next = if direction > 0 {
            ZOOM_STEPS.iter().find(|z| **z > self.zoom + 0.001)
        } else {
            ZOOM_STEPS.iter().rev().find(|z| **z < self.zoom - 0.001)
        };
        let Some(next) = next else { return };
        let view = self.scroll.bounds().size.center();
        let middle = view - self.scroll.offset();
        let page = self
            .tops
            .partition_point(|top| *top <= middle.y)
            .saturating_sub(1);
        let Some(before) = self.area(page) else {
            return;
        };
        let place = (middle - before.origin) * (next / self.zoom);
        self.zoom = *next;
        self.measure();
        if let Some(after) = self.area(page) {
            self.scroll.set_offset(view - after.origin - place);
        }
    }

    /// The page commands are about: the one picked last, until the view scrolls, else the one
    /// that shows most.
    pub fn current(&self) -> usize {
        let offset = self.scroll.offset();
        if let Some((page, picked)) = self.picked
            && (picked.y - offset.y).abs() < px(1.0)
        {
            return page.min(self.count().saturating_sub(1));
        }
        let view = Bounds::new(-offset, self.scroll.bounds().size);
        let mut most = (0, px(0.0));
        for page in 0..self.count() {
            let shown = self.area(page).map_or(px(0.0), |area| {
                area.bottom().min(view.bottom()) - area.top().max(view.top())
            });
            if shown > most.1 {
                most = (page, shown);
            }
        }
        most.0
    }

    pub fn pick(&mut self, page: usize) {
        self.picked = Some((page, self.scroll.offset()));
    }

    pub fn go_to(&mut self, page: usize) {
        let page = page.min(self.count().saturating_sub(1));
        let Some(area) = self.area(page) else { return };
        let end = (self.scroll.bounds().size.height - self.height()).min(px(0.0));
        let top = (px(GAP) - area.top()).max(end);
        self.scroll.set_offset(point(self.scroll.offset().x, top));
        self.pick(page);
    }

    pub fn scroll_by(&self, distance: Pixels) {
        let offset = self.scroll.offset();
        self.scroll.set_offset(point(offset.x, offset.y - distance));
    }

    pub fn view_height(&self) -> Pixels {
        self.scroll.bounds().size.height
    }

    /// Scrolls just enough to show a rectangle in page points, once the pages are up to date.
    pub fn reveal(&mut self, page: usize, x: f32, y: f32, w: f32, h: f32) {
        self.target = Some((page, Bounds::new(point(x, y), size(w, h))));
    }

    /// A window position as (page, x, y) in page points, if it is over a page.
    pub fn hit(&self, position: Point<Pixels>) -> Option<(usize, f32, f32)> {
        let position = position - self.scroll.bounds().origin - self.scroll.offset();
        let scale = self.px_per_pt();
        (0..self.count()).find_map(|page| {
            let area = self.area(page)?;
            let place = position - area.origin;
            area.contains(&position)
                .then(|| (page, f32::from(place.x) / scale, f32::from(place.y) / scale))
        })
    }

    /// A rectangle in page points as window bounds.
    pub fn window_rect(
        &self,
        page: usize,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
    ) -> Option<Bounds<Pixels>> {
        let scale = self.px_per_pt();
        let list = self.scroll.bounds().origin + self.scroll.offset();
        Some(Bounds::new(
            list + self.area(page)?.origin + point(px(x * scale), px(y * scale)),
            size(px(w * scale), px(h * scale)),
        ))
    }

    pub fn hide(&mut self) {
        self.rasters.clear();
    }
}
