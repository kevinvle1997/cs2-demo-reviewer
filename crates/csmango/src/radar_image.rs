use std::sync::Arc;

use gpui_kit::{AppContext as _, Context, Image, ImageFormat, RenderImage, Task};
use image::{Frame, Rgba, RgbaImage, imageops};

/// Radar images are 1024 pixels square, and so is this stand-in.
const SIDE: u32 = 1024;
/// A map tile is 34 to 72 points wide and shows its radar at one and a
/// half times that, so 256 pixels cover the largest on a display scaled
/// to 200%.
const SMALL_SIDE: u32 = 256;
const CELL: u32 = 128;

// The grey of a radar's walls, floors and grid lines, in red, green, blue.
const WALL: [u8; 3] = [0x2a, 0x26, 0x21];
const FLOOR: [u8; 3] = [0x4a, 0x44, 0x3c];
const LINE: [u8; 3] = [0x38, 0x33, 0x2d];

pub(crate) fn placeholder_radar() -> Arc<RenderImage> {
    // A RenderImage holds its pixels blue first.
    let pixels = RgbaImage::from_fn(SIDE, SIDE, |x, y| {
        let [red, green, blue] = pixel(x, y);
        Rgba([blue, green, red, u8::MAX])
    });
    Arc::new(RenderImage::new(vec![Frame::new(pixels)]))
}

/// Decodes a PNG on a background thread and hands it to `show`. A
/// 1024-pixel radar takes 10-15 ms to decode: done on the window thread,
/// that is several missed frames at a high refresh rate.
pub(crate) fn decode_png_then<T: 'static>(
    png: Vec<u8>,
    cx: &mut Context<T>,
    show: impl FnOnce(&mut T, Arc<RenderImage>, &mut Context<T>) + 'static,
) {
    let svg_renderer = cx.svg_renderer();
    let decoded = cx.background_spawn(async move {
        let image = Image::from_bytes(ImageFormat::Png, png);
        image.to_image_data(svg_renderer).ok()
    });
    cx.spawn(async move |panel, cx| {
        // The store hands over only a whole PNG, so this keeps the
        // stand-in only for a radar the download got wrong.
        let Some(image) = decoded.await else {
            return;
        };
        let _gone = panel.update(cx, |panel, cx| show(panel, image, cx));
    })
    .detach();
}

/// Decodes radars that are only ever drawn as small tiles, in the background:
/// each comes back as a small copy. A whole radar is 4 MB in memory and
/// 4 MB more on the graphics card in a texture of its own, for every map
/// in the list; a small copy is a sixteenth of that and shares a texture
/// with the others.
pub(crate) fn decode_small_then<T: 'static, K: Send + 'static>(
    pngs: Vec<(K, Vec<u8>)>,
    cx: &mut Context<T>,
    show: impl FnOnce(&mut T, Vec<(K, Arc<RenderImage>)>, &mut Context<T>) + 'static,
) {
    let svg_renderer = cx.svg_renderer();
    let decoded = cx.background_spawn(async move {
        pngs.into_iter()
            .filter_map(|(of, png)| {
                let image = Image::from_bytes(ImageFormat::Png, png);
                let whole = image.to_image_data(svg_renderer.clone()).ok()?;
                Some((of, small_copy(&whole)?))
            })
            .collect::<Vec<_>>()
    });
    show_once_decoded(decoded, cx, show);
}

fn show_once_decoded<T: 'static, K: 'static>(
    decoded: Task<Vec<(K, Arc<RenderImage>)>>,
    cx: &mut Context<T>,
    show: impl FnOnce(&mut T, Vec<(K, Arc<RenderImage>)>, &mut Context<T>) + 'static,
) {
    cx.spawn(async move |panel, cx| {
        let images = decoded.await;
        let _gone = panel.update(cx, |panel, cx| show(panel, images, cx));
    })
    .detach();
}

/// The image at `SMALL_SIDE` pixels wide, in the same pixel order.
fn small_copy(whole: &RenderImage) -> Option<Arc<RenderImage>> {
    let size = whole.size(0);
    let width = u32::try_from(size.width.0).ok()?;
    let height = u32::try_from(size.height.0).ok()?;
    let pixels = RgbaImage::from_raw(width, height, whole.as_bytes(0)?.to_vec())?;
    let small_height = (SMALL_SIDE * height).checked_div(width)?.max(1);
    let small = imageops::thumbnail(&pixels, SMALL_SIDE, small_height);
    Some(Arc::new(RenderImage::new(vec![Frame::new(small)])))
}

fn pixel(x: u32, y: u32) -> [u8; 3] {
    let on_grid_line = x % CELL < 2 || y % CELL < 2;
    if on_grid_line {
        return LINE;
    }
    let is_floor = (x / CELL * 3 + y / CELL * 5) % 7 < 4;
    if is_floor { FLOOR } else { WALL }
}
