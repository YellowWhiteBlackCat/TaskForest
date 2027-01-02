//! Safe pure-Rust RGB bitmap and PNG encoder, plus chart rasterization.
//!
//! PNG output uses only stored (uncompressed) DEFLATE blocks inside a zlib
//! stream with Adler-32, standard CRC-32 per chunk, and the canonical
//! signature/IHDR/IDAT/IEND structure. No unsafe code, no external crate and no
//! external tool is involved. Bitmap dimensions are bounded, drawing
//! primitives clip to the canvas, and output is byte-deterministic.

use super::chart::{
    ChartColor, ChartOp, ChartScene, ChartSpec, MAX_CHART_DIMENSION, MAX_CHART_PIXELS,
    build_chart_scene,
};
use super::error::StructuredExportError;
use super::schema::{
    CHART_PNG_SCHEMA_ID, MAX_EXPORT_OUTPUT_BYTES, STRUCTURED_EXPORT_SCHEMA_VERSION,
};

/// Canonical 8-byte PNG signature.
pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

const ZLIB_HEADER: [u8; 2] = [0x78, 0x01];
const STORED_BLOCK_MAX: usize = 65_535;
const PLOT_BACKGROUND: ChartColor = ChartColor::new(248, 250, 252);
const FRAME_COLOR: ChartColor = ChartColor::new(148, 163, 184);
const GRID_COLOR: ChartColor = ChartColor::new(226, 232, 240);

/// A bounded RGB8 pixel buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbBitmap {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl RgbBitmap {
    /// Allocate an RGB8 bitmap filled with one color.
    pub fn new(width: u32, height: u32, fill: ChartColor) -> Result<Self, StructuredExportError> {
        validate_bitmap_dimensions(width, height)?;
        let width_usize = usize::try_from(width)
            .map_err(|_| StructuredExportError::InvalidBitmapDimensions { width, height })?;
        let height_usize = usize::try_from(height)
            .map_err(|_| StructuredExportError::InvalidBitmapDimensions { width, height })?;
        let pixel_count = width_usize
            .checked_mul(height_usize)
            .ok_or(StructuredExportError::InvalidBitmapDimensions { width, height })?;
        let byte_count = pixel_count
            .checked_mul(3)
            .ok_or(StructuredExportError::InvalidBitmapDimensions { width, height })?;
        let mut pixels = vec![0u8; byte_count];
        for pixel in pixels.as_chunks_mut::<3>().0 {
            *pixel = [fill.r, fill.g, fill.b];
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Raw RGB8 pixel data, row-major, three bytes per pixel.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Set one pixel; out-of-bounds coordinates are ignored.
    pub fn set_pixel(&mut self, x: i32, y: i32, color: ChartColor) {
        let width = i32::try_from(self.width).unwrap_or(i32::MAX);
        let height = i32::try_from(self.height).unwrap_or(i32::MAX);
        if x < 0 || y < 0 || x >= width || y >= height {
            return;
        }
        let Ok(column) = usize::try_from(x) else {
            return;
        };
        let Ok(row) = usize::try_from(y) else {
            return;
        };
        let width_usize = usize::try_from(self.width).unwrap_or(0);
        let Some(index) = row
            .checked_mul(width_usize)
            .and_then(|base| base.checked_add(column))
            .and_then(|pixel| pixel.checked_mul(3))
        else {
            return;
        };
        if let Some(slice) = self.pixels.get_mut(index..index.saturating_add(3))
            && slice.len() == 3
        {
            slice[0] = color.r;
            slice[1] = color.g;
            slice[2] = color.b;
        }
    }

    /// Fill an axis-aligned rectangle; the rectangle is clipped to the canvas.
    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32, color: ChartColor) {
        let canvas_width = i32::try_from(self.width).unwrap_or(i32::MAX);
        let canvas_height = i32::try_from(self.height).unwrap_or(i32::MAX);
        let Some((x0, x1)) = clip_span(x, width, canvas_width) else {
            return;
        };
        let Some((y0, y1)) = clip_span(y, height, canvas_height) else {
            return;
        };
        for py in y0..y1 {
            for px in x0..x1 {
                self.set_pixel(px, py, color);
            }
        }
    }

    /// Draw a bounded Bresenham line segment. Endpoints must be inside the
    /// canvas; out-of-canvas endpoints are ignored rather than producing
    /// unbounded work.
    pub fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, color: ChartColor) {
        let width = i32::try_from(self.width).unwrap_or(i32::MAX);
        let height = i32::try_from(self.height).unwrap_or(i32::MAX);
        let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < width && y < height;
        if !inside(x1, y1) || !inside(x2, y2) {
            return;
        }
        let dx = (x2 - x1).abs();
        let dy = (y2 - y1).abs();
        let sx = if x1 < x2 { 1 } else { -1 };
        let sy = if y1 < y2 { 1 } else { -1 };
        let steps = dx.max(dy);
        let mut x = x1;
        let mut y = y1;
        let mut err = dx - dy;
        for _ in 0..=steps {
            self.set_pixel(x, y, color);
            if x == x2 && y == y2 {
                break;
            }
            let e2 = err.saturating_mul(2);
            if e2 > -dy {
                err = err.saturating_sub(dy);
                x = x.saturating_add(sx);
            }
            if e2 < dx {
                err = err.saturating_add(dx);
                y = y.saturating_add(sy);
            }
        }
    }

    /// Draw a small 5x5 square marker for isolated chart points.
    pub fn draw_point(&mut self, x: i32, y: i32, color: ChartColor) {
        self.fill_rect(x.saturating_sub(2), y.saturating_sub(2), 5, 5, color);
    }

    /// Encode this bitmap as a minimal RGB8 PNG.
    pub fn encode_png(&self) -> Result<Vec<u8>, StructuredExportError> {
        encode_png_with_text(self, &[])
    }
}

/// Encode one bounded RGB8 bitmap as PNG bytes.
pub fn encode_png(bitmap: &RgbBitmap) -> Result<Vec<u8>, StructuredExportError> {
    bitmap.encode_png()
}

/// Render one chart as a deterministic RGB8 PNG.
///
/// Text labels are intentionally owned by the SVG renderer in this slice; the
/// PNG carries the exact chart geometry, colors and schema `tEXt` metadata.
pub fn encode_chart_png(spec: &ChartSpec) -> Result<Vec<u8>, StructuredExportError> {
    let scene = build_chart_scene(spec)?;
    let mut bitmap = RgbBitmap::new(scene.width, scene.height, ChartColor::WHITE)?;
    draw_scene(&mut bitmap, &scene);
    let schema_version = STRUCTURED_EXPORT_SCHEMA_VERSION.to_string();
    encode_png_with_text(
        &bitmap,
        &[
            ("TaskForest-Schema", CHART_PNG_SCHEMA_ID),
            ("TaskForest-Schema-Version", schema_version.as_str()),
        ],
    )
}

/// Standard IEEE CRC-32 used by PNG chunks.
#[must_use]
pub fn crc32_png(bytes: &[u8]) -> u32 {
    !crc32_update(0xFFFF_FFFF, bytes)
}

fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    crc
}

fn adler32(bytes: &[u8]) -> u32 {
    const MODULUS: u32 = 65_521;
    let mut a = 1u32;
    let mut b = 0u32;
    for chunk in bytes.chunks(4096) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= MODULUS;
        b %= MODULUS;
    }
    (b << 16) | a
}

fn validate_bitmap_dimensions(width: u32, height: u32) -> Result<(), StructuredExportError> {
    if width == 0
        || height == 0
        || width > MAX_CHART_DIMENSION
        || height > MAX_CHART_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_CHART_PIXELS
    {
        return Err(StructuredExportError::InvalidBitmapDimensions { width, height });
    }
    Ok(())
}

fn clip_span(start: i32, length: i32, limit: i32) -> Option<(i32, i32)> {
    if length <= 0 || limit <= 0 {
        return None;
    }
    let end = start.saturating_add(length);
    let low = start.max(0);
    let high = end.min(limit);
    (low < high).then_some((low, high))
}

fn encode_png_with_text(
    bitmap: &RgbBitmap,
    texts: &[(&str, &str)],
) -> Result<Vec<u8>, StructuredExportError> {
    let width = usize::try_from(bitmap.width).map_err(|_| {
        StructuredExportError::InvalidBitmapDimensions {
            width: bitmap.width,
            height: bitmap.height,
        }
    })?;
    let height = usize::try_from(bitmap.height).map_err(|_| {
        StructuredExportError::InvalidBitmapDimensions {
            width: bitmap.width,
            height: bitmap.height,
        }
    })?;
    let row_bytes = width
        .checked_mul(3)
        .ok_or(StructuredExportError::InvalidBitmapDimensions {
            width: bitmap.width,
            height: bitmap.height,
        })?;
    let stride =
        row_bytes
            .checked_add(1)
            .ok_or(StructuredExportError::InvalidBitmapDimensions {
                width: bitmap.width,
                height: bitmap.height,
            })?;
    let raw_len =
        height
            .checked_mul(stride)
            .ok_or(StructuredExportError::InvalidBitmapDimensions {
                width: bitmap.width,
                height: bitmap.height,
            })?;
    let mut raw = Vec::with_capacity(raw_len);
    for row in bitmap.pixels.chunks_exact(row_bytes) {
        raw.push(0);
        raw.extend_from_slice(row);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&PNG_SIGNATURE);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&bitmap.width.to_be_bytes());
    ihdr.extend_from_slice(&bitmap.height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    write_chunk(&mut out, b"IHDR", &ihdr)?;
    for (keyword, text) in texts {
        let mut data = Vec::with_capacity(keyword.len() + 1 + text.len());
        data.extend_from_slice(keyword.as_bytes());
        data.push(0);
        data.extend_from_slice(text.as_bytes());
        write_chunk(&mut out, b"tEXt", &data)?;
    }
    let idat = zlib_stored(&raw);
    write_chunk(&mut out, b"IDAT", &idat)?;
    write_chunk(&mut out, b"IEND", &[])?;
    if out.len() > MAX_EXPORT_OUTPUT_BYTES {
        return Err(StructuredExportError::OutputLimitExceeded {
            limit: MAX_EXPORT_OUTPUT_BYTES,
        });
    }
    Ok(out)
}

fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + raw.len() / STORED_BLOCK_MAX * 5 + 16);
    out.extend_from_slice(&ZLIB_HEADER);
    if raw.is_empty() {
        out.push(0x01);
        out.extend_from_slice(&[0x00, 0x00, 0xFF, 0xFF]);
    } else {
        let chunks: Vec<&[u8]> = raw.chunks(STORED_BLOCK_MAX).collect();
        for (index, chunk) in chunks.iter().enumerate() {
            let is_final = index + 1 == chunks.len();
            out.push(if is_final { 0x01 } else { 0x00 });
            let len = u16::try_from(chunk.len()).unwrap_or(u16::MAX);
            let nlen = !len;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&nlen.to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

fn write_chunk(
    out: &mut Vec<u8>,
    kind: &[u8; 4],
    data: &[u8],
) -> Result<(), StructuredExportError> {
    let length =
        u32::try_from(data.len()).map_err(|_| StructuredExportError::OutputLimitExceeded {
            limit: MAX_EXPORT_OUTPUT_BYTES,
        })?;
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = !crc32_update(crc32_update(0xFFFF_FFFF, kind), data);
    out.extend_from_slice(&crc.to_be_bytes());
    Ok(())
}

fn draw_scene(bitmap: &mut RgbBitmap, scene: &ChartScene) {
    bitmap.fill_rect(
        scene.plot_x,
        scene.plot_y,
        scene.plot_width,
        scene.plot_height,
        PLOT_BACKGROUND,
    );
    let left = scene.plot_x;
    let top = scene.plot_y;
    let right = scene.plot_x + scene.plot_width;
    let bottom = scene.plot_y + scene.plot_height;
    bitmap.draw_line(left, top, right, top, FRAME_COLOR);
    bitmap.draw_line(left, bottom, right, bottom, FRAME_COLOR);
    bitmap.draw_line(left, top, left, bottom, FRAME_COLOR);
    bitmap.draw_line(right, top, right, bottom, FRAME_COLOR);
    for step in 0..=4i32 {
        let y = top + (scene.plot_height * step) / 4;
        bitmap.draw_line(left + 1, y, right - 1, y, GRID_COLOR);
    }
    for op in &scene.ops {
        match *op {
            ChartOp::Segment {
                x1,
                y1,
                x2,
                y2,
                color,
            } => bitmap.draw_line(x1, y1, x2, y2, color),
            ChartOp::Bar {
                x,
                y,
                width,
                height,
                color,
            } => bitmap.fill_rect(x, y, width, height, color),
            ChartOp::Point { x, y, color } => bitmap.draw_point(x, y, color),
        }
    }
}
