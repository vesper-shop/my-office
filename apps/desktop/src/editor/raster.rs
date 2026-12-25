//! Engine rasters (premultiplied RGBA) as GPUI images (premultiplied BGRA), and the cache that
//! keeps the pages of one file.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};

/// How many raster pixels stay cached, 256 MB of them: more than any window shows at once.
const CACHE: u64 = 64 << 20;
/// Pages this close to the one being drawn may share the window with it, whatever their size.
const NEAR: usize = 2;

pub fn render_image(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(image)]))
}

/// Page rasters of one document revision at one scale. GPUI frees the texture of an image once
/// it is dropped here.
#[derive(Default)]
pub struct Rasters {
    revision: u64,
    scale: f32,
    images: HashMap<usize, Arc<RenderImage>>,
}

impl Rasters {
    pub fn page(
        &mut self,
        page: usize,
        revision: u64,
        scale: f32,
        render: impl FnOnce() -> Option<RgbaImage>,
    ) -> Option<Arc<RenderImage>> {
        if (revision, scale) != (self.revision, self.scale) {
            (self.revision, self.scale) = (revision, scale);
            self.images.clear();
        }
        if let Some(image) = self.images.get(&page) {
            return Some(image.clone());
        }
        let image = render_image(render()?);
        self.images.insert(page, image.clone());
        self.evict(page);
        Some(image)
    }

    pub fn clear(&mut self) {
        self.images.clear();
    }

    fn evict(&mut self, page: usize) {
        let pixels = |image: &RenderImage| {
            let size = image.size(0);
            i32::from(size.width) as u64 * i32::from(size.height) as u64
        };
        let mut cached: u64 = self.images.values().map(|image| pixels(image)).sum();
        while cached > CACHE
            && let Some(farthest) = self
                .images
                .keys()
                .copied()
                .max_by_key(|other| other.abs_diff(page))
            && farthest.abs_diff(page) > NEAR
            && let Some(image) = self.images.remove(&farthest)
        {
            cached -= pixels(&image);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_scrolled_away() {
        let mut rasters = Rasters::default();
        let mut drawn = 0;
        // 16 megapixels each, so four fill the cache.
        let mut show = |rasters: &mut Rasters, page: usize| {
            rasters.page(page, 1, 2.0, || {
                drawn += 1;
                Some(RgbaImage::new(4096, 4096))
            });
        };
        for page in 0..10 {
            show(&mut rasters, page);
        }
        let mut kept: Vec<_> = rasters.images.keys().copied().collect();
        kept.sort();
        assert_eq!(kept, [6, 7, 8, 9]);
        show(&mut rasters, 9);
        show(&mut rasters, 0);
        assert!(rasters.images.contains_key(&0));
        assert_eq!(drawn, 11);
    }
}
