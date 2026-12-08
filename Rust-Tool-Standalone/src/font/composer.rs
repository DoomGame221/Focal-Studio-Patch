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
            if let (Some(first), Some(last)) =
                (self.current_contour.first(), self.current_contour.last())
            {
                if self.current_contour.len() >= 2
                    && first.on_curve
                    && last.on_curve
                    && first.x == last.x
                    && first.y == last.y
                {
                    self.current_contour.pop();
                }
            }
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
    pub num_points: u16,
    pub num_contours: u16,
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

pub const ON_CURVE_POINT: u8 = 0x01;
pub const X_SHORT_VECTOR: u8 = 0x02;
pub const Y_SHORT_VECTOR: u8 = 0x04;
pub const REPEAT_FLAG: u8 = 0x08;
pub const X_IS_SAME_OR_POSITIVE_X_SHORT: u8 = 0x10;
pub const Y_IS_SAME_OR_POSITIVE_Y_SHORT: u8 = 0x20;

pub const ASCENDER_CONSONANTS: &[char] = &['ป', 'ฝ', 'ฟ', 'ฬ'];
pub const CUT_BASE_CONSONANTS: &[char] = &['ญ', 'ฐ'];
pub const UNIFORM_ADVANCE_WIDTH: u16 = 667;
pub const MAX_GLYPH_ASCENT: i16 = 1350;

pub const THAI_UPPER_MARKS: &[u32] = &[
    0x0E31, 0x0E34, 0x0E35, 0x0E36, 0x0E37, 0x0E47, 0x0E48, 0x0E49, 0x0E4A, 0x0E4B, 0x0E4C, 0x0E4D, 0x0E4E,
    0xF700, 0xF701, 0xF702, 0xF703, 0xF704, 0xF705, 0xF706, 0xF707, 0xF708, 0xF709, 0xF70A, 0xF70B, 0xF70C, 0xF70D, 0xF70E, 0xF70F, 0xF710, 0xF711, 0xF712, 0xF713, 0xF714,
];

/// Helper to draw transformed contours from a glyph ID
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

/// Upper vowel and tone mark codepoints in Thai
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

// 2026-09-11: measured relative to its own units-per-em, how tall a
// reference Thai consonant ("ก", KO KAI - a plain, non-ascender/descender
// letter every Thai font has) is drawn in Tahoma, the font this project's
// scale constants (the 1.25/1.30/1.35/1.12 multipliers below) were tuned
// against and confirmed to render at a readable, expected size in-game.
// Different Thai fonts draw their glyphs at very different proportions of
// their own em-square regardless of matching units-per-em - e.g. Sainaka
// Bold's "ก" only fills ~0.41 of its em-square vs Tahoma's ~0.56, so
// swapping the Thai source font to Sainaka (while keeping the OLD
// UPM-only `base_scale` formula) rendered every composed glyph
// dramatically smaller in-game despite the byte-for-byte identical scale
// math, because UPM-normalizing alone doesn't account for a font's own
// internal whitespace/padding design. See `calibrate_scale` below, which
// measures this per-font and corrects for it automatically.
const REFERENCE_KO_KAI_REL_HEIGHT: f64 = 0.561;

/// Computes a per-font correction factor so ANY Thai source font's glyphs
/// end up close to Tahoma's established, known-good apparent size,
/// regardless of how much internal padding that font's own design leaves
/// around its letterforms within its em-square (see the constant's comment
/// above for why this is necessary in addition to plain UPM normalization).
/// Falls back to `1.0` (no correction) if "ก" can't be found/measured in
/// `thai_face` - better to render at Tahoma's own natural size than fail
/// the whole font build over a missing calibration glyph.
pub fn calibrate_scale(thai_face: &Face) -> f64 {
    let upm = thai_face.units_per_em() as f64;
    let Some(gid) = thai_face.glyph_index('ก') else {
        return 1.0;
    };
    let mut collector = ContourCollector::new();
    let Some(bbox) = thai_face.outline_glyph(gid, &mut collector) else {
        return 1.0;
    };
    let rel_height = (bbox.y_max as f64 - bbox.y_min as f64) / upm;
    if rel_height <= 0.0 {
        return 1.0;
    }
    // Clamp to a sane range - a wildly off measurement (e.g. a font whose
    // "ก" glyph is itself unusual) should never blow the composed glyphs up
    // or shrink them to nothing; better to under-correct than to make a
    // different font swap silently unreadable in a new way.
    (REFERENCE_KO_KAI_REL_HEIGHT / rel_height).clamp(0.5, 2.0)
}

/// Shapes a Thai cluster string and composes a TrueType Simple Glyph with 100% UNIFORM font size
pub fn compose_cluster_glyph(
    cluster_str: &str,
    thai_face: &Face,
    thai_raw_data: &[u8],
    base_upm: u16,
    scale_override: f64,
) -> Option<ComposedGlyph> {
    let thai_upm = thai_face.units_per_em();
    let base_scale = (base_upm as f64) / (thai_upm as f64) * scale_override;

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

    // Uniform natural aspect ratio (1.25x vertical and horizontal) for VWF rendering.
    // Very wide 2-base clusters (e.g. ญา, ฒ่า) are proportionally fit to <= 1600 units
    // so they never exceed the engine's 4 * MOJI_SIZE supersampled bitmap canvas.
    let sy = base_scale * 1.25;
    let mut sx = base_scale * 1.25;

    let mut raw_xmin = 99999.0f64;
    let mut raw_xmax = -99999.0f64;
    let mut raw_cx = 0.0f64;
    for (info, pos) in infos.iter().zip(positions.iter()) {
        let gid = GlyphId(info.glyph_id as u16);
        let mut collector = ContourCollector::new();
        if let Some(bbox) = thai_face.outline_glyph(gid, &mut collector) {
            let sub_x0 = (raw_cx + pos.x_offset as f64) * sx + (bbox.x_min as f64 * sx);
            let sub_x1 = (raw_cx + pos.x_offset as f64) * sx + (bbox.x_max as f64 * sx);
            raw_xmin = raw_xmin.min(sub_x0);
            raw_xmax = raw_xmax.max(sub_x1);
        }
        raw_cx += pos.x_advance as f64 * sx;
    }
    let natural_span = raw_xmax - raw_xmin.min(0.0);
    if natural_span > 1600.0 && raw_xmax > 0.0 {
        sx *= 1600.0 / natural_span;
    }

    // Measure base consonant bounds strictly at final `sx` (ignoring floating upper marks)
    let mut consonant_xmax = 0.0f64;
    let mut cx = 0.0f64;

    for (info, pos) in infos.iter().zip(positions.iter()) {
        let gid = GlyphId(info.glyph_id as u16);
        let mut collector = ContourCollector::new();
        if let Some(bbox) = thai_face.outline_glyph(gid, &mut collector) {
            let is_mark = pos.x_advance == 0 || is_upper_mark_gid(thai_face, gid);
            if !is_mark && pos.x_advance > 0 {
                let sub_x1 = (cx + pos.x_offset as f64) * sx + (bbox.x_max as f64 * sx);
                consonant_xmax = consonant_xmax.max(sub_x1);
            }
        }
        cx += pos.x_advance as f64 * sx;
    }

    if consonant_xmax == 0.0 {
        consonant_xmax = cx.max(500.0 * sx);
    }

    // Under VWF, preserve HarfBuzz/source font's native left sidebearing uniformly
    // across all clusters instead of centering into a fixed 667-unit box.
    let shift_x = 0.0f64;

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

    // 3. Double stacked marks: cap only Level 2 tone marks (idx >= 2) so yMax
    // stays under a ceiling. The 1140-unit figure was hand-tuned against the
    // ORIGINAL unscaled (Tahoma, scale_override effectively 1.0) coordinate
    // space, specifically to stop the two stacked marks from visually
    // overlapping each other.
    //
    // 2026-09-11: this was changed to scale by scale_override (e.g. 1.378x
    // for Sainaka Bold) so a taller-calibrated font's marks wouldn't get
    // squeezed into the SAME absolute ceiling Tahoma used, which had been
    // causing them to collide with each other or the base consonant.
    //
    // 2026-09-15: reverted to a fixed, UNSCALED ceiling, on the theory
    // (untested at the time) that the RealLive/Siglus engine has its own
    // hardcoded maximum glyph height independent of the font's declared
    // metrics, and that Sainaka Bold's scaled 1571 ceiling was exceeding it.
    //
    // 2026-09-18: that theory is now DISPROVEN by direct measurement, not
    // just theory. Read SiglusEngine_Steam-Decompile.c and found the actual
    // mechanism: FUN_004c6f70 clamps GetGlyphOutlineA's gmptGlyphOrigin.y-
    // derived value down to the exe's own DAT_01c04200 global, which is the
    // active textbox's configured character-cell size (currently 36 GDI
    // device units for the in-game dialogue font) - not a fixed/hidden
    // constant at all. A dsound.dll diagnostic build (VerboseFileLog=1)
    // logged the REAL rasterized GetGlyphOutlineA output for the exact
    // double-stacked-mark clusters the user reported as still "sunk" after
    // the 1140 fix (ที่/นี้/รื่/พื่, i.e. U+E016/E028/E04C/E056):
    // blackBoxY=26 for every one of them, well under the 36-unit ceiling -
    // meaning this 1140 cap was making them stop growing 10 GDI units (about
    // 38%) BEFORE the engine would have clipped anything. The 1140 value was
    // never actually load-bearing against the engine; it was just too
    // conservative, based on a plausible-sounding but wrong theory. The
    // "sunk" look is the double marks + consonant being squeezed into a
    // shorter box than they need, not a positioning/clamp bug.
    // Raised to 1490 (1140 * 36/26 ≈ 1578, rounded down for margin - this is
    // a linear extrapolation from ONE measured data point, not a proven
    // exact ratio, so leave headroom rather than target 1578 exactly). If
    // GetGlyphOutlineA logging after this change still shows blackBoxY
    // comfortably under 36, this can likely go a bit higher; if any Thai
    // text visibly clips/misbehaves, this is the value to roll back first -
    // and dsound.dll's own DetourGetGlyphOutlineA now also grants an extra
    // +8 (PatchConfig.ini ThaiTallGlyphExtraHeight, tunable without a
    // rebuild) specifically to these clusters as a second safety margin.
    //
    // REVERTED same day: 1490 made GDI reject the glyphs outright (all
    // dialogue text rendered as tofu boxes in-game, not a positioning
    // problem - GetGlyphOutlineA presumably failing/returning garbage for
    // the taller composed contours, the same class of from-scratch-SFNT-
    // writer bug documented in the 2026-09-11 LeelawUI investigation, never
    // fully root-caused there either). Back to the known-good 1140 pending
    // that investigation - do not re-raise this blind; find out WHY the
    // writer breaks above some threshold between 1140 and 1490 first (probe
    // intermediate values, e.g. 1200/1300, and inspect the actual glyf
    // encoding of a glyph that fails vs. one that doesn't).
    // Allow natural GPOS mark stacking headroom (1350 handles almost all FukoFont
    // clusters natively while nudging only the tallest ็+tone stacks safely).
    let max_ascent: i16 = 1350;
    let mut cur_ymax = i16::MIN;
    for c in &composed_contours {
        for pt in c {
            cur_ymax = cur_ymax.max(pt.y);
        }
    }

    if cur_ymax > max_ascent && infos.len() >= 3 {
        let desired_excess = (cur_ymax - max_ascent) as f64;

        // 2026-09-15: pushing idx>=2 down by the FULL `desired_excess` (the
        // old behavior) ignores how much actual headroom exists between the
        // level-2 mark and the level-1 mark below it. HarfBuzz's own
        // shaping (via the font's GPOS mark-to-mark anchors) already places
        // the two marks with a small, non-overlapping gap; blindly pushing
        // idx>=2 down by a large `desired_excess` (needed to satisfy a low,
        // font-independent max_ascent - see the comment above this block)
        // can push it PAST that gap and into the level-1 mark, producing
        // exactly the "สระซ้อนกันจนอ่านไม่ได้" (marks merging into each
        // other) symptom this whole mechanism was meant to prevent.
        // Measure the actual gap for THIS cluster and never push further
        // than that (minus a small safety margin) - if the height ceiling
        // can't be hit without causing overlap, leaving the cluster taller
        // than max_ascent is the safer tradeoff; a slightly-too-tall glyph
        // reads fine, a self-overlapping one does not.
        let mut level1_top: f64 = f64::MIN;
        for (idx, (info, pos)) in infos.iter().zip(positions.iter()).enumerate() {
            if idx != 1 {
                continue;
            }
            let gid = GlyphId(info.glyph_id as u16);
            if let Some(bbox) = thai_face.outline_glyph(gid, &mut ContourCollector::new()) {
                let gy = pos.y_offset as f64 * sy;
                level1_top = gy + (bbox.y_max as f64 * sy);
            }
        }

        let mut level2_bottom_natural: f64 = f64::MAX;
        for (idx, (info, pos)) in infos.iter().zip(positions.iter()).enumerate() {
            if idx < 2 {
                continue;
            }
            let gid = GlyphId(info.glyph_id as u16);
            if let Some(bbox) = thai_face.outline_glyph(gid, &mut ContourCollector::new()) {
                let gy = pos.y_offset as f64 * sy;
                let bottom = gy + (bbox.y_min as f64 * sy);
                level2_bottom_natural = level2_bottom_natural.min(bottom);
            }
        }

        const MIN_MARK_GAP: f64 = 15.0;
        let excess = if level1_top > f64::MIN && level2_bottom_natural < f64::MAX {
            let natural_gap = level2_bottom_natural - level1_top;
            let max_safe_push = (natural_gap - MIN_MARK_GAP).max(0.0);
            desired_excess.min(max_safe_push)
        } else {
            // Couldn't measure either mark's bbox (shouldn't normally
            // happen) - fall back to the old unclamped behavior rather
            // than silently skipping the height cap entirely.
            desired_excess
        };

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

    // 4. Keep all ink at or right of the origin before encoding.
    //
    // Thai typography shifts an upper vowel leftwards on a consonant that has
    // an ascender or a tall tail (ฝ ฟ ป ง ร), and HarfBuzz does exactly that -
    // for ฝ the vowel lands 160 units left of the consonant's centre, at
    // x = -134. That is correct on a proportional renderer, which honours the
    // negative left-side bearing. This engine does not: it blits each glyph's
    // ink box into a fixed-width cell, so ink reaching left of the origin
    // spills onto the character already drawn there and the pair reads as one
    // dark blob (reported in-game on "ฝืน", 2026-09-24).
    //
    // Shifting the whole cluster right by the overflow keeps the vowel exactly
    // where HarfBuzz put it *relative to its consonant* - only the cluster's
    // position inside its own cell changes. 80 of 1157 clusters were affected.
    let left_shift = if let Some(overflow) = composed_contours
        .iter()
        .flatten()
        .map(|pt| pt.x)
        .min()
        .filter(|&x| x < 0)
    {
        let shift = -(overflow as i32);
        for contour in composed_contours.iter_mut() {
            for pt in contour.iter_mut() {
                pt.x = (pt.x as i32 + shift).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            }
        }
        shift as f64
    } else {
        0.0
    };

    let num_contours = composed_contours.iter().filter(|c| !c.is_empty()).count() as u16;
    let num_points = composed_contours
        .iter()
        .filter(|c| !c.is_empty())
        .map(|c| c.len())
        .sum::<usize>() as u16;

    // 5. Encode Simple Glyph
    let (glyf_data, x_min, y_min, x_max, y_max) = encode_simple_glyph(&composed_contours);

    // Compute true proportional advance width in font units for VWF
    let shaped_adv = cx;
    let adv_f = if shaped_adv <= 0.0 {
        ((x_max as f64 - x_min as f64) + 80.0).max(400.0)
    } else {
        shaped_adv.max((x_max as f64) + if left_shift > 0.0 { 30.0 } else { 20.0 })
    };
    let adv_w = adv_f.round().clamp(250.0, 1800.0) as u16;

    Some(ComposedGlyph {
        raw_glyf_data: glyf_data,
        advance_width: adv_w,
        lsb: x_min,
        x_min,
        y_min,
        x_max,
        y_max,
        num_points,
        num_contours,
    })
}

/// Composes a single non-Thai glyph (ASCII, punctuation, symbols, etc.) from `thai_face`
/// at the exact same em-normalized scale (`1.25x` with `scale_calibration`) as Thai clusters
/// so Latin text and symbols visually match the Thai typeface and carry proportional VWF widths.
pub fn compose_single_unicode_glyph(
    ch: char,
    thai_face: &Face,
    base_upem: u16,
    scale_calibration: f64,
) -> Option<ComposedGlyph> {
    let gid = thai_face.glyph_index(ch)?;
    let thai_upem = thai_face.units_per_em() as f64;
    let base_scale = (base_upem as f64 / thai_upem) * scale_calibration;
    let scale = base_scale * 1.25;

    let raw_adv = thai_face.glyph_hor_advance(gid).unwrap_or(500) as f64;

    let mut collector = ContourCollector::new();
    let _ = thai_face.outline_glyph(gid, &mut collector);

    if collector.contours.is_empty() {
        return Some(ComposedGlyph {
            raw_glyf_data: Vec::new(),
            advance_width: (raw_adv * scale).round().clamp(180.0, 1600.0) as u16,
            lsb: 0,
            x_min: 0,
            y_min: 0,
            x_max: 0,
            y_max: 0,
            num_points: 0,
            num_contours: 0,
        });
    }

    let mut raw_xmin = f64::MAX;
    let mut raw_xmax = f64::MIN;
    let mut raw_ymin = f64::MAX;
    let mut raw_ymax = f64::MIN;

    for contour in &collector.contours {
        for pt in contour {
            let x = pt.x as f64 * scale;
            let y = pt.y as f64 * scale;
            raw_xmin = raw_xmin.min(x);
            raw_xmax = raw_xmax.max(x);
            raw_ymin = raw_ymin.min(y);
            raw_ymax = raw_ymax.max(y);
        }
    }

    let mut sx = scale;
    let mut sy = scale;

    if (raw_xmax - raw_xmin) > 1550.0 || raw_xmax > 1580.0 {
        let max_span = (raw_xmax - raw_xmin).max(raw_xmax).max(1.0);
        let shrink = (1550.0 / max_span).min(1.0);
        sx *= shrink;
    }

    let mut y_shift = 0.0;
    if raw_ymax > 1340.0 || raw_ymin < -350.0 {
        let span = (raw_ymax - raw_ymin).max(1.0);
        if span > 1690.0 {
            let v_shrink = 1690.0 / span;
            sy *= v_shrink;
            raw_ymax *= v_shrink;
            raw_ymin *= v_shrink;
        }
        if raw_ymax > 1340.0 {
            y_shift = 1340.0 - raw_ymax;
        } else if raw_ymin < -350.0 {
            y_shift = -350.0 - raw_ymin;
        }
    }

    let mut composed_contours = Vec::with_capacity(collector.contours.len());
    for contour in &collector.contours {
        if contour.is_empty() {
            continue;
        }
        let mut pts = Vec::with_capacity(contour.len());
        for pt in contour {
            pts.push(GlyphPoint {
                x: (pt.x as f64 * sx).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16,
                y: (pt.y as f64 * sy + y_shift).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16,
                on_curve: pt.on_curve,
            });
        }
        composed_contours.push(pts);
    }

    let mut left_shift = if let Some(overflow) = composed_contours
        .iter()
        .flatten()
        .map(|pt| pt.x)
        .min()
        .filter(|&x| x < 0)
    {
        let shift = -(overflow as i32);
        for contour in composed_contours.iter_mut() {
            for pt in contour.iter_mut() {
                pt.x = (pt.x as i32 + shift).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            }
        }
        shift as f64
    } else {
        0.0
    };

    let trimmed_rsb = if let Some((target_lsb, target_rsb)) = fullwidth_punct_bearings(ch) {
        if let Some(cur_xmin) = composed_contours.iter().flatten().map(|pt| pt.x as i32).min() {
            let dx = target_lsb - cur_xmin;
            if dx != 0 {
                for contour in composed_contours.iter_mut() {
                    for pt in contour.iter_mut() {
                        pt.x = (pt.x as i32 + dx).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                    }
                }
                left_shift += dx as f64;
            }
            Some(target_rsb)
        } else {
            None
        }
    } else {
        None
    };

    let num_contours = composed_contours.iter().filter(|c| !c.is_empty()).count() as u16;
    let num_points = composed_contours
        .iter()
        .filter(|c| !c.is_empty())
        .map(|c| c.len())
        .sum::<usize>() as u16;

    let (glyf_data, x_min, y_min, x_max, y_max) = encode_simple_glyph(&composed_contours);

    let is_seamless_dash = matches!(ch, '\u{2014}' | '\u{2015}' | '\u{2500}' | '\u{2501}');
    let adv_w = if let Some(target_rsb) = trimmed_rsb {
        ((x_max as i32) + target_rsb).clamp(240, 1650) as u16
    } else if is_seamless_dash {
        (raw_adv * sx + left_shift)
            .round()
            .max(x_max as f64)
            .clamp(200.0, 1650.0) as u16
    } else {
        (raw_adv * sx + left_shift)
            .max(x_max as f64 + 15.0)
            .round()
            .clamp(200.0, 1650.0) as u16
    };

    Some(ComposedGlyph {
        raw_glyf_data: glyf_data,
        advance_width: adv_w,
        lsb: x_min,
        x_min,
        y_min,
        x_max,
        y_max,
        num_points,
        num_contours,
    })
}

/// Target `(lsb, rsb)` in font units for fullwidth punctuation that carries excessive
/// 1000-unit monospace padding, so sequences like `...?)` (`U+FF0E`, `U+FF1F`, etc.) render tightly.
fn fullwidth_punct_bearings(ch: char) -> Option<(i32, i32)> {
    match ch {
        '．' | '，' | '！' | '？' | '：' | '；' | '、' | '。' | '・' => Some((65, 65)),
        '（' | '「' | '『' | '【' => Some((80, 40)),
        '）' | '」' | '』' | '】' => Some((40, 80)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_compose_single_unicode_glyph_fukofont() {
        let candidates = [
            Path::new("../Fonts/FukoFont-Regular.ttf"),
            Path::new("../../Fonts/FukoFont-Regular.ttf"),
            Path::new("Fonts/FukoFont-Regular.ttf"),
            Path::new("../Fonts/FukoFont-Bold.ttf"),
            Path::new("../../Fonts/FukoFont-Bold.ttf"),
            Path::new("Fonts/FukoFont-Bold.ttf"),
        ];
        let Some(font_path) = candidates.into_iter().find(|p| p.is_file()) else {
            return;
        };
        let bytes = std::fs::read(font_path).expect("read FukoFont");
        let face = Face::parse(&bytes, 0).expect("parse FukoFont");
        let cal = calibrate_scale(&face);

        let g_big = compose_single_unicode_glyph('G', &face, 1000, cal).expect("G");
        let g_i = compose_single_unicode_glyph('i', &face, 1000, cal).expect("i");
        let g_r = compose_single_unicode_glyph('r', &face, 1000, cal).expect("r");
        let g_l = compose_single_unicode_glyph('l', &face, 1000, cal).expect("l");
        let g_sp = compose_single_unicode_glyph(' ', &face, 1000, cal).expect("space");
        let g_exc = compose_single_unicode_glyph('!', &face, 1000, cal).expect("!");
        let g_ell = compose_single_unicode_glyph('…', &face, 1000, cal).expect("ellipsis");
        let g_box = compose_single_unicode_glyph('─', &face, 1000, cal).expect("box");
        let g_fw_dot = compose_single_unicode_glyph('．', &face, 1000, cal).expect("fw dot");
        let g_fw_q = compose_single_unicode_glyph('？', &face, 1000, cal).expect("fw ?");
        let g_fw_e = compose_single_unicode_glyph('！', &face, 1000, cal).expect("fw !");
        let g_fw_lp = compose_single_unicode_glyph('（', &face, 1000, cal).expect("fw (");
        let g_fw_rp = compose_single_unicode_glyph('）', &face, 1000, cal).expect("fw )");

        assert!(g_i.advance_width < g_r.advance_width);
        assert!(g_r.advance_width < g_big.advance_width);
        assert!(g_sp.raw_glyf_data.is_empty());
        assert!(g_sp.advance_width > 0);
        assert!(g_fw_dot.x_min >= 0 && g_fw_dot.advance_width < 450);
        for g in [&g_fw_q, &g_fw_e, &g_fw_lp, &g_fw_rp] {
            assert!(g.x_min >= 0 && g.advance_width < 950);
        }

        for g in [&g_big, &g_i, &g_r, &g_l, &g_exc, &g_ell, &g_box, &g_fw_dot, &g_fw_q, &g_fw_e, &g_fw_lp, &g_fw_rp] {
            assert!(!g.raw_glyf_data.is_empty());
            assert!(g.x_min >= 0);
            assert!(g.x_max <= 1580);
            assert!(g.y_min >= -350);
            assert!(g.y_max <= 1340);
        }
    }
}
