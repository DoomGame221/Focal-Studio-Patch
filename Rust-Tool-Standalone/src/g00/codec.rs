//! Pure Rust RealLive `.g00` image decoder, encoder, and PNG bridge.
//!
//! Ported from `rldev-source-code/vaconv/pkg/g00/g00.go`:
//! - Format 0: 24-bit BGR bitmap (opaque alpha = 255)
//! - Format 1: 8-bit paletted bitmap + RGBA palette
//! - Format 2: Multi-region composite 32-bit BGRA bitmap with sub-parts & origins

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, BufWriter};
use std::path::Path;

use super::lzss::{compress_g00_0, compress_g00_1, compress_g00_1_raw, decompress_g00_0, decompress_g00_1};

/// Error returned by G00 / PNG / metadata operations.
#[derive(Debug)]
pub enum G00Error {
    Io(io::Error),
    PngDecode(png::DecodingError),
    PngEncode(png::EncodingError),
    Format(String),
}

impl std::fmt::Display for G00Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            G00Error::Io(e) => write!(f, "G00 I/O error: {e}"),
            G00Error::PngDecode(e) => write!(f, "PNG decode error: {e}"),
            G00Error::PngEncode(e) => write!(f, "PNG encode error: {e}"),
            G00Error::Format(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for G00Error {}

impl From<io::Error> for G00Error {
    fn from(e: io::Error) -> Self {
        G00Error::Io(e)
    }
}

impl From<png::DecodingError> for G00Error {
    fn from(e: png::DecodingError) -> Self {
        G00Error::PngDecode(e)
    }
}

impl From<png::EncodingError> for G00Error {
    fn from(e: png::EncodingError) -> Self {
        G00Error::PngEncode(e)
    }
}

/// Format 2 sub-part inside a region.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct G00Part {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub trans: i32,
}

/// Format 2 composite region descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct G00Region {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub parts: Vec<G00Part>,
}

impl G00Region {
    pub fn full_image(width: u32, height: u32) -> Self {
        Self {
            x1: 0,
            y1: 0,
            x2: width.saturating_sub(1) as i32,
            y2: height.saturating_sub(1) as i32,
            origin_x: 0,
            origin_y: 0,
            parts: Vec::new(),
        }
    }

    pub fn width(&self) -> i32 {
        self.x2 - self.x1 + 1
    }

    pub fn height(&self) -> i32 {
        self.y2 - self.y1 + 1
    }
}

/// Decoded RealLive G00 bitmap image in straight RGBA8 (`[R, G, B, A]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct G00Image {
    pub width: u32,
    pub height: u32,
    pub format: u8,
    pub rgba: Vec<u8>,
    pub regions: Vec<G00Region>,
}

#[inline]
fn le_i16(b: &[u8]) -> i32 {
    i16::from_le_bytes([b[0], b[1]]) as i32
}

#[inline]
fn le_u16(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

#[inline]
fn le_i32(b: &[u8]) -> i32 {
    i32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

#[inline]
fn le_u32(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

/// Reads and decodes a `.g00` file from disk.
pub fn read_g00_file<P: AsRef<Path>>(path: P) -> Result<G00Image, G00Error> {
    let data = std::fs::read(path)?;
    decode_g00(&data)
}

/// Encodes and writes a `.g00` file to disk.
pub fn write_g00_file<P: AsRef<Path>>(
    path: P,
    img: &G00Image,
    compress_fmt2: bool,
) -> Result<(), G00Error> {
    let encoded = encode_g00(img, compress_fmt2)?;
    if let Some(parent) = path.as_ref().parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, encoded)?;
    Ok(())
}

/// Decodes a raw `.g00` byte slice into `G00Image`.
pub fn decode_g00(data: &[u8]) -> Result<G00Image, G00Error> {
    if data.len() < 9 {
        return Err(G00Error::Format("g00: input too short (< 9 bytes)".into()));
    }
    let format = data[0];
    let width = le_u16(&data[1..3]) as u32;
    let height = le_u16(&data[3..5]) as u32;

    match format {
        0 => decode_format0(data, width, height),
        1 => decode_format1(data, width, height),
        2 => decode_format2(data, width, height),
        _ => Err(G00Error::Format(format!("g00: unknown format {format}"))),
    }
}

fn decode_format0(data: &[u8], width: u32, height: u32) -> Result<G00Image, G00Error> {
    if data.len() < 13 {
        return Err(G00Error::Format("g00/0: truncated header".into()));
    }
    let comp_size = le_u32(&data[5..9]) as usize;
    let _uncomp_size = le_u32(&data[9..13]) as usize;
    if comp_size < 8 || 5 + comp_size > data.len() {
        return Err(G00Error::Format(
            "g00/0: compressed data exceeds file size".into(),
        ));
    }

    let w = width as usize;
    let h = height as usize;
    let expected_bgr = w * h * 3;
    let compressed = &data[13..5 + comp_size];
    let bgr = decompress_g00_0(compressed, expected_bgr);

    let mut rgba = vec![0u8; w * h * 4];
    for i in 0..(w * h) {
        let src = i * 3;
        let dst = i * 4;
        if src + 2 < bgr.len() {
            rgba[dst] = bgr[src + 2];
            rgba[dst + 1] = bgr[src + 1];
            rgba[dst + 2] = bgr[src];
            rgba[dst + 3] = 255;
        }
    }

    Ok(G00Image {
        width,
        height,
        format: 0,
        rgba,
        regions: Vec::new(),
    })
}

fn decode_format1(data: &[u8], width: u32, height: u32) -> Result<G00Image, G00Error> {
    if data.len() < 13 {
        return Err(G00Error::Format("g00/1: truncated header".into()));
    }
    let comp_size = le_u32(&data[5..9]) as usize;
    let uncomp_size = le_u32(&data[9..13]) as usize;
    if comp_size < 8 || 5 + comp_size > data.len() {
        return Err(G00Error::Format("g00/1: data truncated".into()));
    }

    let compressed = &data[13..5 + comp_size];
    let decompressed = decompress_g00_1(compressed, uncomp_size);
    if decompressed.len() < 2 {
        return Err(G00Error::Format(
            "g00/1: decompressed data too short".into(),
        ));
    }

    let pal_len = (le_u16(&decompressed[0..2]) as usize).min(256);
    let w = width as usize;
    let h = height as usize;
    let pixel_off = 2 + pal_len * 4;
    if decompressed.len() < pixel_off + w * h {
        return Err(G00Error::Format(
            "g00/1: decompressed data truncated".into(),
        ));
    }

    let mut palette = Vec::with_capacity(pal_len);
    for i in 0..pal_len {
        let off = 2 + i * 4;
        palette.push([
            decompressed[off],
            decompressed[off + 1],
            decompressed[off + 2],
            decompressed[off + 3],
        ]);
    }

    let mut rgba = vec![0u8; w * h * 4];
    for i in 0..(w * h) {
        let idx = decompressed[pixel_off + i] as usize;
        if idx < palette.len() {
            let dst = i * 4;
            rgba[dst..dst + 4].copy_from_slice(&palette[idx]);
        }
    }

    Ok(G00Image {
        width,
        height,
        format: 1,
        rgba,
        regions: Vec::new(),
    })
}

fn decode_format2(data: &[u8], width: u32, height: u32) -> Result<G00Image, G00Error> {
    let region_count = le_u32(&data[5..9]) as usize;
    let mut off = 9usize;
    let mut regions = Vec::with_capacity(region_count);

    for _ in 0..region_count {
        if off + 24 > data.len() {
            return Err(G00Error::Format("g00/2: region data truncated".into()));
        }
        regions.push(G00Region {
            x1: le_i32(&data[off..]),
            y1: le_i32(&data[off + 4..]),
            x2: le_i32(&data[off + 8..]),
            y2: le_i32(&data[off + 12..]),
            origin_x: le_i32(&data[off + 16..]),
            origin_y: le_i32(&data[off + 20..]),
            parts: Vec::new(),
        });
        off += 24;
    }

    if off + 8 > data.len() {
        return Err(G00Error::Format(
            "g00/2: missing compressed header".into(),
        ));
    }
    let comp_size = le_u32(&data[off..]) as usize;
    let uncomp_size = le_u32(&data[off + 4..]) as usize;
    off += 8;

    if comp_size < 8 || off + (comp_size - 8) > data.len() {
        return Err(G00Error::Format("g00/2: compressed data truncated".into()));
    }
    let compressed = &data[off..off + (comp_size - 8)];
    let decompressed = decompress_g00_1(compressed, uncomp_size);
    if decompressed.len() < uncomp_size || decompressed.len() < 4 {
        return Err(G00Error::Format(
            "g00/2: decompressed data truncated".into(),
        ));
    }

    let block_count = le_u32(&decompressed[0..4]) as usize;
    let mut bidx_off = 4usize;
    let mut blocks = Vec::with_capacity(block_count);
    for _ in 0..block_count {
        if bidx_off + 8 > decompressed.len() {
            return Err(G00Error::Format("g00/2: block index truncated".into()));
        }
        blocks.push((
            le_i32(&decompressed[bidx_off..]),
            le_i32(&decompressed[bidx_off + 4..]),
        ));
        bidx_off += 8;
    }

    let w = width as usize;
    let h = height as usize;
    let mut rgba = vec![0u8; w * h * 4];

    for (i, &(blk_off, blk_len)) in blocks.iter().enumerate() {
        if blk_len <= 0 || blk_off < 0 || (blk_off as usize) >= decompressed.len() {
            continue;
        }
        let start = blk_off as usize;
        let len = blk_len as usize;
        if start + len > decompressed.len() {
            return Err(G00Error::Format(format!(
                "g00/2: block {i} exceeds decompressed data"
            )));
        }

        let bd = &decompressed[start..start + len];
        if bd.len() < 0x74 {
            continue;
        }
        let blk_type = le_u16(&bd[0..2]);
        if blk_type != 1 {
            return Err(G00Error::Format(format!(
                "g00/2: unsupported block type {blk_type}"
            )));
        }
        let part_count = le_u16(&bd[2..4]) as usize;
        let (rx1, ry1) = if i < regions.len() {
            (regions[i].x1, regions[i].y1)
        } else {
            (0, 0)
        };

        let mut part_off = 0x74usize;
        for _ in 0..part_count {
            if part_off + 0x5C > bd.len() {
                return Err(G00Error::Format("g00/2: part header truncated".into()));
            }
            let px = le_i16(&bd[part_off..]);
            let py = le_i16(&bd[part_off + 2..]);
            let trans = le_i16(&bd[part_off + 4..]);
            let pw = le_u16(&bd[part_off + 6..]) as usize;
            let ph = le_u16(&bd[part_off + 8..]) as usize;
            part_off += 0x5C;

            let pixel_bytes = pw * ph * 4;
            if part_off + pixel_bytes > bd.len() {
                return Err(G00Error::Format("g00/2: part pixels truncated".into()));
            }
            if i < regions.len() {
                regions[i].parts.push(G00Part {
                    x: px,
                    y: py,
                    width: pw as u32,
                    height: ph as u32,
                    trans,
                });
            }

            for y in 0..ph {
                let dy = ry1 + py + (y as i32);
                if dy < 0 || dy >= height as i32 {
                    continue;
                }
                for x in 0..pw {
                    let dx = rx1 + px + (x as i32);
                    if dx < 0 || dx >= width as i32 {
                        continue;
                    }
                    let src = part_off + (y * pw + x) * 4;
                    let dst = ((dy as usize) * w + (dx as usize)) * 4;
                    rgba[dst] = bd[src + 2];
                    rgba[dst + 1] = bd[src + 1];
                    rgba[dst + 2] = bd[src];
                    rgba[dst + 3] = bd[src + 3];
                }
            }

            part_off += pixel_bytes;
        }
    }

    Ok(G00Image {
        width,
        height,
        format: 2,
        rgba,
        regions,
    })
}

/// Encodes a `G00Image` into raw `.g00` bytes.
pub fn encode_g00(img: &G00Image, compress_fmt2: bool) -> Result<Vec<u8>, G00Error> {
    let expected = (img.width as usize) * (img.height as usize) * 4;
    if img.rgba.len() != expected {
        return Err(G00Error::Format(format!(
            "g00: expected {} RGBA bytes, got {}",
            expected,
            img.rgba.len()
        )));
    }
    match img.format {
        0 => encode_format0(img),
        1 => encode_format1(img),
        2 => encode_format2(img, compress_fmt2),
        other => Err(G00Error::Format(format!("g00: unknown format {other}"))),
    }
}

fn encode_format0(img: &G00Image) -> Result<Vec<u8>, G00Error> {
    let npixels = (img.width as usize) * (img.height as usize);
    let mut bgr = vec![0u8; npixels * 3];
    for i in 0..npixels {
        let src = i * 4;
        let dst = i * 3;
        bgr[dst] = img.rgba[src + 2];
        bgr[dst + 1] = img.rgba[src + 1];
        bgr[dst + 2] = img.rgba[src];
    }

    let compressed = compress_g00_0(&bgr);
    let mut out = Vec::with_capacity(13 + compressed.len());
    out.push(0);
    out.extend_from_slice(&(img.width as u16).to_le_bytes());
    out.extend_from_slice(&(img.height as u16).to_le_bytes());
    out.extend_from_slice(&((compressed.len() + 8) as u32).to_le_bytes());
    out.extend_from_slice(&((npixels * 4) as u32).to_le_bytes());
    out.extend_from_slice(&compressed);
    Ok(out)
}

fn encode_format1(img: &G00Image) -> Result<Vec<u8>, G00Error> {
    let npixels = (img.width as usize) * (img.height as usize);
    let mut palette_map: HashMap<[u8; 4], u8> = HashMap::with_capacity(256);
    let mut palette: Vec<[u8; 4]> = Vec::with_capacity(256);
    let mut indices = vec![0u8; npixels];

    for (i, chunk) in img.rgba.chunks_exact(4).enumerate() {
        let px = [chunk[0], chunk[1], chunk[2], chunk[3]];
        let idx = if let Some(&found) = palette_map.get(&px) {
            found
        } else {
            if palette.len() >= 256 {
                return Err(G00Error::Format(
                    "g00/1: image has more than 256 unique colours".into(),
                ));
            }
            let new_idx = palette.len() as u8;
            palette.push(px);
            palette_map.insert(px, new_idx);
            new_idx
        };
        indices[i] = idx;
    }

    let mut uncompressed = Vec::with_capacity(2 + palette.len() * 4 + indices.len());
    uncompressed.extend_from_slice(&(palette.len() as u16).to_le_bytes());
    for px in &palette {
        uncompressed.extend_from_slice(px);
    }
    uncompressed.extend_from_slice(&indices);

    let compressed = compress_g00_1(&uncompressed);
    let mut out = Vec::with_capacity(13 + compressed.len());
    out.push(1);
    out.extend_from_slice(&(img.width as u16).to_le_bytes());
    out.extend_from_slice(&(img.height as u16).to_le_bytes());
    out.extend_from_slice(&((compressed.len() + 8) as u32).to_le_bytes());
    out.extend_from_slice(&(uncompressed.len() as u32).to_le_bytes());
    out.extend_from_slice(&compressed);
    Ok(out)
}

fn encode_format2(img: &G00Image, compress_lzss: bool) -> Result<Vec<u8>, G00Error> {
    let owned_default;
    let regions: &[G00Region] = if img.regions.is_empty() {
        owned_default = [G00Region::full_image(img.width, img.height)];
        &owned_default
    } else {
        &img.regions
    };

    let data_header_len = 4 + regions.len() * 8;
    let mut data = vec![0u8; data_header_len];
    data[0..4].copy_from_slice(&(regions.len() as u32).to_le_bytes());

    for (i, r) in regions.iter().enumerate() {
        let rw = r.width();
        let rh = r.height();
        let offset = data.len();
        if rw > 0 && rh > 0 {
            let block = encode_format2_block(img, r, rw as u32, rh as u32)?;
            data.extend_from_slice(&block);
        }
        let length = data.len() - offset;
        data[4 + i * 8..8 + i * 8].copy_from_slice(&(offset as u32).to_le_bytes());
        data[8 + i * 8..12 + i * 8].copy_from_slice(&(length as u32).to_le_bytes());
    }

    let compressed = if compress_lzss {
        compress_g00_1(&data)
    } else {
        compress_g00_1_raw(&data)
    };

    let header_len = 9 + regions.len() * 24;
    let mut out = Vec::with_capacity(header_len + 8 + compressed.len());
    out.push(2);
    out.extend_from_slice(&(img.width as u16).to_le_bytes());
    out.extend_from_slice(&(img.height as u16).to_le_bytes());
    out.extend_from_slice(&(regions.len() as u32).to_le_bytes());

    for r in regions {
        out.extend_from_slice(&r.x1.to_le_bytes());
        out.extend_from_slice(&r.y1.to_le_bytes());
        out.extend_from_slice(&r.x2.to_le_bytes());
        out.extend_from_slice(&r.y2.to_le_bytes());
        out.extend_from_slice(&r.origin_x.to_le_bytes());
        out.extend_from_slice(&r.origin_y.to_le_bytes());
    }

    out.extend_from_slice(&((compressed.len() + 8) as u32).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&compressed);
    Ok(out)
}

fn encode_format2_block(
    img: &G00Image,
    r: &G00Region,
    w: u32,
    h: u32,
) -> Result<Vec<u8>, G00Error> {
    if w > 0xFFFF || h > 0xFFFF {
        return Err(G00Error::Format(format!(
            "g00/2: region too large: {w}x{h}"
        )));
    }
    let pw = w as usize;
    let ph = h as usize;
    let block_len = 0x74 + 0x5C + pw * ph * 4;
    let mut block = vec![0u8; block_len];

    block[0x00..0x02].copy_from_slice(&1u16.to_le_bytes());
    block[0x02..0x04].copy_from_slice(&1u16.to_le_bytes());
    block[0x0C..0x10].copy_from_slice(&w.to_le_bytes());
    block[0x10..0x14].copy_from_slice(&h.to_le_bytes());
    block[0x14..0x18].copy_from_slice(&r.origin_x.to_le_bytes());
    block[0x18..0x1C].copy_from_slice(&r.origin_y.to_le_bytes());
    block[0x1C..0x20].copy_from_slice(&w.to_le_bytes());
    block[0x20..0x24].copy_from_slice(&h.to_le_bytes());

    let part_off = 0x74;
    block[part_off + 0x04..part_off + 0x06].copy_from_slice(&1u16.to_le_bytes());
    block[part_off + 0x06..part_off + 0x08].copy_from_slice(&(w as u16).to_le_bytes());
    block[part_off + 0x08..part_off + 0x0A].copy_from_slice(&(h as u16).to_le_bytes());

    let pixel_off = 0x74 + 0x5C;
    let img_w = img.width as usize;
    for y in 0..ph {
        let sy = r.y1 + (y as i32);
        if sy < 0 || sy >= img.height as i32 {
            continue;
        }
        for x in 0..pw {
            let sx = r.x1 + (x as i32);
            if sx < 0 || sx >= img.width as i32 {
                continue;
            }
            let src = ((sy as usize) * img_w + (sx as usize)) * 4;
            let dst = pixel_off + (y * pw + x) * 4;
            block[dst] = img.rgba[src + 2];
            block[dst + 1] = img.rgba[src + 1];
            block[dst + 2] = img.rgba[src];
            block[dst + 3] = img.rgba[src + 3];
        }
    }

    Ok(block)
}

/// Encodes a `G00Image` into an 8-bit RGBA PNG file.
pub fn write_png_file<P: AsRef<Path>>(path: P, img: &G00Image) -> Result<(), G00Error> {
    if let Some(parent) = path.as_ref().parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let file = File::create(path)?;
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, img.width, img.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&img.rgba)?;
    Ok(())
}

/// Reads a PNG file (RGB, RGBA, Grayscale, GrayscaleAlpha, or Indexed) and converts it into RGBA8 `G00Image` (default Format 0).
pub fn read_png_file<P: AsRef<Path>>(path: P) -> Result<G00Image, G00Error> {
    let file = File::open(path)?;
    let mut decoder = png::Decoder::new(BufReader::new(file));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;
    let data = &buf[..info.buffer_size()];

    let width = info.width;
    let height = info.height;
    let npixels = (width as usize) * (height as usize);
    let rgba = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => {
            let mut out = vec![0u8; npixels * 4];
            for (i, ch) in data.chunks_exact(3).enumerate() {
                let d = i * 4;
                out[d] = ch[0];
                out[d + 1] = ch[1];
                out[d + 2] = ch[2];
                out[d + 3] = 255;
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = vec![0u8; npixels * 4];
            for (i, ch) in data.chunks_exact(2).enumerate() {
                let d = i * 4;
                out[d] = ch[0];
                out[d + 1] = ch[0];
                out[d + 2] = ch[0];
                out[d + 3] = ch[1];
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = vec![0u8; npixels * 4];
            for (i, &g) in data.iter().enumerate() {
                let d = i * 4;
                out[d] = g;
                out[d + 1] = g;
                out[d + 2] = g;
                out[d + 3] = 255;
            }
            out
        }
        other => {
            return Err(G00Error::Format(format!(
                "png: unsupported expanded color type {other:?}"
            )));
        }
    };

    Ok(G00Image {
        width,
        height,
        format: 0,
        rgba,
        regions: Vec::new(),
    })
}
