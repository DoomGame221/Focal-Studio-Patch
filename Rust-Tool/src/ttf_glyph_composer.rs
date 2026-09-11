use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// A single point in a TrueType contour outline.
#[derive(Debug, Clone, Copy)]
pub struct GlyphPoint {
    pub x: i16,
    pub y: i16,
    pub on_curve: bool,
}

/// Outline collector implementing `ttf_parser::OutlineBuilder`
#[derive(Default)]
pub struct ContourCollector {
    pub contours: Vec<Vec<GlyphPoint>>,
    current_contour: Vec<GlyphPoint>,
}

impl ContourCollector {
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
        let qx = ((3.0 * (x1 + x2) - (self.current_contour.last().map(|p| p.x as f32).unwrap_or(0.0) + x)) / 4.0).round() as i16;
        let qy = ((3.0 * (y1 + y2) - (self.current_contour.last().map(|p| p.y as f32).unwrap_or(0.0) + y)) / 4.0).round() as i16;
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

/// Composed glyph structure containing metrics and raw Simple Glyph TrueType data
pub struct ComposedGlyph {
    pub raw_glyf_data: Vec<u8>,
    pub advance_width: u16,
    pub lsb: i16,
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
}

/// Encodes a list of contours into TrueType Simple Glyph format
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

    // 1. Glyph Header
    data.extend_from_slice(&num_contours.to_be_bytes());
    data.extend_from_slice(&x_min.to_be_bytes());
    data.extend_from_slice(&y_min.to_be_bytes());
    data.extend_from_slice(&x_max.to_be_bytes());
    data.extend_from_slice(&y_max.to_be_bytes());

    // 2. endPtsOfContours
    for ep in &end_pts {
        data.extend_from_slice(&ep.to_be_bytes());
    }

    // 3. instructionLength = 0
    data.extend_from_slice(&0u16.to_be_bytes());

    // 4. Encode flags & coordinates
    let num_points = points.len();
    let mut flags = Vec::with_capacity(num_points);
    let mut x_bytes = Vec::new();
    let mut y_bytes = Vec::new();

    let mut prev_x = 0i16;
    let mut prev_y = 0i16;

    for pt in &points {
        let mut flag = if pt.on_curve { 0x01 } else { 0x00 };
        let dx = pt.x - prev_x;
        let dy = pt.y - prev_y;

        // X coordinate encoding
        if dx == 0 {
            flag |= 0x10; // X_IS_SAME
        } else if (1..=255).contains(&dx) {
            flag |= 0x02 | 0x10; // X_SHORT | POSITIVE
            x_bytes.push(dx as u8);
        } else if (-255..=-1).contains(&dx) {
            flag |= 0x02; // X_SHORT | NEGATIVE
            x_bytes.push((-dx) as u8);
        } else {
            // 2-byte signed delta
            x_bytes.extend_from_slice(&dx.to_be_bytes());
        }

        // Y coordinate encoding
        if dy == 0 {
            flag |= 0x20; // Y_IS_SAME
        } else if (1..=255).contains(&dy) {
            flag |= 0x04 | 0x20; // Y_SHORT | POSITIVE
            y_bytes.push(dy as u8);
        } else if (-255..=-1).contains(&dy) {
            flag |= 0x04; // Y_SHORT | NEGATIVE
            y_bytes.push((-dy) as u8);
        } else {
            // 2-byte signed delta
            y_bytes.extend_from_slice(&dy.to_be_bytes());
        }

        flags.push(flag);
        prev_x = pt.x;
        prev_y = pt.y;
    }

    // REPEAT_FLAG (0x08) compression intentionally removed - see 2026-09-11
    // investigation notes at the relaunder_through_fonttools call site in
    // font_patcher.rs. Flags written uncompressed (1 byte/point); larger
    // glyf table, no behavior difference otherwise.
    data.extend_from_slice(&flags);
    data.extend_from_slice(&x_bytes);
    data.extend_from_slice(&y_bytes);

    // Ensure 2-byte alignment
    if data.len() % 2 != 0 {
        data.push(0);
    }

    (data, x_min, y_min, x_max, y_max)
}

/// Helper to draw transformed contours from a glyph ID
fn draw_subglyph_contours(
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

/// Upper vowel and tone mark codepoints in Thai
fn is_upper_mark_gid(thai_face: &Face, gid: GlyphId) -> bool {
    const THAI_MARKS: &[u32] = &[
        0x0E31, 0x0E34, 0x0E35, 0x0E36, 0x0E37, 0x0E47, 0x0E48, 0x0E49, 0x0E4A, 0x0E4B, 0x0E4C, 0x0E4D, 0x0E4E,
        0xF700, 0xF701, 0xF702, 0xF703, 0xF704, 0xF705, 0xF706, 0xF707, 0xF708, 0xF709, 0xF70A, 0xF70B, 0xF70C, 0xF70D, 0xF70E, 0xF70F, 0xF710, 0xF711, 0xF712, 0xF713, 0xF714,
    ];
    for &cp in THAI_MARKS {
        if let Some(mark_gid) = thai_face.glyph_index(char::from_u32(cp).unwrap_or('\0')) {
            if mark_gid == gid {
                return true;
            }
        }
    }
    false
}

/// Shapes a Thai cluster string and composes a TrueType Simple Glyph with 100% UNIFORM font size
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

    // Bugfix: if any glyph shapes to 0 (.notdef), reject
    if infos.iter().any(|info| info.glyph_id == 0) {
        return None;
    }

    let is_leading_vowel = matches!(cluster_str, "เ" | "แ" | "โ" | "ใ" | "ไ");
    let is_wide_consonant = cluster_str.chars().any(|ch| matches!(ch, 'ญ' | 'ณ' | 'ฒ' | 'ฤ' | 'ฦ'));
    let is_ascii = cluster_str.len() == 1 && (0x20..=0x7E).contains(&(cluster_str.as_bytes()[0]));

    // Uniform height = 1.25x across all consonants
    let sy = base_scale * 1.25;

    // UNIFORM scaling: base consonants maintain 100% natural, constant size and weight
    let sx = if is_wide_consonant {
        base_scale * 1.12
    } else if is_leading_vowel {
        base_scale * 1.30
    } else if is_ascii {
        base_scale * 1.35
    } else {
        base_scale * 1.25
    };

    let adv_w = 667u16;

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
    } else if infos.len() == 1 {
        // 2026-09-11: for a SIMPLE cluster (a single shaped glyph - the
        // common case: plain consonants, standalone vowels with no
        // attached tone mark) center the ink within the fixed 667-unit
        // advance cell instead of aiming at a fixed left margin (15/25
        // units) regardless of ink width. advance_width is deliberately
        // uniform across every cluster (the engine steps the cursor by a
        // fixed cell width - see dsound.cpp's GetTextMetricsA findings),
        // but a narrow letter and a wide one both got the same left
        // margin, leaving the narrow one with a big gap on the right -
        // this read as "uneven spacing" even though the cell width itself
        // never varied. Centering keeps every simple glyph optically
        // balanced in its cell regardless of its own natural width.
        //
        // Deliberately NOT applied to multi-glyph (marked) clusters below -
        // see that branch's comment for why.
        let ink_width = (consonant_xmax - consonant_xmin).max(0.0);
        let centered_xmin = ((adv_w as f64) - ink_width) / 2.0;
        centered_xmin - consonant_xmin
    } else {
        // Multi-glyph cluster (consonant + vowel/tone mark(s) shaped as 2+
        // glyphs, e.g. "ครั้ง", "เห็น"): keep the ORIGINAL fixed-margin
        // placement. Tried centering here too on 2026-09-11 and it broke
        // these specific clusters (Windows GDI's GetGlyphOutlineW started
        // failing outright on them - "Font Error: Failed to get Glyph
        // Outline Size", and the characters vanished from rendered text).
        // consonant_xmin/xmax only measures the BASE consonant, excluding
        // marks entirely (see the is_mark filter above) - so centering
        // based on that measurement understates a marked cluster's true
        // visual width, and the mismatch between that shift and the
        // separate mark-overhang clamp below (which reasons in the SAME
        // shifted coordinate space) is the likely cause, though not fully
        // root-caused. Revisit only with a way to visually inspect
        // rendered glyphs before deploying - not safe to guess-and-check
        // blind against a font this heavily hand-tuned.
        let target_xmin = if is_wide_consonant { 15.0 } else { 25.0 };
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

    // 3. Double stacked marks: cap only Level 2 tone marks (idx >= 2) so yMax <= 1140u
    let max_ascent: i16 = 1140;
    let mut cur_ymax = i16::MIN;
    for c in &composed_contours {
        for pt in c {
            cur_ymax = cur_ymax.max(pt.y);
        }
    }

    if cur_ymax > max_ascent && infos.len() >= 3 {
        let excess = (cur_ymax - max_ascent) as f64;
        composed_contours.clear();
        cx = 0.0f64;

        for (idx, (info, pos)) in infos.iter().zip(positions.iter()).enumerate() {
            let gid = GlyphId(info.glyph_id as u16);
            let mut gx = cx + (pos.x_offset as f64 * sx) + shift_x;
            let gy = if idx < 2 {
                pos.y_offset as f64 * sy
            } else {
                (pos.y_offset as f64 * sy) - excess
            };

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
