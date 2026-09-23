use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use ttf_parser::Face;

use crate::ttf_builder::{build_complete_cmap, SfntFont};
use crate::ttf_glyph_composer::{calibrate_scale, compose_cluster_glyph};

pub struct DiscoveredFont {
    pub name: String,
    pub path: PathBuf,
    pub is_bold: bool,
}

pub struct DiscoveredBaseFont {
    pub name: String,
    pub path: PathBuf,
    pub is_game_install: bool,
}

/// Discovers candidate Base Game Fonts in project paths and Steam install directories.
pub fn scan_base_fonts(root: &Path) -> Vec<DiscoveredBaseFont> {
    let mut list = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    // 1. Local Project Candidates (優先)
    let local_candidates = [
        ("MigMix 1M (Rust-Tool)", root.join("Rust-Tool").join("migmix-1m-regular.ttf")),
        ("MigMix 1M (Local Project)", root.join("migmix-1m-regular.ttf")),
        ("MigMix 1M (Build-Font)", root.join("Build-Font").join("migmix-1m-regular.ttf")),
        ("MigMix 1M (Game Files Dat)", root.join("v2.8_final_resolved_all_align_and_tofu").join("game_files").join("dat").join("migmix-1m-regular.ttf")),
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

    // 2. Steam Game Install Candidates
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

/// Interactive selection for Base Game Font
pub fn select_base_font_interactive(root: &Path, explicit: Option<PathBuf>) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p);
        }
        let cand = root.join(&p);
        if cand.is_file() {
            return Ok(cand);
        }
    }

    let available = scan_base_fonts(root);
    if available.is_empty() {
        return Err("No base game font (migmix-1m-regular.ttf / DFRule71-OG.ttf) found in project or Steam game directory.".into());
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
    if io::stdin().read_line(&mut input).is_ok() {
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

    let chosen = &available[0];
    println!("→ Defaulting to [1]: {}", chosen.name);
    Ok(chosen.path.clone())
}

/// Smart search for thai_pua_mapping.json across root, src, parent, Build-Font, tool dirs
pub fn find_smart_mapping_path(root: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut candidates = vec![
        root.join("thai_pua_mapping.json"),
        root.join("Rust-Tool").join("thai_pua_mapping.json"),
        root.join("src").join("thai_pua_mapping.json"),
        root.join("Build-Font").join("thai_pua_mapping.json"),
    ];

    if let Ok(exe_p) = std::env::current_exe() {
        if let Some(exe_dir) = exe_p.parent() {
            candidates.push(exe_dir.join("thai_pua_mapping.json"));
            candidates.push(exe_dir.join("..").join("thai_pua_mapping.json"));
            candidates.push(exe_dir.join("..").join("..").join("thai_pua_mapping.json"));
        }
    }

    if let Some(parent) = root.parent() {
        candidates.push(parent.join("thai_pua_mapping.json"));
        candidates.push(parent.join("Rust-Tool").join("thai_pua_mapping.json"));
        candidates.push(parent.join("Build-Font").join("thai_pua_mapping.json"));
        candidates.push(parent.join("src").join("thai_pua_mapping.json"));
    }

    for cand in candidates {
        if cand.is_file() {
            return Ok(cand);
        }
    }

    // Recursive search up to 3 levels
    fn search_recursive(dir: &Path, depth: usize) -> Option<PathBuf> {
        if depth == 0 { return None; }
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && p.file_name().and_then(|n| n.to_str()) == Some("thai_pua_mapping.json") {
                    return Some(p);
                } else if p.is_dir() {
                    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if !name.starts_with('.') && !name.eq_ignore_ascii_case("target") {
                        if let Some(found) = search_recursive(&p, depth - 1) {
                            return Some(found);
                        }
                    }
                }
            }
        }
        None
    }

    if let Some(found) = search_recursive(root, 3) {
        return Ok(found);
    }
    if let Some(parent) = root.parent() {
        if let Some(found) = search_recursive(parent, 3) {
            return Ok(found);
        }
    }

    Err("thai_pua_mapping.json not found in project or system path".into())
}

/// Scans for Thai-capable fonts in Windows font directory and project folder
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
                                // Check if font supports Thai 'ก' (0x0E01)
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
                                        full_name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Unknown").to_string();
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

    // Filter and sort
    let mut top_fonts = Vec::new();
    let mut other_fonts = Vec::new();

    for f in list {
        let lower = f.name.to_ascii_lowercase();
        let path_lower = f.path.to_string_lossy().to_ascii_lowercase();
        if path_lower.ends_with("tahoma.ttf") || lower.contains("tahoma normal") || lower == "tahoma" {
            top_fonts.push((0, f));
        } else if path_lower.ends_with("tahomabd.ttf") || lower.contains("tahoma") {
            top_fonts.push((1, f));
        } else if lower.contains("leelawadee ui") && f.is_bold {
            top_fonts.push((2, f));
        } else if lower.contains("leelawadee ui") {
            top_fonts.push((3, f));
        } else if lower.contains("leelawadee") && f.is_bold {
            top_fonts.push((4, f));
        } else if lower.contains("leelawadee") {
            top_fonts.push((5, f));
        } else if lower.contains("noto") {
            top_fonts.push((6, f));
        } else if lower.contains("sainaka") {
            top_fonts.push((7, f));
        } else {
            other_fonts.push(f);
        }
    }

    top_fonts.sort_by_key(|k| k.0);
    let mut result: Vec<DiscoveredFont> = top_fonts.into_iter().map(|(_, f)| f).collect();
    if result.is_empty() {
        result.extend(other_fonts);
    }
    result
}

pub fn select_thai_font_interactive(root: &Path, explicit: Option<PathBuf>) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(p) = explicit {
        if p.is_file() {
            return Ok(p);
        }
        let cand = root.join(&p);
        if cand.is_file() {
            return Ok(cand);
        }
        return Err(format!("Specified Thai font not found: {}", p.display()).into());
    }

    let available = scan_thai_fonts(root);
    if available.is_empty() {
        return Err("No Thai-capable fonts found in system Fonts directory or Build-Font.".into());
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
    if io::stdin().read_line(&mut input).is_ok() {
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

    let chosen = &available[0];
    println!("→ Defaulting to [1]: {}", chosen.name);
    Ok(chosen.path.clone())
}

pub fn update_font(
    root: &Path,
    font_in: Option<PathBuf>,
    font_out: PathBuf,
    _font_name: &str,
    thai_font: Option<PathBuf>,
    _render_scale_x: f64,
    _render_scale_y: f64,
    _adv_scale: f64,
) -> Result<(), Box<dyn std::error::Error>> {
    println!("============================================================");
    println!("  CLANNAD Thai Font Updater (Native Pure Rust Engine)");
    println!("============================================================");

    // 1. Select Base Game Font FIRST (interactively if multiple exist)
    let base_font_path = select_base_font_interactive(root, font_in)?;
    let clean_base_path = base_font_path.display().to_string();
    let clean_base_path = clean_base_path.trim_start_matches(r"\\?\");
    println!("→ Using Base Game Font  : {}", clean_base_path);

    // 2. Select Thai Font
    let thai_font_path = select_thai_font_interactive(root, thai_font)?;
    let clean_thai_path = thai_font_path.display().to_string();
    let clean_thai_path = clean_thai_path.trim_start_matches(r"\\?\");
    println!("→ Using Thai Source Font: {}", clean_thai_path);

    // 3. Resolve Output Font
    let output_font_path = if font_out.is_absolute() {
        font_out
    } else {
        root.join(&font_out)
    };

    // 4. Resolve thai_pua_mapping.json smartly
    let mapping_path = find_smart_mapping_path(root)?;
    let clean_mapping_path = mapping_path.display().to_string();
    let clean_mapping_path = clean_mapping_path.trim_start_matches(r"\\?\");
    println!("→ PUA Mapping Table     : {}", clean_mapping_path);

    let base_bytes = fs::read(&base_font_path)?;
    let thai_bytes = fs::read(&thai_font_path)?;
    let mapping_json: serde_json::Value = serde_json::from_str(&fs::read_to_string(&mapping_path)?)?;

    let base_face = Face::parse(&base_bytes, 0)?;
    let thai_face = Face::parse(&thai_bytes, 0)?;

    println!("→ Generating Thai PUA glyphs (Pure Rust Vector Pipeline)...");

    // Extract Unicode mappings from base font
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

    let mut sfnt = SfntFont::parse(&base_bytes)?;
    let orig_loca_bytes = sfnt.tables.get(b"loca").ok_or("loca table missing")?.clone();
    let orig_glyf_bytes = sfnt.tables.get(b"glyf").ok_or("glyf table missing")?.clone();
    let orig_hmtx_bytes = sfnt.tables.get(b"hmtx").ok_or("hmtx table missing")?.clone();
    let orig_num_glyphs = base_face.number_of_glyphs();

    let p2c = mapping_json["pua_to_cluster"].as_object().ok_or("Invalid pua_to_cluster")?;
    println!("  → Loaded {} Thai clusters from mapping", p2c.len());

    // Different Thai source fonts draw their letterforms at very different
    // proportions of their own em-square (see calibrate_scale's doc comment)
    // - measure this once for the chosen font and correct for it, so
    // swapping the Thai source font doesn't also silently change the
    // in-game apparent text size the way it did going Tahoma -> Sainaka
    // Bold (2026-09-11: user-reported "text got very small").
    let scale_calibration = calibrate_scale(&thai_face);
    println!("  → Size calibration vs. reference (Tahoma-scale): {scale_calibration:.3}x");

    // Decode original loca offsets (format 1 - 32 bit): keep entries 0..orig_num_glyphs
    let mut loca_offsets = Vec::with_capacity((orig_num_glyphs as usize) + 1 + p2c.len());
    for i in 0..orig_num_glyphs as usize {
        let off = u32::from_be_bytes([
            orig_loca_bytes[i * 4],
            orig_loca_bytes[i * 4 + 1],
            orig_loca_bytes[i * 4 + 2],
            orig_loca_bytes[i * 4 + 3],
        ]);
        loca_offsets.push(off);
    }

    let mut new_glyf_bytes = orig_glyf_bytes;
    // hmtx supports a compressed form: only the first `numberOfHMetrics`
    // glyphs store a full (advanceWidth, lsb) pair; every glyph after that
    // stores an lsb alone and reuses the last full entry's advance. Below we
    // set hhea.numberOfHMetrics = new_total_glyphs (each composed PUA glyph
    // needs its own advance), which declares a FULLY EXPANDED table - so the
    // base font's compressed tail has to be expanded to match, or the table
    // ends up shorter than its own header promises and Windows rejects the
    // entire font container: AddFontResourceExW returns 0, the game falls
    // back to a font with no PUA glyphs, and every Thai line renders as tofu.
    // 2026-09-23: this is the root cause of the font-rejection bug that had
    // blocked all font regeneration since 2026-09-18. It only shows up with
    // base fonts whose hmtx actually uses the compressed tail - the game's
    // own dat/migmix-1m-regular.ttf does (145 shared-advance glyphs, 290
    // bytes short), while the Rust-Tool/ copy does not, which is the entire
    // reason fonts built from the latter kept working and masked the bug.
    let base_num_h_metrics = {
        let hhea = sfnt.tables.get(b"hhea").ok_or("hhea table missing")?;
        u16::from_be_bytes([hhea[34], hhea[35]])
    };
    let mut new_hmtx_bytes = expand_hmtx(&orig_hmtx_bytes, base_num_h_metrics, orig_num_glyphs);
    let mut new_pua_cmap = BTreeMap::new();
    // Track the tallest/lowest point any composed PUA glyph actually
    // reaches, starting from the base font's own already-correct bounds.
    // Thai double-stacked marks (e.g. "นี้", "ที่") legitimately need more
    // vertical room than a typical Latin/CJK glyph set was designed for -
    // 2026-09-11: found that a specific cluster's actual yMax (up to 1454)
    // was exceeding the base font's declared head.yMax/hhea.ascent (1075,
    // inherited unchanged from the base font, never re-validated after
    // adding taller PUA glyphs on top), which can make GDI/the game engine
    // misjudge line height or vertical placement for exactly the tallest
    // glyphs - reported in-game as a stacked-mark cluster's base consonant
    // appearing to "sink" relative to its neighbors on the same line.
    let base_head_bytes = sfnt.tables.get(b"head").ok_or("head table missing")?.clone();
    let mut overall_y_max = i16::from_be_bytes([base_head_bytes[42], base_head_bytes[43]]);
    let mut overall_y_min = i16::from_be_bytes([base_head_bytes[38], base_head_bytes[39]]);

    // Sort by PUA codepoint
    let mut sorted_pua: Vec<(u32, String)> = Vec::new();
    for (pua_str, cluster_val) in p2c {
        let hex_str = pua_str.trim_start_matches("0x").trim_start_matches("0X");
        if let Ok(cp) = u32::from_str_radix(hex_str, 16) {
            if let Some(cl_str) = cluster_val.as_str() {
                sorted_pua.push((cp, cl_str.to_string()));
            }
        }
    }
    sorted_pua.sort_by_key(|k| k.0);

    let mut next_gid = orig_num_glyphs;

    for (pua_cp, cluster_str) in &sorted_pua {
        let gid = next_gid;
        next_gid += 1;
        new_pua_cmap.insert(*pua_cp, gid);

        if let Some(comp_glyph) = compose_cluster_glyph(
            cluster_str,
            &thai_face,
            &thai_bytes,
            base_face.units_per_em(),
            scale_calibration,
        ) {
            let cur_offset = new_glyf_bytes.len() as u32;
            loca_offsets.push(cur_offset);
            new_glyf_bytes.extend_from_slice(&comp_glyph.raw_glyf_data);

            new_hmtx_bytes.extend_from_slice(&comp_glyph.advance_width.to_be_bytes());
            new_hmtx_bytes.extend_from_slice(&comp_glyph.lsb.to_be_bytes());
            overall_y_max = overall_y_max.max(comp_glyph.y_max);
            overall_y_min = overall_y_min.min(comp_glyph.y_min);
        } else {
            let cur_offset = new_glyf_bytes.len() as u32;
            loca_offsets.push(cur_offset);
            new_hmtx_bytes.extend_from_slice(&667u16.to_be_bytes());
            new_hmtx_bytes.extend_from_slice(&25i16.to_be_bytes());
        }
    }

    // Final offset for loca table
    loca_offsets.push(new_glyf_bytes.len() as u32);

    let new_total_glyphs = next_gid;
    println!("  → Total glyphs: {} (+{} Thai PUA)", new_total_glyphs, p2c.len());
    println!("  → Font bounding box widened to y=[{overall_y_min}, {overall_y_max}] to fit the tallest composed glyph");

    // Build new loca table bytes (format 1 - 32 bit offsets)
    let mut new_loca_bytes = Vec::with_capacity(loca_offsets.len() * 4);
    for off in &loca_offsets {
        new_loca_bytes.extend_from_slice(&off.to_be_bytes());
    }

    // Update maxp table (numGlyphs at offset 4)
    let mut maxp_bytes = sfnt.tables.get(b"maxp").ok_or("maxp table missing")?.clone();
    maxp_bytes[4..6].copy_from_slice(&new_total_glyphs.to_be_bytes());

    // Update hhea table (numberOfHMetrics at offset 34)
    let mut hhea_bytes = sfnt.tables.get(b"hhea").ok_or("hhea table missing")?.clone();
    hhea_bytes[34..36].copy_from_slice(&new_total_glyphs.to_be_bytes());
    // Keep ascent/descent (offsets 4/6) consistent with head's widened
    // yMax/yMin above - most text-layout line-height calculations read
    // hhea's ascent/descent rather than head's box, so both need to agree.
    if overall_y_max > hhea_bytes.get(4..6).map_or(0, |b| i16::from_be_bytes([b[0], b[1]])) {
        hhea_bytes[4..6].copy_from_slice(&overall_y_max.to_be_bytes());
    }
    if overall_y_min
        < hhea_bytes
            .get(6..8)
            .map_or(0, |b| i16::from_be_bytes([b[0], b[1]]))
    {
        hhea_bytes[6..8].copy_from_slice(&overall_y_min.to_be_bytes());
    }

    // Update head table (indexToLocFormat = 1 at offset 50)
    let mut head_bytes = sfnt.tables.get(b"head").ok_or("head table missing")?.clone();
    head_bytes[50..52].copy_from_slice(&1u16.to_be_bytes());
    // Widen the font's declared bounding box (yMin at offset 38, yMax at
    // offset 42) if any composed PUA glyph exceeded the base font's own
    // original bounds - see the comment above overall_y_max's declaration
    // for why this matters (a font whose declared box is smaller than its
    // tallest actual glyph can render/position that glyph incorrectly).
    // Only ever widens, never shrinks the base font's own original bounds.
    head_bytes[38..40].copy_from_slice(&overall_y_min.to_be_bytes());
    head_bytes[42..44].copy_from_slice(&overall_y_max.to_be_bytes());

    // OS/2 usWinAscent (offset 74) / usWinDescent (offset 76) are what GDI
    // actually derives TEXTMETRIC's tmAscent/tmDescent from - NOT hhea's
    // ascent/descent, and not head's bounding box. Measured directly
    // (2026-09-23): a font carrying hhea.ascent=1454 but usWinAscent=1075
    // still reports tmAscent=28 at lfHeight=36, i.e. 1075's worth of room,
    // so the two widenings above are invisible to GDI on their own. Leaving
    // usWinAscent at the base font's Japanese-oriented 1075 while composed
    // Thai clusters reach 1454 means the engine lays every line out with
    // ~26% less headroom than the tallest glyphs need, which is what makes a
    // double-stacked-mark cluster's base consonant appear to sink below its
    // neighbours. usWinDescent is unsigned and stores a positive magnitude.
    let mut os2_bytes = sfnt.tables.get(b"OS/2").ok_or("OS/2 table missing")?.clone();
    if os2_bytes.len() >= 78 {
        let win_ascent = u16::from_be_bytes([os2_bytes[74], os2_bytes[75]]);
        let win_descent = u16::from_be_bytes([os2_bytes[76], os2_bytes[77]]);
        let needed_ascent = overall_y_max.max(0) as u16;
        let needed_descent = overall_y_min.unsigned_abs();
        if needed_ascent > win_ascent {
            os2_bytes[74..76].copy_from_slice(&needed_ascent.to_be_bytes());
        }
        if needed_descent > win_descent {
            os2_bytes[76..78].copy_from_slice(&needed_descent.to_be_bytes());
        }
        println!(
            "  → OS/2 winAscent {} -> {}, winDescent {} -> {} (GDI line-height source)",
            win_ascent,
            needed_ascent.max(win_ascent),
            win_descent,
            needed_descent.max(win_descent)
        );
    }

    // Build complete cmap table
    let new_cmap_bytes = build_complete_cmap(&existing_unicode_cmap, &new_pua_cmap);

    // Update name table family name to DFRuLei-W7 for 100% RealLive engine compatibility
    let orig_name_bytes = sfnt.tables.get(b"name").ok_or("name table missing")?.clone();
    let new_name_bytes = crate::ttf_builder::patch_name_table_family(&orig_name_bytes, "DFRuLei-W7");

    // Insert modified tables into SFNT (with DFRuLei-W7 name records for full GDI & RealLive engine compatibility)
    sfnt.tables.insert(*b"glyf", new_glyf_bytes);
    sfnt.tables.insert(*b"loca", new_loca_bytes);
    sfnt.tables.insert(*b"hmtx", new_hmtx_bytes);
    sfnt.tables.insert(*b"maxp", maxp_bytes);
    sfnt.tables.insert(*b"hhea", hhea_bytes);
    sfnt.tables.insert(*b"head", head_bytes);
    sfnt.tables.insert(*b"OS/2", os2_bytes);
    sfnt.tables.insert(*b"cmap", new_cmap_bytes);
    sfnt.tables.insert(*b"name", new_name_bytes);

    let output_bytes = sfnt.write_to_bytes()?;
    fs::write(&output_font_path, &output_bytes)?;

    println!("✓ Patched font created: {}", output_font_path.display());
    println!("============================================================");

    Ok(())
}

/// Rewrite an `hmtx` table into its fully expanded form: one 4-byte
/// (advanceWidth, lsb) pair for every glyph. Glyphs past the base font's
/// `numberOfHMetrics` only store a 2-byte lsb and share the last full entry's
/// advance; they are re-emitted with that advance written out explicitly.
/// See the call site for why a partially compressed table is fatal here.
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

// 2026-09-11: a mandatory Python/fontTools post-process step
// (`relaunder_through_fonttools`) lived here briefly, added while chasing a
// "Font Error: Failed to get Glyph Outline Size" + missing-character bug
// that appeared specifically with a LeelawUI-sourced Thai font (Windows
// GDI's native rasterizer rejected ~14% of composed glyphs with no
// diagnostic code; ttf-parser and fontTools both parsed them fine). Removed
// same-day: it added a hard external Python dependency that broke the
// GitHub Actions CI build (`ModuleNotFoundError: No module named
// 'fontTools'` - the runner has no Python environment), AND it turned out
// not to reliably fix the bug anyway when re-tested end-to-end through the
// actual `update-font` command (still 158/1157 failures despite the
// relaunder step reporting success - see project memory for the full
// investigation). The LeelawUI font switch itself was also shelved by the
// user pending a real fix, so this band-aid had no live bug left to justify
// its cost. Pure-Rust pipeline restored; if LeelawUI (or any other Thai
// source font) is revisited, re-diagnose from scratch with a Win32
// GetGlyphOutlineW probe tool before reaching for an external dependency
// again - don't re-add this function speculatively.
