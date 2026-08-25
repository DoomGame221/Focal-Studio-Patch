//! High-Level Vector Font Patcher Engine.
//!
//! Provides the end-to-end pipeline for taking a base Japanese TrueType font (e.g. `DFRule71-OG.ttf`
//! or `migmix-1m-regular.ttf`), shaping Thai clusters with `rustybuzz`, composing TrueType
//! vector glyphs, and injecting them into the PUA codepoint range (`0xE000..0xE430`) with
//! full CP932 Gaiji (`0xF040..0xF3FC`) compatibility.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use ttf_parser::Face;

use crate::font::builder::{build_complete_cmap, patch_name_table_family, SfntFont};
use crate::font::composer::{compose_cluster_glyph, UNIFORM_ADVANCE_WIDTH};
use crate::pua::ThaiPuaMapper;

/// Font patching errors.
#[derive(Debug)]
pub enum FontError {
    Io(std::io::Error),
    TtfParse(ttf_parser::FaceParsingError),
    Json(serde_json::Error),
    MissingTable(&'static str),
    InvalidTable(String),
    NoBaseFontFound,
    NoThaiFontFound,
    Custom(String),
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::TtfParse(e) => write!(f, "TTF parser error: {e}"),
            Self::Json(e) => write!(f, "JSON mapping error: {e}"),
            Self::MissingTable(name) => write!(f, "Required TTF table '{name}' is missing"),
            Self::InvalidTable(msg) => write!(f, "Invalid TTF table data: {msg}"),
            Self::NoBaseFontFound => write!(f, "No base game font found"),
            Self::NoThaiFontFound => write!(f, "No Thai source font found"),
            Self::Custom(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for FontError {}

impl From<std::io::Error> for FontError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<ttf_parser::FaceParsingError> for FontError {
    fn from(e: ttf_parser::FaceParsingError) -> Self {
        Self::TtfParse(e)
    }
}

impl From<serde_json::Error> for FontError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

/// High-level Font Patcher engine.
pub struct FontPatcher {
    pub base_font_data: Vec<u8>,
    pub thai_font_data: Vec<u8>,
}

impl FontPatcher {
    /// Creates a new `FontPatcher` from base font bytes and Thai font bytes.
    pub fn new(base_font_data: Vec<u8>, thai_font_data: Vec<u8>) -> Result<Self, FontError> {
        // Validate both fonts can be parsed by ttf-parser
        Face::parse(&base_font_data, 0)?;
        Face::parse(&thai_font_data, 0)?;
        Ok(Self {
            base_font_data,
            thai_font_data,
        })
    }

    /// Creates a `FontPatcher` by reading font files from disk.
    pub fn from_files(base_path: &Path, thai_path: &Path) -> Result<Self, FontError> {
        let base_data = fs::read(base_path)?;
        let thai_data = fs::read(thai_path)?;
        Self::new(base_data, thai_data)
    }

    /// Patches the base font with a slice of `(pua_codepoint, cluster_string)` entries.
    pub fn patch_clusters(
        &self,
        clusters: &[(u32, &str)],
        target_family_name: Option<&str>,
    ) -> Result<Vec<u8>, FontError> {
        let base_face = Face::parse(&self.base_font_data, 0)?;
        let thai_face = Face::parse(&self.thai_font_data, 0)?;

        // 1. Extract existing Unicode cmap from base font
        let mut existing_unicode_cmap = BTreeMap::new();
        if let Some(cmap) = base_face.tables().cmap {
            for sub in cmap.subtables {
                if sub.is_unicode() {
                    sub.codepoints(|cp| {
                        if let Some(gid) = sub.glyph_index(cp) {
                            existing_unicode_cmap.insert(cp, gid.0);
                        }
                    });
                    break;
                }
            }
        }

        // 2. Parse SFNT table structure
        let mut sfnt = SfntFont::parse(&self.base_font_data)?;
        let orig_loca_bytes = sfnt.tables.get(b"loca").ok_or(FontError::MissingTable("loca"))?.clone();
        let orig_glyf_bytes = sfnt.tables.get(b"glyf").ok_or(FontError::MissingTable("glyf"))?.clone();
        let orig_hmtx_bytes = sfnt.tables.get(b"hmtx").ok_or(FontError::MissingTable("hmtx"))?.clone();
        let orig_head_bytes = sfnt.tables.get(b"head").ok_or(FontError::MissingTable("head"))?.clone();
        let orig_num_glyphs = base_face.number_of_glyphs();
        let is_short_loca = if orig_head_bytes.len() >= 52 {
            u16::from_be_bytes([orig_head_bytes[50], orig_head_bytes[51]]) == 0
        } else {
            false
        };

        // Decode original loca offsets
        let mut loca_offsets = Vec::with_capacity((orig_num_glyphs as usize) + 1 + clusters.len());
        if is_short_loca {
            for i in 0..orig_num_glyphs as usize {
                if (i * 2) + 2 <= orig_loca_bytes.len() {
                    let off16 = u16::from_be_bytes([orig_loca_bytes[i * 2], orig_loca_bytes[i * 2 + 1]]);
                    loca_offsets.push((off16 as u32) * 2);
                } else {
                    return Err(FontError::InvalidTable("Short loca table truncated".into()));
                }
            }
        } else {
            for i in 0..orig_num_glyphs as usize {
                if (i * 4) + 4 <= orig_loca_bytes.len() {
                    let off32 = u32::from_be_bytes([
                        orig_loca_bytes[i * 4],
                        orig_loca_bytes[i * 4 + 1],
                        orig_loca_bytes[i * 4 + 2],
                        orig_loca_bytes[i * 4 + 3],
                    ]);
                    loca_offsets.push(off32);
                } else {
                    return Err(FontError::InvalidTable("Long loca table truncated".into()));
                }
            }
        }

        let mut new_glyf_bytes = orig_glyf_bytes;
        let mut new_hmtx_bytes = orig_hmtx_bytes;
        let mut new_pua_cmap = BTreeMap::new();

        let mut sorted_clusters: Vec<(u32, &str)> = clusters.to_vec();
        sorted_clusters.sort_by_key(|k| k.0);

        let mut next_gid = orig_num_glyphs;

        for &(pua_cp, cluster_str) in &sorted_clusters {
            let gid = next_gid;
            next_gid += 1;
            new_pua_cmap.insert(pua_cp, gid);

            if let Some(comp_glyph) = compose_cluster_glyph(
                cluster_str,
                &thai_face,
                &self.thai_font_data,
                base_face.units_per_em(),
                1.0,
            ) {
                let cur_offset = new_glyf_bytes.len() as u32;
                loca_offsets.push(cur_offset);
                new_glyf_bytes.extend_from_slice(&comp_glyph.raw_glyf_data);

                new_hmtx_bytes.extend_from_slice(&comp_glyph.advance_width.to_be_bytes());
                new_hmtx_bytes.extend_from_slice(&comp_glyph.lsb.to_be_bytes());
            } else {
                // Empty glyph fallback
                let cur_offset = new_glyf_bytes.len() as u32;
                loca_offsets.push(cur_offset);
                new_hmtx_bytes.extend_from_slice(&UNIFORM_ADVANCE_WIDTH.to_be_bytes());
                new_hmtx_bytes.extend_from_slice(&25i16.to_be_bytes());
            }
        }

        // Final offset for loca table
        loca_offsets.push(new_glyf_bytes.len() as u32);

        let new_total_glyphs = next_gid;

        // Build new 32-bit loca table bytes (Format 1 - 32 bit offsets)
        let mut new_loca_bytes = Vec::with_capacity(loca_offsets.len() * 4);
        for off in &loca_offsets {
            new_loca_bytes.extend_from_slice(&off.to_be_bytes());
        }

        // Update maxp table (numGlyphs at offset 4)
        let mut maxp_bytes = sfnt.tables.get(b"maxp").ok_or(FontError::MissingTable("maxp"))?.clone();
        if maxp_bytes.len() >= 6 {
            maxp_bytes[4..6].copy_from_slice(&new_total_glyphs.to_be_bytes());
        }

        // Update hhea table (numberOfHMetrics at offset 34)
        let mut hhea_bytes = sfnt.tables.get(b"hhea").ok_or(FontError::MissingTable("hhea"))?.clone();
        if hhea_bytes.len() >= 36 {
            hhea_bytes[34..36].copy_from_slice(&new_total_glyphs.to_be_bytes());
        }

        // Update head table (indexToLocFormat = 1 at offset 50)
        let mut head_bytes = sfnt.tables.get(b"head").ok_or(FontError::MissingTable("head"))?.clone();
        if head_bytes.len() >= 52 {
            head_bytes[50..52].copy_from_slice(&1u16.to_be_bytes());
        }

        // Build complete cmap table
        let new_cmap_bytes = build_complete_cmap(&existing_unicode_cmap, &new_pua_cmap);

        // Update name table family name
        let family_name = target_family_name.unwrap_or("DFRuLei-W7");
        let new_name_bytes = if let Some(orig_name) = sfnt.tables.get(b"name") {
            patch_name_table_family(orig_name, family_name)
        } else {
            crate::font::builder::build_name_table(family_name)
        };

        // Insert modified tables into SFNT
        sfnt.tables.insert(*b"glyf", new_glyf_bytes);
        sfnt.tables.insert(*b"loca", new_loca_bytes);
        sfnt.tables.insert(*b"hmtx", new_hmtx_bytes);
        sfnt.tables.insert(*b"maxp", maxp_bytes);
        sfnt.tables.insert(*b"hhea", hhea_bytes);
        sfnt.tables.insert(*b"head", head_bytes);
        sfnt.tables.insert(*b"cmap", new_cmap_bytes);
        sfnt.tables.insert(*b"name", new_name_bytes);

        let output_bytes = sfnt.write_to_bytes()?;
        Ok(output_bytes)
    }

    /// Patches font from a `ThaiPuaMapper` instance.
    pub fn patch_from_mapper(
        &self,
        mapper: &ThaiPuaMapper,
        target_family_name: Option<&str>,
    ) -> Result<Vec<u8>, FontError> {
        let mut clusters = Vec::with_capacity(mapper.len());
        // Map codepoints 0xE000..0xE430
        for cp in crate::pua::PUA_START..=crate::pua::PUA_END {
            if let Some(c) = char::from_u32(cp) {
                if let Some(cl_str) = mapper.map_pua_to_cluster(c) {
                    clusters.push((cp, cl_str));
                }
            }
        }
        self.patch_clusters(&clusters, target_family_name)
    }

    /// Patches font from a `thai_pua_mapping.json` string.
    pub fn patch_from_json(
        &self,
        json_str: &str,
        target_family_name: Option<&str>,
    ) -> Result<Vec<u8>, FontError> {
        let value: serde_json::Value = serde_json::from_str(json_str)?;
        let p2c = value
            .get("pua_to_cluster")
            .and_then(|v| v.as_object())
            .ok_or_else(|| FontError::Custom("Missing 'pua_to_cluster' object in JSON".into()))?;

        let mut clusters = Vec::with_capacity(p2c.len());
        for (pua_str, cluster_val) in p2c {
            let hex_str = pua_str.trim_start_matches("0x").trim_start_matches("0X");
            if let Ok(cp) = u32::from_str_radix(hex_str, 16) {
                if let Some(cl_str) = cluster_val.as_str() {
                    clusters.push((cp, cl_str));
                }
            }
        }

        self.patch_clusters(&clusters, target_family_name)
    }
}

/// Discovered font descriptor for candidate base game fonts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredBaseFont {
    pub name: String,
    pub path: PathBuf,
    pub is_game_install: bool,
}

/// Discovered font descriptor for candidate Thai source fonts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFont {
    pub name: String,
    pub path: PathBuf,
    pub is_bold: bool,
}

/// Scans candidate Base Game Fonts in project paths and Steam install directories.
pub fn scan_base_fonts(root: &Path) -> Vec<DiscoveredBaseFont> {
    let mut list = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    let local_candidates = [
        ("MigMix 1M (Local Project)", root.join("migmix-1m-regular.ttf")),
        ("MigMix 1M (Rust-Tool)", root.join("Rust-Tool").join("migmix-1m-regular.ttf")),
        ("MigMix 1M (Build-Font)", root.join("Build-Font").join("migmix-1m-regular.ttf")),
        ("DFRule71 OG (Local Project)", root.join("DFRule71-OG.ttf")),
        ("DFRule71 OG (Build-Font)", root.join("Build-Font").join("DFRule71-OG.ttf")),
    ];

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

    let steam_candidates = [
        ("CLANNAD Steam Game Font (dat)", PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\dat\migmix-1m-regular.ttf")),
        ("CLANNAD Steam Game Font (root)", PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\migmix-1m-regular.ttf")),
        ("CLANNAD Steam Game Font (64-bit dat)", PathBuf::from(r"C:\Program Files\Steam\steamapps\common\CLANNAD\dat\migmix-1m-regular.ttf")),
        ("CLANNAD Steam DFRule71 Font", PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\DFRule71.ttf")),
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

/// Scans for Thai-capable fonts in Windows font directory and project folders.
pub fn scan_thai_fonts(root: &Path) -> Vec<DiscoveredFont> {
    let mut list = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    let mut search_dirs = Vec::new();
    if let Ok(windir) = std::env::var("WINDIR") {
        search_dirs.push(PathBuf::from(windir).join("Fonts"));
    } else {
        search_dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
    }

    search_dirs.push(root.join("Build-Font"));
    search_dirs.push(root.to_path_buf());
    if let Some(parent) = root.parent() {
        search_dirs.push(parent.join("Build-Font"));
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
                        if !seen_paths.insert(path.clone()) {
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

    list
}

/// Locates `thai_pua_mapping.json` across workspace search paths.
pub fn find_smart_mapping_path(root: &Path) -> Result<PathBuf, FontError> {
    let candidates = [
        root.join("thai_pua_mapping.json"),
        root.join("Rust-Tool").join("thai_pua_mapping.json"),
        root.join("src").join("thai_pua_mapping.json"),
        root.join("Build-Font").join("thai_pua_mapping.json"),
    ];

    for cand in candidates {
        if cand.is_file() {
            return Ok(cand);
        }
    }

    if let Some(parent) = root.parent() {
        let parent_candidates = [
            parent.join("thai_pua_mapping.json"),
            parent.join("Rust-Tool").join("thai_pua_mapping.json"),
            parent.join("Build-Font").join("thai_pua_mapping.json"),
            parent.join("src").join("thai_pua_mapping.json"),
        ];
        for cand in parent_candidates {
            if cand.is_file() {
                return Ok(cand);
            }
        }
    }

    Err(FontError::Custom(
        "thai_pua_mapping.json not found in project paths".into(),
    ))
}

/// High-level function to patch a font file from disk and write output.
pub fn patch_font_file(
    base_font_path: &Path,
    thai_font_path: &Path,
    mapping_path: Option<&Path>,
    output_font_path: &Path,
    target_family_name: Option<&str>,
) -> Result<(), FontError> {
    let patcher = FontPatcher::from_files(base_font_path, thai_font_path)?;
    let patched_bytes = if let Some(mp) = mapping_path {
        let json_str = fs::read_to_string(mp)?;
        patcher.patch_from_json(&json_str, target_family_name)?
    } else {
        let mapper = ThaiPuaMapper::global();
        patcher.patch_from_mapper(mapper, target_family_name)?
    };

    if let Some(parent) = output_font_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(output_font_path, patched_bytes)?;
    Ok(())
}
