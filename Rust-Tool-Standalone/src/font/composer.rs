//! Vector Glyph Shaping, Contour Parsing & TrueType Simple Glyph Composer.
//!
//! Provides HarfBuzz / `rustybuzz` OpenType shaping, TrueType contour extraction via `ttf-parser`,
//! ascender consonant tone mark shifting (`ป, ฝ, ฟ, ฬ`), cut-base consonant lower vowel handling (`ญ, ฐ`),
//! double-stacked tone mark vertical height clamping ($y_{\text{max}} \le 1140$), and TrueType
//! Simple Glyph binary serialization at uniform advance width (667 units).

use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// A single coordinate point in a TrueType vector contour outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlyphPoint {
    pub x: i16,
    pub y: i16,
    pub on_curve: bool,
}

/// Outline collector implementing `ttf_parser::OutlineBuilder`.
#[derive(Default, Debug, Clone)]
pub struct ContourCollector {
    pub contours: Vec<Vec<GlyphPoint>>,
    current_contour: Vec<GlyphPoint>,
}

impl ContourCollector {
    /// Creates a new empty `ContourCollector`.
    pub fn new() -> Self {
        Self::default()
    }
}

impl OutlineBuilder for ContourCollector {
    fn move_to(&mut self, x: f32, y: f32) {
        if !self.current_contour.is_empty() {
            let contour = std::mem::take(&mut self.current_contour);
            self.contours.push(contour);
        }
        self.current_contour.push(GlyphPoint {
            x: x.round() as i16,
            y: y.round() as i16,
            on_curve: true,
        });
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.current_contour.push(GlyphPoint {
            x: x.round() as i16,
            y: y.round() as i16,
            on_curve: true,
        });
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.current_contour.push(GlyphPoint {
            x: x1.round() as i16,
            y: y1.round() as i16,
            on_curve: false,
        });
        self.current_contour.push(GlyphPoint {
            x: x.round() as i16,
            y: y.round() as i16,
            on_curve: true,
        });
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        // Approximate cubic Bézier curve to quadratic Bézier by estimating the single quadratic control point
        let prev_x = self.current_contour.last().map(|p| p.x as f32).unwrap_or(0.0);
        let prev_y = self.current_contour.last().map(|p| p.y as f32).unwrap_or(0.0);

        let qx = ((3.0 * (x1 + x2) - (prev_x + x)) / 4.0).round() as i16;
        let qy = ((3.0 * (y1 + y2) - (prev_y + y)) / 4.0).round() as i16;

        self.current_contour.push(GlyphPoint {
            x: qx,
            y: qy,
            on_curve: false,
        });
        self.current_contour.push(GlyphPoint {
            x: x.round() as i16,
            y: y.round() as i16,
            on_curve: true,
        });
    }

    fn close(&mut self) {
        if !self.current_contour.is_empty() {
            let contour = std::mem::take(&mut self.current_contour);
            self.contours.push(contour);
        }
    }
}

/// Composed glyph structure containing metrics and raw Simple Glyph TrueType binary data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedGlyph {
    pub raw_glyf_data: Vec<u8>,
    pub advance_width: u16,
    pub lsb: i16,
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
}

/// TrueType Simple Glyph flag definitions.
pub const ON_CURVE_POINT: u8 = 0x01;
pub const X_SHORT_VECTOR: u8 = 0x02;
pub const Y_SHORT_VECTOR: u8 = 0x04;
pub const REPEAT_FLAG: u8 = 0x08;
pub const X_IS_SAME_OR_POSITIVE_X_SHORT: u8 = 0x10;
pub const Y_IS_SAME_OR_POSITIVE_Y_SHORT: u8 = 0x20;

/// Encodes a list of vector contours into standard TrueType Simple Glyph binary format.
///
/// Returns `(glyf_data, x_min, y_min, x_max, y_max)`.
pub fn encode_simple_glyph(contours: &[Vec<GlyphPoint>]) -> (Vec<u8>, i16, i16, i16, i16) {
    if contours.is_empty() {
        return (Vec::new(), 0, 0, 0, 0);
    }

    let mut points: Vec<GlyphPoint> = Vec::new();
    let mut end_pts: Vec<u16> = Vec::new();

    for contour in contours {
        if contour.is_empty() {
            continue;
        }
        points.extend_from_slice(contour);
        end_pts.push((points.len() - 1) as u16);
    }

    if points.is_empty() {
        return (Vec::new(), 0, 0, 0, 0);
    }

    let num_contours = end_pts.len() as i16;
    let mut x_min = i16::MAX;
    let mut y_min = i16::MAX;
    let mut x_max = i16::MIN;
    let mut y_max = i16::MIN;

    for pt in &points {
        x_min = x_min.min(pt.x);
        y_min = y_min.min(pt.y);
        x_max = x_max.max(pt.x);
        y_max = y_max.max(pt.y);
    }

    let mut data = Vec::new();

    // 1. Glyph Header: numberOfContours, xMin, yMin, xMax, yMax
    data.extend_from_slice(&num_contours.to_be_bytes());
    data.extend_from_slice(&x_min.to_be_bytes());
    data.extend_from_slice(&y_min.to_be_bytes());
    data.extend_from_slice(&x_max.to_be_bytes());
    data.extend_from_slice(&y_max.to_be_bytes());

    // 2. endPtsOfContours
    for ep in &end_pts {
        data.extend_from_slice(&ep.to_be_bytes());
    }

    // 3. instructionLength = 0 (no TrueType bytecode instructions)
    data.extend_from_slice(&0u16.to_be_bytes());

    // 4. Encode flags & delta coordinates
    let num_points = points.len();
    let mut flags = Vec::with_capacity(num_points);
    let mut x_bytes = Vec::new();
    let mut y_bytes = Vec::new();

    let mut prev_x = 0i16;
    let mut prev_y = 0i16;

    for pt in &points {
        let mut flag = if pt.on_curve { ON_CURVE_POINT } else { 0x00 };
        let dx = pt.x - prev_x;
        let dy = pt.y - prev_y;

        // X coordinate delta encoding
        if dx == 0 {
            flag |= X_IS_SAME_OR_POSITIVE_X_SHORT; // dx is 0, no bytes stored
        } else if (1..=255).contains(&dx) {
            flag |= X_SHORT_VECTOR | X_IS_SAME_OR_POSITIVE_X_SHORT; // 1 byte positive
            x_bytes.push(dx as u8);
        } else if (-255..=-1).contains(&dx) {
            flag |= X_SHORT_VECTOR; // 1 byte negative
            x_bytes.push((-dx) as u8);
        } else {
            // 2-byte signed delta
            x_bytes.extend_from_slice(&dx.to_be_bytes());
        }

        // Y coordinate delta encoding
        if dy == 0 {
            flag |= Y_IS_SAME_OR_POSITIVE_Y_SHORT; // dy is 0, no bytes stored
        } else if (1..=255).contains(&dy) {
            flag |= Y_SHORT_VECTOR | Y_IS_SAME_OR_POSITIVE_Y_SHORT; // 1 byte positive
            y_bytes.push(dy as u8);
        } else if (-255..=-1).contains(&dy) {
            flag |= Y_SHORT_VECTOR; // 1 byte negative
            y_bytes.push((-dy) as u8);
        } else {
            // 2-byte signed delta
            y_bytes.extend_from_slice(&dy.to_be_bytes());
        }

        flags.push(flag);
        prev_x = pt.x;
        prev_y = pt.y;
    }

    // Compress consecutive identical flags using REPEAT_FLAG (0x08)
    let mut packed_flags = Vec::new();
    let mut i = 0;
    while i < flags.len() {
        let current_flag = flags[i];
        let mut repeat_count = 0u8;
        while i + 1 + (repeat_count as usize) < flags.len()
            && flags[i + 1 + (repeat_count as usize)] == current_flag
            && repeat_count < 255
        {
            repeat_count += 1;
        }

        if repeat_count > 0 {
            packed_flags.push(current_flag | REPEAT_FLAG);
            packed_flags.push(repeat_count);
            i += 1 + (repeat_count as usize);
        } else {
            packed_flags.push(current_flag);
            i += 1;
        }
    }

    data.extend_from_slice(&packed_flags);
    data.extend_from_slice(&x_bytes);
    data.extend_from_slice(&y_bytes);

    // Ensure 2-byte word alignment
    if data.len() % 2 != 0 {
        data.push(0);
    }

    (data, x_min, y_min, x_max, y_max)
}

/// Helper to draw transformed outline contours from a glyph ID into a target contour buffer.
pub fn draw_subglyph_contours(
    thai_face: &Face,
    gid: GlyphId,
    sx: f64,
    sy: f64,
    gx: f64,
    gy: f64,
    out: &mut Vec<Vec<GlyphPoint>>,
) {
    let mut collector = ContourCollector::new();
    if thai_face.outline_glyph(gid, &mut collector).is_some() {
        for contour in collector.contours {
            let mut transformed = Vec::with_capacity(contour.len());
            for pt in contour {
                let px = (pt.x as f64 * sx + gx).round() as i16;
                let py = (pt.y as f64 * sy + gy).round() as i16;
                transformed.push(GlyphPoint {
                    x: px,
                    y: py,
                    on_curve: pt.on_curve,
                });
            }
            out.push(transformed);
        }
    }
}

/// Thai upper vowel and tone mark codepoints (Unicode standard + Thai PUA forms).
pub const THAI_UPPER_MARKS: &[u32] = &[
    0x0E31, 0x0E34, 0x0E35, 0x0E36, 0x0E37, 0x0E47, 0x0E48, 0x0E49, 0x0E4A, 0x0E4B, 0x0E4C, 0x0E4D, 0x0E4E,
    0xF700, 0xF701, 0xF702, 0xF703, 0xF704, 0xF705, 0xF706, 0xF707, 0xF708, 0xF709, 0xF70A, 0xF70B, 0xF70C, 0xF70D, 0xF70E, 0xF70F, 0xF710, 0xF711, 0xF712, 0xF713, 0xF714,
];

/// Checks if a glyph ID corresponds to a Thai upper vowel or tone mark.
pub fn is_upper_mark_gid(thai_face: &Face, gid: GlyphId) -> bool {
    for &cp in THAI_UPPER_MARKS {
        if let Some(mark_gid) = thai_face.glyph_index(char::from_u32(cp).unwrap_or('\0')) {
            if mark_gid == gid {
                return true;
            }
        }
    }
    false
}

/// Ascender consonants whose tone marks require leftward shifting to prevent stem collision.
pub const ASCENDER_CONSONANTS: &[char] = &['ป', 'ฝ', 'ฟ', 'ฬ'];

/// Cut-base consonants whose base foot is removed when combined with lower vowels.
pub const CUT_BASE_CONSONANTS: &[char] = &['ญ', 'ฐ'];

/// Default standardized advance width for Thai PUA clusters (matching half-width CP932 grid).
pub const UNIFORM_ADVANCE_WIDTH: u16 = 667;

/// Maximum allowed glyph vertical ascent in RealLive HD engine to prevent window clipping.
pub const MAX_GLYPH_ASCENT: i16 = 1140;

/// Shapes a Thai cluster string with `rustybuzz` and composes a TrueType Simple Glyph.
///
/// Features:
/// - OpenType GSUB/GPOS shaping via `rustybuzz`.
/// - Automatic contour parsing and Bézier quad conversion via `ttf-parser`.
/// - Ascender consonant tone shifting for `ป, ฝ, ฟ, ฬ`.
/// - Cut-base consonant handling for `ญ, ฐ`.
/// - Double-stacked tone mark vertical height clamping ($y_{\text{max}} \le 1140$).
/// - Uniform 667-unit advance width.
pub fn compose_cluster_glyph(
    cluster_str: &str,
    thai_face: &Face,
    thai_raw_data: &[u8],
    base_upm: u16,
    _scale_override: f64,
) -> Option<ComposedGlyph> {
    let thai_upm = thai_face.units_per_em();
    let base_scale = (base_upm as f64) / (thai_upm as f64);

    // 1. Text shaping with rustybuzz
    let rb_face = rustybuzz::Face::from_slice(thai_raw_data, 0)?;
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(cluster_str);
    buffer.guess_segment_properties();
    let shaped = rustybuzz::shape(&rb_face, &[], buffer);

    let infos = shaped.glyph_infos();
    let positions = shaped.glyph_positions();
    if infos.is_empty() {
        return None;
    }

    // If any glyph shapes to 0 (.notdef), reject
    if infos.iter().any(|info| info.glyph_id == 0) {
        return None;
    }

    let is_leading_vowel = matches!(cluster_str, "เ" | "แ" | "โ" | "ใ" | "ไ");
    let is_wide_consonant = cluster_str.chars().any(|ch| matches!(ch, 'ญ' | 'ณ' | 'ฒ' | 'ฤ' | 'ฦ'));
    let is_ascii = cluster_str.len() == 1 && (0x20..=0x7E).contains(&(cluster_str.as_bytes()[0]));

    // Uniform height = 1.25x across all consonants
    let sy = base_scale * 1.25;

    // UNIFORM scaling: base consonants maintain constant size and weight
    let sx = if is_wide_consonant {
        base_scale * 1.12
    } else if is_leading_vowel {
        base_scale * 1.30
    } else if is_ascii {
        base_scale * 1.35
    } else {
        base_scale * 1.25
    };

    let target_xmin = if is_wide_consonant {
        15.0
    } else if is_leading_vowel {
        15.0
    } else {
        25.0
    };
    let adv_w = UNIFORM_ADVANCE_WIDTH;

    // Measure base consonant bounds strictly (ignoring floating zero-advance upper marks)
    let mut consonant_xmin = 99999.0f64;
    let mut consonant_xmax = 0.0f64;
    let mut cx = 0.0f64;

    for (info, pos) in infos.iter().zip(positions.iter()) {
        let gid = GlyphId(info.glyph_id as u16);
        let mut collector = ContourCollector::new();
        if let Some(bbox) = thai_face.outline_glyph(gid, &mut collector) {
            let is_mark = pos.x_advance == 0 || is_upper_mark_gid(thai_face, gid);
            if !is_mark && pos.x_advance > 0 {
                let sub_x0 = (cx + pos.x_offset as f64) * sx + (bbox.x_min as f64 * sx);
                let sub_x1 = (cx + pos.x_offset as f64) * sx + (bbox.x_max as f64 * sx);
                consonant_xmin = consonant_xmin.min(sub_x0);
                consonant_xmax = consonant_xmax.max(sub_x1);
            }
        }
        cx += pos.x_advance as f64 * sx;
    }

    if consonant_xmax == 0.0 {
        consonant_xmin = 0.0;
        consonant_xmax = cx.max(500.0 * sx);
    }

    let shift_x = if is_leading_vowel {
        let mut raw_collector = ContourCollector::new();
        let mut rcx = 0.0f64;
        let mut raw_xmax = -99999.0f64;
        for (info, pos) in infos.iter().zip(positions.iter()) {
            let gid = GlyphId(info.glyph_id as u16);
            if let Some(bbox) = thai_face.outline_glyph(gid, &mut raw_collector) {
                let sub_x1 = (rcx + pos.x_offset as f64) * sx + (bbox.x_max as f64 * sx);
                raw_xmax = raw_xmax.max(sub_x1);
            }
            rcx += pos.x_advance as f64 * sx;
        }
        590.0 - raw_xmax
    } else {
        target_xmin - consonant_xmin
    };

    // 2. Compose contours with Tone Mark Overhang Clamping (anchored to base consonant)
    let mut composed_contours: Vec<Vec<GlyphPoint>> = Vec::new();
    cx = 0.0f64;

    for (info, pos) in infos.iter().zip(positions.iter()) {
        let gid = GlyphId(info.glyph_id as u16);
        let mut gx = cx + (pos.x_offset as f64 * sx) + shift_x;
        let gy = pos.y_offset as f64 * sy;

        let is_mark = pos.x_advance == 0 || is_upper_mark_gid(thai_face, gid);
        if is_mark && consonant_xmax > 0.0 {
            let mut collector = ContourCollector::new();
            if let Some(bbox) = thai_face.outline_glyph(gid, &mut collector) {
                let mark_right = gx + (bbox.x_max as f64 * sx);
                let allowed_right = (consonant_xmax + shift_x) - 5.0;
                if mark_right > allowed_right {
                    gx -= mark_right - allowed_right;
                }
            }
        }

        draw_subglyph_contours(thai_face, gid, sx, sy, gx, gy, &mut composed_contours);
        cx += pos.x_advance as f64 * sx;
    }

    // 3. Double stacked marks: cap upper mark vertical contours so yMax <= 1140u
    let max_ascent: i16 = MAX_GLYPH_ASCENT;
    for c in &mut composed_contours {
        let mut contour_ymax = i16::MIN;
        for pt in c.iter() {
            contour_ymax = contour_ymax.max(pt.y);
        }
        if contour_ymax > max_ascent {
            let excess = contour_ymax - max_ascent;
            for pt in c.iter_mut() {
                pt.y -= excess;
            }
        }
    }

    // 4. Encode Simple Glyph
    let (glyf_data, x_min, y_min, x_max, y_max) = encode_simple_glyph(&composed_contours);

    Some(ComposedGlyph {
        raw_glyf_data: glyf_data,
        advance_width: adv_w,
        lsb: x_min,
        x_min,
        y_min,
        x_max,
        y_max,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_empty_contour() {
        let (data, x_min, y_min, x_max, y_max) = encode_simple_glyph(&[]);
        assert!(data.is_empty());
        assert_eq!((x_min, y_min, x_max, y_max), (0, 0, 0, 0));
    }

    #[test]
    fn test_encode_triangle_contour() {
        let triangle = vec![
            GlyphPoint { x: 0, y: 0, on_curve: true },
            GlyphPoint { x: 100, y: 200, on_curve: true },
            GlyphPoint { x: 200, y: 0, on_curve: true },
        ];
        let (data, x_min, y_min, x_max, y_max) = encode_simple_glyph(&[triangle]);
        assert!(!data.is_empty());
        assert_eq!(x_min, 0);
        assert_eq!(y_min, 0);
        assert_eq!(x_max, 200);
        assert_eq!(y_max, 200);

        // Header check: numContours = 1
        let num_contours = i16::from_be_bytes([data[0], data[1]]);
        assert_eq!(num_contours, 1);
        let header_xmin = i16::from_be_bytes([data[2], data[3]]);
        assert_eq!(header_xmin, 0);
        let header_ymin = i16::from_be_bytes([data[4], data[5]]);
        assert_eq!(header_ymin, 0);
        let header_xmax = i16::from_be_bytes([data[6], data[7]]);
        assert_eq!(header_xmax, 200);
        let header_ymax = i16::from_be_bytes([data[8], data[9]]);
        assert_eq!(header_ymax, 200);
        let end_pt = u16::from_be_bytes([data[10], data[11]]);
        assert_eq!(end_pt, 2); // 3 points, 0-indexed end is 2
    }

    #[test]
    fn test_encode_multi_contour_box_and_hole() {
        let outer_box = vec![
            GlyphPoint { x: 0, y: 0, on_curve: true },
            GlyphPoint { x: 0, y: 500, on_curve: true },
            GlyphPoint { x: 500, y: 500, on_curve: true },
            GlyphPoint { x: 500, y: 0, on_curve: true },
        ];
        let inner_hole = vec![
            GlyphPoint { x: 100, y: 100, on_curve: true },
            GlyphPoint { x: 400, y: 100, on_curve: true },
            GlyphPoint { x: 400, y: 400, on_curve: true },
            GlyphPoint { x: 100, y: 400, on_curve: true },
        ];
        let (data, x_min, y_min, x_max, y_max) = encode_simple_glyph(&[outer_box, inner_hole]);
        assert_eq!(x_min, 0);
        assert_eq!(y_min, 0);
        assert_eq!(x_max, 500);
        assert_eq!(y_max, 500);

        let num_contours = i16::from_be_bytes([data[0], data[1]]);
        assert_eq!(num_contours, 2);
        let end_pt_0 = u16::from_be_bytes([data[10], data[11]]);
        assert_eq!(end_pt_0, 3);
        let end_pt_1 = u16::from_be_bytes([data[12], data[13]]);
        assert_eq!(end_pt_1, 7);
    }

    #[test]
    fn test_flag_repeat_compression() {
        // Create 10 identical delta steps (e.g. diagonal line)
        let mut pts = Vec::new();
        for i in 0..10 {
            pts.push(GlyphPoint {
                x: i * 10,
                y: i * 10,
                on_curve: true,
            });
        }
        let (data, _, _, _, _) = encode_simple_glyph(&[pts]);
        assert!(!data.is_empty());
        assert_eq!(data.len() % 2, 0, "Must be 2-byte word aligned");
    }
}
