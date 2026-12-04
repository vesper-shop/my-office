//! Engine rasters (premultiplied RGBA) as GPUI images (premultiplied BGRA).

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};

pub fn render_image(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new([Frame::new(image)]))
}
