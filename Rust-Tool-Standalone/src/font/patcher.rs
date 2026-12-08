//! TrueType Font Patcher Pipeline for CLANNAD.
//!
//! Orchestrates reading a base game TTF (`migmix-1m-regular.ttf` / `DFRule71-OG.ttf`) and a
//! Thai source TTF (`Fonts/FukoFont-Regular.ttf`, `FukoFont-Bold.ttf`, etc.), shaping and
//! composing Thai grapheme clusters as proportional TrueType outlines plus matching ASCII/symbol
//! overrides, rebuilding SFNT tables (`glyf`, `loca`, `hmtx`, `cmap`, `maxp`, `hhea`, `head`,
//! `OS/2`, `name`), stripping vertical metrics (`vhea`/`vmtx`), and emitting the patched binary.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use ttf_parser::Face;

use super::builder::{build_complete_cmap, patch_name_table_family, SfntFont};
use super::composer::{calibrate_scale, compose_cluster_glyph, compose_single_unicode_glyph};
use crate::pua::ThaiPuaMapper;

/// Represents a discovered Thai-capable font on the system or workspace.
#[derive(Debug, Clone)]
pub struct DiscoveredFont {
    pub name: String,
    pub path: PathBuf,
    pub is_bold: bool,
}

/// Represents a discovered base game font (e.g., `migmix-1m-regular.ttf` or `DFRule71-OG.ttf`).
#[derive(Debug, Clone)]
pub struct DiscoveredBaseFont {
    pub name: String,
    pub path: PathBuf,
    pub is_game_install: bool,
}

/// Error type for Font Patcher operations.
#[derive(Debug)]
pub enum FontError {
    Io(io::Error),
    Json(serde_json::Error),
    Custom(String),
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FontError::Io(e) => write!(f, "Font I/O error: {e}"),
            FontError::Json(e) => write!(f, "Font mapping JSON error: {e}"),
            FontError::Custom(s) => write!(f, "Font error: {s}"),
        }
    }
}

impl std::error::Error for FontError {}

impl From<io::Error> for FontError {
    fn from(e: io::Error) -> Self {
        FontError::Io(e)
    }
}

impl From<serde_json::Error> for FontError {
    fn from(e: serde_json::Error) -> Self {
        FontError::Json(e)
    }
}

/// Patched SFNT result including runtime `pua_advance_units` metrics.
#[derive(Debug, Clone)]
pub struct PatchedFontOutput {
    pub bytes: Vec<u8>,
    pub pua_advance_units: BTreeMap<String, u16>,
    pub vwf_cell_units: u16,
    pub injected_pua_count: usize,
    pub overridden_symbol_count: usize,
}

/// Core SFNT Font Patcher operating completely in-memory on raw TTF byte slices.
pub struct FontPatcher {
    base_bytes: Vec<u8>,
    thai_bytes: Vec<u8>,
}

impl FontPatcher {
    /// Initializes a `FontPatcher` from raw TTF byte slices.
    pub fn new(base_bytes: Vec<u8>, thai_bytes: Vec<u8>) -> Result<Self, FontError> {
        Face::parse(&base_bytes, 0)
            .map_err(|e| FontError::Custom(format!("Failed to parse base TTF font: {e}")))?;
        Face::parse(&thai_bytes, 0)
            .map_err(|e| FontError::Custom(format!("Failed to parse Thai TTF font: {e}")))?;
        Ok(Self {
            base_bytes,
            thai_bytes,
        })
    }

    /// Reads and initializes a `FontPatcher` from disk file paths.
    pub fn from_files(base_path: &Path, thai_path: &Path) -> Result<Self, FontError> {
        let base_bytes = fs::read(base_path)?;
        let thai_bytes = fs::read(thai_path)?;
        Self::new(base_bytes, thai_bytes)
    }

    /// Patches the base font with custom `(PUA_codepoint, cluster_text)` entries, matching
    /// ASCII/symbol overrides from the Thai source font, and full SFNT table synchronization.
    pub fn patch_clusters_detailed(
        &self,
        clusters: &[(u32, &str)],
        target_family_name: Option<&str>,
    ) -> Result<PatchedFontOutput, FontError> {
        let base_face = Face::parse(&self.base_bytes, 0)
            .map_err(|e| FontError::Custom(format!("Invalid base font: {e}")))?;
        let thai_face = Face::parse(&self.thai_bytes, 0)
            .map_err(|e| FontError::Custom(format!("Invalid Thai font: {e}")))?;

        let mut sfnt = SfntFont::parse(&self.base_bytes)?;

        let orig_num_glyphs = base_face.number_of_glyphs();
        let base_upm = base_face.units_per_em();
        let scale_cal = calibrate_scale(&thai_face);

        let mut existing_unicode_cmap: BTreeMap<u32, u16> = BTreeMap::new();
        if let Some(cmap_table) = base_face.tables().cmap {
            for subtable in cmap_table.subtables {
                if subtable.is_unicode() {
                    subtable.codepoints(|cp| {
                        if let Some(gid) = subtable.glyph_index(cp) {
                            existing_unicode_cmap.insert(cp, gid.0);
                        }
                    });
                }
            }
        }

        let orig_glyf_bytes = sfnt
            .tables
            .get(b"glyf")
            .ok_or_else(|| FontError::Custom("glyf table missing in base font".into()))?
            .clone();
        let orig_loca_bytes = sfnt
            .tables
            .get(b"loca")
            .ok_or_else(|| FontError::Custom("loca table missing in base font".into()))?
            .clone();
        let orig_hmtx_bytes = sfnt
            .tables
            .get(b"hmtx")
            .ok_or_else(|| FontError::Custom("hmtx table missing in base font".into()))?
            .clone();
        let base_head_bytes = sfnt
            .tables
            .get(b"head")
            .ok_or_else(|| FontError::Custom("head table missing in base font".into()))?
            .clone();
        let base_hhea_bytes = sfnt
            .tables
            .get(b"hhea")
            .ok_or_else(|| FontError::Custom("hhea table missing in base font".into()))?
            .clone();
        let mut maxp_bytes = sfnt
            .tables
            .get(b"maxp")
            .ok_or_else(|| FontError::Custom("maxp table missing in base font".into()))?
            .clone();
        let mut os2_bytes = sfnt
            .tables
            .get(b"OS/2")
            .ok_or_else(|| FontError::Custom("OS/2 table missing in base font".into()))?
            .clone();

        if base_head_bytes.len() < 54 || base_hhea_bytes.len() < 36 || maxp_bytes.len() < 6 {
            return Err(FontError::Custom(
                "Corrupt or truncated core SFNT tables (head/hhea/maxp)".into(),
            ));
        }

        let index_to_loc_format = i16::from_be_bytes([base_head_bytes[50], base_head_bytes[51]]);
        let symbol_override_cps = collect_matching_symbol_codepoints(&thai_face, &existing_unicode_cmap);

        // Sort clusters deterministically by PUA codepoint
        let mut sorted_clusters: Vec<(u32, &str)> = clusters.to_vec();
        sorted_clusters.sort_by_key(|(cp, _)| *cp);
        sorted_clusters.dedup_by_key(|(cp, _)| *cp);

        let mut loca_offsets = Vec::with_capacity(
            (orig_num_glyphs as usize) + 1 + sorted_clusters.len() + symbol_override_cps.len(),
        );
        for i in 0..(orig_num_glyphs as usize) {
            let off = if index_to_loc_format == 0 {
                u16::from_be_bytes([orig_loca_bytes[i * 2], orig_loca_bytes[i * 2 + 1]]) as u32 * 2
            } else {
                u32::from_be_bytes([
                    orig_loca_bytes[i * 4],
                    orig_loca_bytes[i * 4 + 1],
                    orig_loca_bytes[i * 4 + 2],
                    orig_loca_bytes[i * 4 + 3],
                ])
            };
            loca_offsets.push(off);
        }

        let mut new_glyf_bytes = orig_glyf_bytes;
        let base_num_h_metrics = u16::from_be_bytes([base_hhea_bytes[34], base_hhea_bytes[35]]);
        let mut new_hmtx_bytes =
            expand_hmtx(&orig_hmtx_bytes, base_num_h_metrics, orig_num_glyphs);

        let mut overall_x_min = i16::from_be_bytes([base_head_bytes[36], base_head_bytes[37]]);
        let mut overall_y_min = i16::from_be_bytes([base_head_bytes[38], base_head_bytes[39]]);
        let mut overall_x_max = i16::from_be_bytes([base_head_bytes[40], base_head_bytes[41]]);
        let mut overall_y_max = i16::from_be_bytes([base_head_bytes[42], base_head_bytes[43]]);
        let mut max_advance_width = u16::from_be_bytes([base_hhea_bytes[10], base_hhea_bytes[11]]);
        let mut max_x_extent = i16::from_be_bytes([base_hhea_bytes[16], base_hhea_bytes[17]]);

        let mut max_points = if maxp_bytes.len() >= 8 {
            u16::from_be_bytes([maxp_bytes[6], maxp_bytes[7]])
        } else {
            0
        };
        let mut max_contours = if maxp_bytes.len() >= 10 {
            u16::from_be_bytes([maxp_bytes[8], maxp_bytes[9]])
        } else {
            0
        };

        let mut new_pua_cmap: BTreeMap<u32, u16> = BTreeMap::new();
        let mut pua_advance_units: BTreeMap<String, u16> = BTreeMap::new();
        let mut next_gid = orig_num_glyphs;

        // 1. Inject Thai PUA clusters
        for &(pua_cp, cluster_str) in &sorted_clusters {
            let gid = next_gid;
            next_gid = next_gid
                .checked_add(1)
                .ok_or_else(|| FontError::Custom("Font glyph count exceeded u16::MAX".into()))?;
            new_pua_cmap.insert(pua_cp, gid);

            while new_glyf_bytes.len() % 4 != 0 {
                new_glyf_bytes.push(0);
            }

            if let Some(comp) =
                compose_cluster_glyph(cluster_str, &thai_face, &self.thai_bytes, base_upm, scale_cal)
            {
                overall_x_min = overall_x_min.min(comp.x_min);
                overall_y_min = overall_y_min.min(comp.y_min);
                overall_x_max = overall_x_max.max(comp.x_max);
                overall_y_max = overall_y_max.max(comp.y_max);
                max_advance_width = max_advance_width.max(comp.advance_width);
                let x_extent = comp.lsb.saturating_add(comp.x_max.saturating_sub(comp.x_min));
                max_x_extent = max_x_extent.max(x_extent);
                max_points = max_points.max(comp.num_points);
                max_contours = max_contours.max(comp.num_contours);

                let cur_offset = new_glyf_bytes.len() as u32;
                loca_offsets.push(cur_offset);
                new_glyf_bytes.extend_from_slice(&comp.raw_glyf_data);

                new_hmtx_bytes.extend_from_slice(&comp.advance_width.to_be_bytes());
                new_hmtx_bytes.extend_from_slice(&comp.lsb.to_be_bytes());
                pua_advance_units.insert(format!("0x{pua_cp:04X}"), comp.advance_width);
            } else {
                // Fallback empty space glyph
                let cur_offset = new_glyf_bytes.len() as u32;
                loca_offsets.push(cur_offset);
                new_hmtx_bytes.extend_from_slice(&667u16.to_be_bytes());
                new_hmtx_bytes.extend_from_slice(&25i16.to_be_bytes());
                pua_advance_units.insert(format!("0x{pua_cp:04X}"), 667);
            }
        }

        // 2. Override matching ASCII / symbol / fullwidth punctuation codepoints from Thai font
        let mut overridden_symbol_count = 0usize;
        for &cp in &symbol_override_cps {
            let Some(ch) = char::from_u32(cp) else {
                continue;
            };
            let Some(comp) = compose_single_unicode_glyph(ch, &thai_face, base_upm, scale_cal)
            else {
                continue;
            };

            let gid = next_gid;
            next_gid = next_gid
                .checked_add(1)
                .ok_or_else(|| FontError::Custom("Font glyph count exceeded u16::MAX".into()))?;
            existing_unicode_cmap.insert(cp, gid);

            while new_glyf_bytes.len() % 4 != 0 {
                new_glyf_bytes.push(0);
            }

            let cur_offset = new_glyf_bytes.len() as u32;
            loca_offsets.push(cur_offset);
            new_glyf_bytes.extend_from_slice(&comp.raw_glyf_data);

            new_hmtx_bytes.extend_from_slice(&comp.advance_width.to_be_bytes());
            new_hmtx_bytes.extend_from_slice(&comp.lsb.to_be_bytes());

            overall_x_min = overall_x_min.min(comp.x_min);
            overall_y_min = overall_y_min.min(comp.y_min);
            overall_x_max = overall_x_max.max(comp.x_max);
            overall_y_max = overall_y_max.max(comp.y_max);
            max_advance_width = max_advance_width.max(comp.advance_width);
            let x_extent = comp.lsb.saturating_add(comp.x_max.saturating_sub(comp.x_min));
            max_x_extent = max_x_extent.max(x_extent);
            max_points = max_points.max(comp.num_points);
            max_contours = max_contours.max(comp.num_contours);
            overridden_symbol_count += 1;
        }

        // Final trailing loca offset
        loca_offsets.push(new_glyf_bytes.len() as u32);
        let new_total_glyphs = next_gid;

        // Build format 1 loca table
        let mut new_loca_bytes = Vec::with_capacity(loca_offsets.len() * 4);
        for off in &loca_offsets {
            new_loca_bytes.extend_from_slice(&off.to_be_bytes());
        }

        // Update maxp
        maxp_bytes[4..6].copy_from_slice(&new_total_glyphs.to_be_bytes());
        if maxp_bytes.len() >= 10 {
            maxp_bytes[6..8].copy_from_slice(&max_points.to_be_bytes());
            maxp_bytes[8..10].copy_from_slice(&max_contours.to_be_bytes());
        }

        // Update hhea
        let mut hhea_bytes = base_hhea_bytes;
        hhea_bytes[34..36].copy_from_slice(&new_total_glyphs.to_be_bytes());
        if overall_y_max > i16::from_be_bytes([hhea_bytes[4], hhea_bytes[5]]) {
            hhea_bytes[4..6].copy_from_slice(&overall_y_max.to_be_bytes());
        }
        if overall_y_min < i16::from_be_bytes([hhea_bytes[6], hhea_bytes[7]]) {
            hhea_bytes[6..8].copy_from_slice(&overall_y_min.to_be_bytes());
        }
        hhea_bytes[10..12].copy_from_slice(&max_advance_width.to_be_bytes());
        hhea_bytes[16..18].copy_from_slice(&max_x_extent.to_be_bytes());

        // Update head (bounds + indexToLocFormat = 1)
        let mut head_bytes = base_head_bytes;
        head_bytes[50..52].copy_from_slice(&1u16.to_be_bytes());
        head_bytes[36..38].copy_from_slice(&overall_x_min.to_be_bytes());
        head_bytes[38..40].copy_from_slice(&overall_y_min.to_be_bytes());
        head_bytes[40..42].copy_from_slice(&overall_x_max.to_be_bytes());
        head_bytes[42..44].copy_from_slice(&overall_y_max.to_be_bytes());

        // Update OS/2: PANOSE bProportion = 3 (Proportional) + winAscent/winDescent
        let mut final_win_ascent = 1152u16;
        let mut final_win_descent = 365u16;
        if os2_bytes.len() >= 78 {
            os2_bytes[35] = 3;
            let win_ascent = u16::from_be_bytes([os2_bytes[74], os2_bytes[75]]);
            let win_descent = u16::from_be_bytes([os2_bytes[76], os2_bytes[77]]);
            let needed_ascent = overall_y_max.max(0) as u16;
            let needed_descent = overall_y_min.unsigned_abs();
            final_win_ascent = needed_ascent.max(win_ascent);
            final_win_descent = needed_descent.max(win_descent);
            os2_bytes[74..76].copy_from_slice(&final_win_ascent.to_be_bytes());
            os2_bytes[76..78].copy_from_slice(&final_win_descent.to_be_bytes());
        }

        // Build complete cmap (Unicode + CP932 Gaiji 0xF040..0xF3FC)
        let new_cmap_bytes = build_complete_cmap(&existing_unicode_cmap, &new_pua_cmap);
        sfnt.tables.insert(*b"cmap", new_cmap_bytes);

        if let Some(family) = target_family_name {
            if let Some(orig_name_bytes) = sfnt.tables.get(b"name").cloned() {
                let new_name_bytes = patch_name_table_family(&orig_name_bytes, family);
                sfnt.tables.insert(*b"name", new_name_bytes);
            }
        }

        sfnt.tables.insert(*b"glyf", new_glyf_bytes);
        sfnt.tables.insert(*b"loca", new_loca_bytes);
        sfnt.tables.insert(*b"hmtx", new_hmtx_bytes);
        sfnt.tables.insert(*b"maxp", maxp_bytes);
        sfnt.tables.insert(*b"hhea", hhea_bytes);
        sfnt.tables.insert(*b"head", head_bytes);
        sfnt.tables.insert(*b"OS/2", os2_bytes);

        // Remove vertical metrics tables so RealLive/Siglus never applies CJK vhea/vmtx
        sfnt.tables.remove(b"vhea");
        sfnt.tables.remove(b"vmtx");

        let px_per_1000 =
            ((49.0 - 2.0) * 4.0) / (final_win_ascent as f64 + final_win_descent as f64) / 4.0
                * 1000.0;
        let vwf_cell_units = px_per_1000.round() as u16;

        let out_bytes = sfnt.write_to_bytes()?;
        Ok(PatchedFontOutput {
            bytes: out_bytes,
            pua_advance_units,
            vwf_cell_units,
            injected_pua_count: sorted_clusters.len(),
            overridden_symbol_count,
        })
    }

    /// Patches the base font with custom `(PUA_codepoint, cluster_text)` entries,
    /// returning the serialized TTF bytes.
    pub fn patch_clusters(
        &self,
        clusters: &[(u32, &str)],
        target_family_name: Option<&str>,
    ) -> Result<Vec<u8>, FontError> {
        Ok(self
            .patch_clusters_detailed(clusters, target_family_name)?
            .bytes)
    }

    /// Patches the base font using an already parsed `ThaiPuaMapper` (covering all entries
    /// including extended clusters beyond `0xE430`).
    pub fn patch_from_mapper(
        &self,
        mapper: &ThaiPuaMapper,
        target_family_name: Option<&str>,
    ) -> Result<Vec<u8>, FontError> {
        let mut clusters: Vec<(u32, &str)> = mapper
            .pua_to_cluster_map()
            .iter()
            .map(|(&ch, cl)| (ch as u32, cl.as_str()))
            .collect();
        clusters.sort_by_key(|(cp, _)| *cp);
        self.patch_clusters(&clusters, target_family_name)
    }

    /// Patches the base font directly from `thai_pua_mapping.json` contents.
    pub fn patch_from_json(
        &self,
        mapping_json_str: &str,
        target_family_name: Option<&str>,
    ) -> Result<Vec<u8>, FontError> {
        let mapper = ThaiPuaMapper::from_json_str(mapping_json_str)?;
        self.patch_from_mapper(&mapper, target_family_name)
    }
}

/// Collects Unicode codepoints whose glyphs should be replaced with `thai_face` glyphs
/// so English letters, digits, symbols, and trimmed fullwidth punctuation match the Thai font.
fn collect_matching_symbol_codepoints(
    thai_face: &Face,
    existing_unicode_cmap: &BTreeMap<u32, u16>,
) -> Vec<u32> {
    let mut cps = BTreeSet::new();

    let mut try_add = |cp: u32, require_existing: bool| {
        if require_existing && !existing_unicode_cmap.contains_key(&cp) {
            return;
        }
        if let Some(ch) = char::from_u32(cp) {
            if thai_face.glyph_index(ch).is_some() {
                cps.insert(cp);
            }
        }
    };

    for cp in 0x0020..=0x007E {
        try_add(cp, false);
    }
    for cp in 0x00A0..=0x00FF {
        try_add(cp, false);
    }
    for cp in 0x0391..=0x03C9 {
        try_add(cp, true);
    }
    try_add(0x0E3F, false);
    try_add(0x0E46, false);
    for cp in 0x0E4F..=0x0E5B {
        try_add(cp, false);
    }
    for cp in 0x2010..=0x203B {
        try_add(cp, false);
    }
    for cp in 0x2190..=0x266F {
        try_add(cp, true);
    }
    for cp in 0x3000..=0x303F {
        try_add(cp, true);
    }
    try_add(0x30FB, true);
    try_add(0x30FC, true);
    for cp in 0xFF01..=0xFF65 {
        try_add(cp, true);
    }

    cps.into_iter().collect()
}

/// Rewrites an `hmtx` table into fully expanded form: one 4-byte `(advanceWidth, lsb)`
/// pair per glyph, so appended glyphs work without violating OpenType monotonicity rules.
fn expand_hmtx(orig: &[u8], num_h_metrics: u16, num_glyphs: u16) -> Vec<u8> {
    let num_h = num_h_metrics as usize;
    let num_g = num_glyphs as usize;
    if num_h >= num_g {
        return orig.to_vec();
    }

    let full_len = (num_h * 4).min(orig.len());
    let mut out = Vec::with_capacity(num_g * 4);
    out.extend_from_slice(&orig[..full_len]);

    let last_advance = if full_len >= 4 {
        u16::from_be_bytes([orig[full_len - 4], orig[full_len - 3]])
    } else {
        0
    };

    for i in num_h..num_g {
        let off = num_h * 4 + (i - num_h) * 2;
        let lsb = if off + 2 <= orig.len() {
            i16::from_be_bytes([orig[off], orig[off + 1]])
        } else {
            0
        };
        out.extend_from_slice(&last_advance.to_be_bytes());
        out.extend_from_slice(&lsb.to_be_bytes());
    }

    out
}

/// Discovers candidate base game fonts in project directories and Steam install paths.
pub fn scan_base_fonts(root: &Path) -> Vec<DiscoveredBaseFont> {
    let mut list = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    if let Ok(exe_p) = std::env::current_exe() {
        if let Some(exe_dir) = exe_p.parent() {
            let exe_migmix = exe_dir.join("migmix-1m-regular.ttf");
            if exe_migmix.is_file() {
                let canon = exe_migmix.canonicalize().unwrap_or_else(|_| exe_migmix.clone());
                if seen_paths.insert(canon) {
                    list.push(DiscoveredBaseFont {
                        name: "MigMix 1M (Tool Directory)".to_string(),
                        path: exe_migmix,
                        is_game_install: false,
                    });
                }
            }
        }
    }

    let local_candidates = [
        ("MigMix 1M (Rust-Tool)", root.join("Rust-Tool").join("migmix-1m-regular.ttf")),
        ("MigMix 1M (Local Project)", root.join("migmix-1m-regular.ttf")),
        ("MigMix 1M (Build-Font)", root.join("Build-Font").join("migmix-1m-regular.ttf")),
        ("DFRule71-OG (Build-Font)", root.join("Build-Font").join("DFRule71-OG.ttf")),
        ("DFRule71-OG (Local)", root.join("DFRule71-OG.ttf")),
    ];

    for (label, cand) in local_candidates {
        if cand.is_file() {
            let canon = cand.canonicalize().unwrap_or_else(|_| cand.clone());
            if seen_paths.insert(canon) {
                list.push(DiscoveredBaseFont {
                    name: label.to_string(),
                    path: cand,
                    is_game_install: false,
                });
            }
        }
    }

    if let Some(parent) = root.parent() {
        let parent_candidates = [
            ("MigMix 1M (Workspace Rust-Tool)", parent.join("Rust-Tool").join("migmix-1m-regular.ttf")),
            ("MigMix 1M (Workspace Root)", parent.join("migmix-1m-regular.ttf")),
        ];
        for (label, cand) in parent_candidates {
            if cand.is_file() {
                let canon = cand.canonicalize().unwrap_or_else(|_| cand.clone());
                if seen_paths.insert(canon) {
                    list.push(DiscoveredBaseFont {
                        name: label.to_string(),
                        path: cand,
                        is_game_install: false,
                    });
                }
            }
        }
    }

    let steam_candidates = [
        ("CLANNAD Steam Game Font (dat)", PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\dat\migmix-1m-regular.ttf")),
        ("CLANNAD Steam Game Font (root)", PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\migmix-1m-regular.ttf")),
        ("CLANNAD Steam Game Font (64-bit dat)", PathBuf::from(r"C:\Program Files\Steam\steamapps\common\CLANNAD\dat\migmix-1m-regular.ttf")),
        ("CLANNAD Steam DFRule71 Font", PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\DFRule71.ttf")),
        ("Clannad Thai Patch vn", PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\vn\Font\DFRule71.ttf")),
        ("Clannad Thai Patch vn (64-bit)", PathBuf::from(r"C:\Program Files\Steam\steamapps\common\CLANNAD\vn\Font\DFRule71.ttf")),
    ];

    for (label, cand) in steam_candidates {
        if cand.is_file() {
            let canon = cand.canonicalize().unwrap_or_else(|_| cand.clone());
            if seen_paths.insert(canon) {
                list.push(DiscoveredBaseFont {
                    name: label.to_string(),
                    path: cand,
                    is_game_install: true,
                });
            }
        }
    }

    list
}

/// Scans for Thai-capable fonts in project `Fonts/`, `Build-Font/`, and Windows `Fonts/`,
/// prioritizing `FukoFont-Regular.ttf` #1 and `FukoFont-Bold.ttf` #2.
pub fn scan_thai_fonts(root: &Path) -> Vec<DiscoveredFont> {
    let mut list = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    let mut search_dirs = Vec::new();
    search_dirs.push(root.join("Fonts"));
    if let Some(parent) = root.parent() {
        search_dirs.push(parent.join("Fonts"));
    }
    if let Ok(exe_p) = std::env::current_exe() {
        if let Some(exe_dir) = exe_p.parent() {
            search_dirs.push(exe_dir.join("Fonts"));
        }
    }
    search_dirs.push(root.join("Build-Font"));
    if let Some(parent) = root.parent() {
        search_dirs.push(parent.join("Build-Font"));
    }
    search_dirs.push(root.to_path_buf());
    search_dirs.push(root.join("Rust-Tool"));
    if let Some(parent) = root.parent() {
        search_dirs.push(parent.join("Rust-Tool"));
    }
    if let Ok(windir) = std::env::var("WINDIR") {
        search_dirs.push(PathBuf::from(windir).join("Fonts"));
    } else {
        search_dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
    }

    for dir in search_dirs {
        if !dir.is_dir() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let ext_lower = ext.to_ascii_lowercase();
                    if ext_lower == "ttf" || ext_lower == "otf" {
                        let canon = path.canonicalize().unwrap_or_else(|_| path.clone());
                        if !seen_paths.insert(canon) {
                            continue;
                        }
                        if let Ok(data) = fs::read(&path) {
                            if let Ok(face) = Face::parse(&data, 0) {
                                if face.glyph_index('ก').is_some() {
                                    let mut full_name = String::new();
                                    for name in face.names() {
                                        if name.name_id == ttf_parser::name_id::FULL_NAME {
                                            if let Some(s) = name.to_string() {
                                                full_name = s;
                                                break;
                                            }
                                        }
                                    }
                                    if full_name.is_empty() {
                                        for name in face.names() {
                                            if name.name_id == ttf_parser::name_id::FAMILY {
                                                if let Some(s) = name.to_string() {
                                                    full_name = s;
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                    if full_name.is_empty() {
                                        full_name = path
                                            .file_stem()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("Unknown")
                                            .to_string();
                                    }

                                    let is_bold = face.is_bold();
                                    list.push(DiscoveredFont {
                                        name: full_name,
                                        path: path.clone(),
                                        is_bold,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut top_fonts = Vec::new();
    let mut other_fonts = Vec::new();

    for f in list {
        let lower = f.name.to_ascii_lowercase();
        let path_lower = f.path.to_string_lossy().to_ascii_lowercase();
        let is_fuko = lower.contains("fuko") || path_lower.contains("fukofont");
        let is_in_project_fonts =
            path_lower.contains("\\fonts\\") && !path_lower.contains("\\windows\\fonts\\");
        if is_fuko
            && (lower.contains("regular")
                || path_lower.contains("regular")
                || (!f.is_bold
                    && !lower.contains("bold")
                    && !lower.contains("thin")
                    && !lower.contains("extrabold")))
        {
            top_fonts.push((0, f));
        } else if is_fuko
            && (lower.contains("bold") || path_lower.contains("bold"))
            && !lower.contains("extrabold")
            && !path_lower.contains("extrabold")
        {
            top_fonts.push((1, f));
        } else if is_fuko {
            top_fonts.push((2, f));
        } else if is_in_project_fonts {
            top_fonts.push((3, f));
        } else if lower.contains("sainaka") || path_lower.contains("sainaka") {
            top_fonts.push((4, f));
        } else if path_lower.ends_with("tahoma.ttf")
            || lower.contains("tahoma normal")
            || lower == "tahoma"
        {
            top_fonts.push((5, f));
        } else if path_lower.ends_with("tahomabd.ttf") || lower.contains("tahoma") {
            top_fonts.push((6, f));
        } else if lower.contains("leelawadee ui") && f.is_bold {
            top_fonts.push((7, f));
        } else if lower.contains("leelawadee ui") {
            top_fonts.push((8, f));
        } else if lower.contains("leelawadee") && f.is_bold {
            top_fonts.push((9, f));
        } else if lower.contains("leelawadee") {
            top_fonts.push((10, f));
        } else if lower.contains("noto") {
            top_fonts.push((11, f));
        } else {
            other_fonts.push(f);
        }
    }

    top_fonts.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    other_fonts.sort_by(|a, b| a.name.cmp(&b.name));
    let mut result: Vec<DiscoveredFont> = top_fonts.into_iter().map(|(_, f)| f).collect();
    result.extend(other_fonts);
    result
}

/// Locates `thai_pua_mapping.json` across workspace search paths.
pub fn find_smart_mapping_path(root: &Path) -> Result<PathBuf, FontError> {
    let mut candidates = vec![
        root.join("thai_pua_mapping.json"),
        root.join("assets").join("thai_pua_mapping.json"),
        root.join("Rust-Tool").join("thai_pua_mapping.json"),
        root.join("Rust-Tool-Standalone")
            .join("assets")
            .join("thai_pua_mapping.json"),
        root.join("src").join("thai_pua_mapping.json"),
        root.join("Build-Font").join("thai_pua_mapping.json"),
    ];

    if let Ok(exe_p) = std::env::current_exe() {
        if let Some(exe_dir) = exe_p.parent() {
            candidates.push(exe_dir.join("thai_pua_mapping.json"));
            candidates.push(exe_dir.join("assets").join("thai_pua_mapping.json"));
            candidates.push(exe_dir.join("..").join("thai_pua_mapping.json"));
        }
    }

    if let Some(parent) = root.parent() {
        candidates.push(parent.join("thai_pua_mapping.json"));
        candidates.push(parent.join("assets").join("thai_pua_mapping.json"));
        candidates.push(parent.join("Rust-Tool").join("thai_pua_mapping.json"));
        candidates.push(parent.join("Build-Font").join("thai_pua_mapping.json"));
        candidates.push(parent.join("src").join("thai_pua_mapping.json"));
    }

    for cand in candidates {
        if cand.is_file() {
            return Ok(cand);
        }
    }

    Err(FontError::Custom(
        "thai_pua_mapping.json not found in project paths".into(),
    ))
}

/// High-level function to patch a font file from disk, write the patched TTF, and update
/// `pua_advance_units` / `vwf_cell_units` when an explicit `mapping_path` is provided.
pub fn patch_font_file(
    base_font_path: &Path,
    thai_font_path: &Path,
    mapping_path: Option<&Path>,
    output_font_path: &Path,
    target_family_name: Option<&str>,
) -> Result<(), FontError> {
    let patcher = FontPatcher::from_files(base_font_path, thai_font_path)?;
    let (mapper, json_root) = if let Some(mp) = mapping_path {
        let json_str = fs::read_to_string(mp)?;
        let val: serde_json::Value = serde_json::from_str(&json_str)?;
        (ThaiPuaMapper::from_json_str(&json_str)?, Some(val))
    } else {
        (ThaiPuaMapper::global().clone(), None)
    };

    let mut clusters: Vec<(u32, &str)> = mapper
        .pua_to_cluster_map()
        .iter()
        .map(|(&ch, cl)| (ch as u32, cl.as_str()))
        .collect();
    clusters.sort_by_key(|(cp, _)| *cp);

    let out = patcher.patch_clusters_detailed(&clusters, target_family_name)?;

    if let Some(parent) = output_font_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(output_font_path, &out.bytes)?;

    if let (Some(mp), Some(mut root_val)) = (mapping_path, json_root) {
        if let Some(root_obj) = root_val.as_object_mut() {
            let mut adv_map = serde_json::Map::new();
            for (k, v) in &out.pua_advance_units {
                adv_map.insert(k.clone(), serde_json::Value::Number((*v).into()));
            }
            root_obj.insert(
                "pua_advance_units".to_string(),
                serde_json::Value::Object(adv_map),
            );
            root_obj.insert(
                "vwf_cell_units".to_string(),
                serde_json::Value::Number(out.vwf_cell_units.into()),
            );
            let updated_json = serde_json::to_string_pretty(&root_val)?;
            fs::write(mp, updated_json)?;
        }
    }

    Ok(())
}

/// Interactive selection for Base Game Font (handles single candidate or EOF cleanly).
pub fn select_base_font_interactive(
    root: &Path,
    explicit: Option<PathBuf>,
) -> Result<PathBuf, FontError> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p);
        }
        let cand = root.join(&p);
        if cand.is_file() {
            return Ok(cand);
        }
        return Err(FontError::Custom(format!(
            "Specified base font not found: {}",
            p.display()
        )));
    }

    let available = scan_base_fonts(root);
    if available.is_empty() {
        return Err(FontError::Custom(
            "No base game font (migmix-1m-regular.ttf / DFRule71-OG.ttf) found in project or Steam game directory."
                .into(),
        ));
    }

    if available.len() == 1 {
        let chosen = &available[0];
        let clean_path = chosen.path.display().to_string();
        let clean_path = clean_path.trim_start_matches(r"\\?\");
        println!("→ Using Base Game Font: {} ({})", chosen.name, clean_path);
        return Ok(chosen.path.clone());
    }

    println!("\nFound {} Base Game Font candidates:", available.len());
    for (i, f) in available.iter().enumerate() {
        let rec = if i == 0 { " [Recommended]" } else { "" };
        let clean_path = f.path.display().to_string();
        let clean_path = clean_path.trim_start_matches(r"\\?\");
        println!("  [{}] {}{rec}\n      → {}", i + 1, f.name, clean_path);
    }

    print!("\nSelect base font (1-{}) [Enter = 1]: ", available.len());
    let _ = io::stdout().flush();

    let mut input = String::new();
    match io::stdin().read_line(&mut input) {
        Ok(0) | Err(_) => {}
        Ok(_) => {
            let trimmed = input.trim();
            if trimmed.is_empty() {
                let chosen = &available[0];
                println!("→ Selected default [1]: {}", chosen.name);
                return Ok(chosen.path.clone());
            }
            if let Ok(choice) = trimmed.parse::<usize>() {
                if choice >= 1 && choice <= available.len() {
                    let chosen = &available[choice - 1];
                    println!("→ Selected [{}]: {}", choice, chosen.name);
                    return Ok(chosen.path.clone());
                }
            }
        }
    }

    let chosen = &available[0];
    println!("→ Defaulting to [1]: {}", chosen.name);
    Ok(chosen.path.clone())
}

/// Interactive selection for Thai Source Font (prioritizes `Fonts/FukoFont-Regular.ttf`).
pub fn select_thai_font_interactive(
    root: &Path,
    explicit: Option<PathBuf>,
) -> Result<PathBuf, FontError> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p);
        }
        let cand = root.join(&p);
        if cand.is_file() {
            return Ok(cand);
        }
        return Err(FontError::Custom(format!(
            "Specified Thai font not found: {}",
            p.display()
        )));
    }

    let available = scan_thai_fonts(root);
    if available.is_empty() {
        return Err(FontError::Custom(
            "No Thai-capable fonts found in project Fonts/, Build-Font/, or system Fonts directory."
                .into(),
        ));
    }

    println!("\nFound {} Thai fonts on system:", available.len());
    for (i, f) in available.iter().enumerate() {
        let rec = if i == 0 { " [Recommended]" } else { "" };
        let clean_path = f.path.display().to_string();
        let clean_path = clean_path.trim_start_matches(r"\\?\");
        println!("  [{}] {}{rec} ({})", i + 1, f.name, clean_path);
    }

    print!("\nSelect font (1-{}) [Enter = 1]: ", available.len());
    let _ = io::stdout().flush();

    let mut input = String::new();
    match io::stdin().read_line(&mut input) {
        Ok(0) | Err(_) => {}
        Ok(_) => {
            let trimmed = input.trim();
            if trimmed.is_empty() {
                let chosen = &available[0];
                println!("→ Selected default [1]: {}", chosen.name);
                return Ok(chosen.path.clone());
            }
            if let Ok(choice) = trimmed.parse::<usize>() {
                if choice >= 1 && choice <= available.len() {
                    let chosen = &available[choice - 1];
                    println!("→ Selected [{}]: {}", choice, chosen.name);
                    return Ok(chosen.path.clone());
                }
            }
        }
    }

    let chosen = &available[0];
    println!("→ Defaulting to [1]: {}", chosen.name);
    Ok(chosen.path.clone())
}

/// High-level font updater wrapper returning the updated mapping JSON path (if found on disk)
/// so callers can sync `thai_pua_mapping.json` to the game root.
pub fn update_font_interactive(
    root: &Path,
    font_in: Option<PathBuf>,
    font_out: PathBuf,
    font_name: &str,
    thai_font: Option<PathBuf>,
    interactive: bool,
) -> Result<Option<PathBuf>, FontError> {
    println!("============================================================");
    println!("  CLANNAD Thai Font Updater (Pure Rust Standalone Engine)");
    println!("============================================================");

    let resolve_explicit = |opt: Option<PathBuf>| -> Result<Option<PathBuf>, FontError> {
        if let Some(p) = opt {
            if p.is_file() {
                return Ok(Some(p));
            }
            let cand = root.join(&p);
            if cand.is_file() {
                return Ok(Some(cand));
            }
            return Err(FontError::Custom(format!(
                "Specified font not found: {}",
                p.display()
            )));
        }
        Ok(None)
    };

    let base_font_path = if interactive {
        select_base_font_interactive(root, font_in)?
    } else if let Some(p) = resolve_explicit(font_in)? {
        p
    } else {
        scan_base_fonts(root)
            .into_iter()
            .next()
            .map(|f| f.path)
            .ok_or_else(|| FontError::Custom("No base game font found.".into()))?
    };

    let thai_font_path = if interactive {
        select_thai_font_interactive(root, thai_font)?
    } else if let Some(p) = resolve_explicit(thai_font)? {
        p
    } else {
        scan_thai_fonts(root)
            .into_iter()
            .next()
            .map(|f| f.path)
            .ok_or_else(|| FontError::Custom("No Thai source font found.".into()))?
    };

    let output_font_path = if font_out.is_absolute() {
        font_out
    } else {
        root.join(&font_out)
    };

    let mapping_path = find_smart_mapping_path(root).ok();

    let clean_base = base_font_path.display().to_string();
    let clean_thai = thai_font_path.display().to_string();
    println!(
        "→ Using Base Game Font  : {}",
        clean_base.trim_start_matches(r"\\?\")
    );
    println!(
        "→ Using Thai Source Font: {}",
        clean_thai.trim_start_matches(r"\\?\")
    );
    if let Some(ref mp) = mapping_path {
        let clean_mp = mp.display().to_string();
        println!(
            "→ PUA Mapping Table     : {}",
            clean_mp.trim_start_matches(r"\\?\")
        );
    } else {
        println!("→ PUA Mapping Table     : (bundled embedded mapping)");
    }
    println!("→ Output Font           : {}", output_font_path.display());
    println!("→ Font Family Name      : {}", font_name);

    patch_font_file(
        &base_font_path,
        &thai_font_path,
        mapping_path.as_deref(),
        &output_font_path,
        Some(font_name),
    )?;

    Ok(mapping_path)
}
