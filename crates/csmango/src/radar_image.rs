use std::sync::Arc;

use gpui_kit::{App, Image, ImageFormat, RenderImage};

/// Radar images are 1024 pixels square, and so is this stand-in.
const SIDE: u32 = 1024;
const CELL: u32 = 128;
const FILE_HEADER_BYTES: u32 = 14;
const INFO_HEADER_BYTES: u32 = 40;
const BYTES_PER_PIXEL: u32 = 3;

const WALL: [u8; 3] = [0x21, 0x26, 0x2a];
const FLOOR: [u8; 3] = [0x3c, 0x44, 0x4a];
const LINE: [u8; 3] = [0x2d, 0x33, 0x38];

/// A stand-in for a map's radar image until slice 1 loads real ones. It is a
/// real texture of the real size, so the frame-time panel measures what a
/// replay frame will cost. `None` if GPUI cannot decode it; the scene then
/// draws a flat square.
pub(crate) fn placeholder_radar(cx: &App) -> Option<Arc<RenderImage>> {
    let image = Image::from_bytes(ImageFormat::Bmp, placeholder_bmp());
    image.to_image_data(cx.svg_renderer()).ok()
}

/// A 24-bit BMP is a fixed header and raw pixels, which GPUI already decodes,
/// so the app needs no image library of its own.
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

/// Blue, green, red. Blocks of floor between walls, with a grid over both.
fn pixel(x: u32, y: u32) -> [u8; 3] {
    let on_grid_line = x % CELL < 2 || y % CELL < 2;
    if on_grid_line {
        return LINE;
    }
    let is_floor = (x / CELL * 3 + y / CELL * 5) % 7 < 4;
    if is_floor { FLOOR } else { WALL }
}
