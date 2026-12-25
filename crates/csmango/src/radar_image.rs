use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Image, ImageFormat, RenderImage, Task};
use image::{Frame, RgbaImage, imageops};

/// Radar images are 1024 pixels square, and so is this stand-in.
const SIDE: u32 = 1024;
/// A map tile is 34 to 72 points wide and shows its radar at one and a
/// half times that, so 256 pixels cover the largest on a display scaled
/// to 200%.
const SMALL_SIDE: u32 = 256;
const CELL: u32 = 128;
const FILE_HEADER_BYTES: u32 = 14;
const INFO_HEADER_BYTES: u32 = 40;
const BYTES_PER_PIXEL: u32 = 3;

const WALL: [u8; 3] = [0x21, 0x26, 0x2a];
const FLOOR: [u8; 3] = [0x3c, 0x44, 0x4a];
const LINE: [u8; 3] = [0x2d, 0x33, 0x38];

pub(crate) fn placeholder_radar(cx: &App) -> Option<Arc<RenderImage>> {
    let image = Image::from_bytes(ImageFormat::Bmp, placeholder_bmp());
    image.to_image_data(cx.svg_renderer()).ok()
}

/// Decodes a PNG on a background thread and hands it to `show`. A
/// 1024-pixel radar takes 10-15 ms to decode: done on the window thread,
/// that is several missed frames at a high refresh rate.
pub(crate) fn decode_png_then<T: 'static>(
    png: Vec<u8>,
    cx: &mut Context<T>,
    show: impl FnOnce(&mut T, Arc<RenderImage>, &mut Context<T>) + 'static,
) {
    decode_pngs_then(vec![((), png)], cx, |panel, mut images, cx| {
        if let Some(((), image)) = images.pop() {
            show(panel, image, cx);
        }
    });
}

/// `decode_png_then` for several PNGs, each with what it is the image of.
/// Those that do not decode are left out.
pub(crate) fn decode_pngs_then<T: 'static, K: Send + 'static>(
    pngs: Vec<(K, Vec<u8>)>,
    cx: &mut Context<T>,
    show: impl FnOnce(&mut T, Vec<(K, Arc<RenderImage>)>, &mut Context<T>) + 'static,
) {
    let svg_renderer = cx.svg_renderer();
    let decoded = cx.background_spawn(async move {
        pngs.into_iter()
            .filter_map(|(of, png)| {
                let image = Image::from_bytes(ImageFormat::Png, png);
                Some((of, image.to_image_data(svg_renderer.clone()).ok()?))
            })
            .collect::<Vec<_>>()
    });
    show_once_decoded(decoded, cx, show);
}

/// `decode_pngs_then` for radars that are only ever drawn as small tiles:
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

fn placeholder_bmp() -> Vec<u8> {
    let pixel_bytes = SIDE * SIDE * BYTES_PER_PIXEL;
    let pixels_start = FILE_HEADER_BYTES + INFO_HEADER_BYTES;
    let mut bmp = Vec::with_capacity((pixels_start + pixel_bytes) as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&(pixels_start + pixel_bytes).to_le_bytes());
    bmp.extend_from_slice(&0_u32.to_le_bytes());
    bmp.extend_from_slice(&pixels_start.to_le_bytes());
    bmp.extend_from_slice(&INFO_HEADER_BYTES.to_le_bytes());
    bmp.extend_from_slice(&SIDE.to_le_bytes());
    bmp.extend_from_slice(&SIDE.to_le_bytes());
    bmp.extend_from_slice(&1_u16.to_le_bytes());
    bmp.extend_from_slice(&24_u16.to_le_bytes());
    bmp.extend_from_slice(&0_u32.to_le_bytes());
    bmp.extend_from_slice(&pixel_bytes.to_le_bytes());
    bmp.extend_from_slice(&[0; 16]);
    for y in 0..SIDE {
        for x in 0..SIDE {
            bmp.extend_from_slice(&pixel(x, y));
        }
    }
    bmp
}

fn pixel(x: u32, y: u32) -> [u8; 3] {
    let on_grid_line = x % CELL < 2 || y % CELL < 2;
    if on_grid_line {
        return LINE;
    }
    let is_floor = (x / CELL * 3 + y / CELL * 5) % 7 < 4;
    if is_floor { FLOOR } else { WALL }
}
