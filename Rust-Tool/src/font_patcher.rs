use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use ttf_parser::Face;

use crate::ttf_builder::{build_complete_cmap, SfntFont};
use crate::ttf_glyph_composer::compose_cluster_glyph;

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
    let mut new_hmtx_bytes = orig_hmtx_bytes;
    let mut new_pua_cmap = BTreeMap::new();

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
            1.0,
        ) {
            let cur_offset = new_glyf_bytes.len() as u32;
            loca_offsets.push(cur_offset);
            new_glyf_bytes.extend_from_slice(&comp_glyph.raw_glyf_data);

            new_hmtx_bytes.extend_from_slice(&comp_glyph.advance_width.to_be_bytes());
            new_hmtx_bytes.extend_from_slice(&comp_glyph.lsb.to_be_bytes());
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

    // Update head table (indexToLocFormat = 1 at offset 50)
    let mut head_bytes = sfnt.tables.get(b"head").ok_or("head table missing")?.clone();
    head_bytes[50..52].copy_from_slice(&1u16.to_be_bytes());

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
    sfnt.tables.insert(*b"cmap", new_cmap_bytes);
    sfnt.tables.insert(*b"name", new_name_bytes);

    let output_bytes = sfnt.write_to_bytes()?;
    fs::write(&output_font_path, &output_bytes)?;

    println!("✓ Patched font created: {}", output_font_path.display());

    // 2026-09-11: BUGFIX for "Font Error: Failed to get Glyph Outline Size"
    // + missing/garbled characters in-game with certain complex Thai
    // clusters (consonant + stacked tone marks, e.g. ครั้ง/เห็น/นั้น, and
    // some visually complex single letters like ฐ). Root-caused via a
    // dedicated Win32 GetGlyphOutlineW probe tool + systematic table-by-
    // table binary splicing against a known-good font: our own from-scratch
    // SfntFont writer (ttf_builder.rs) produces a font that ttf-parser and
    // fontTools both parse without complaint, but Windows GDI's *native*
    // TrueType rasterizer rejects outright for ~14% of composed glyphs with
    // GetLastError=0 (no diagnostic code at all) - reproduced with 100%
    // determinism across multiple Thai source fonts and both the old and
    // new (centered) composer logic, so it is NOT a shape/geometry bug.
    // Round-tripping the exact same font through Python's `fontTools`
    // library (a battle-tested, independent SFNT compiler) eliminated every
    // failure (1157/1157 OK) while leaving every glyph's actual outline
    // shape byte-for-byte unchanged - only the low-level SFNT container
    // (table directory/header construction) differs. The precise bug
    // inside our own writer was not pinned down further (isolating it via
    // manual table splicing hit its own confound: fontTools silently
    // recompiles some tables like hmtx during save() even when asked to
    // pass raw bytes through), so rather than ship a font still carrying an
    // unidentified GDI-level defect, launder every generated font through
    // fontTools as a mandatory post-process step. Requires `python` on PATH
    // with `fonttools` installed (`pip install fonttools`) - fails loudly
    // (not silently) if that's unavailable, since shipping the raw,
    // unlaundered font WILL cause in-game Font Error popups and missing
    // characters for real players.
    relaunder_through_fonttools(&output_font_path)?;

    println!("✓ Re-encoded through fontTools (fixes a Windows GDI native-rasterizer");
    println!("  incompatibility in our own SFNT writer - see source comment for detail)");
    println!("============================================================");

    Ok(())
}

/// Round-trips a font file through Python's `fontTools` library
/// (`TTFont(path).save(path)`), fixing a confirmed Windows GDI
/// GetGlyphOutlineW incompatibility in our own from-scratch SFNT writer -
/// see the call site's comment for the full root-cause investigation.
fn relaunder_through_fonttools(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let script = format!(
        "from fontTools.ttLib import TTFont; f = TTFont(r'{}'); f.save(r'{}')",
        path.display(),
        path.display()
    );
    let output = std::process::Command::new("python")
        .args(["-c", &script])
        .output()
        .map_err(|e| {
            format!(
                "failed to launch `python` to re-encode the font through fontTools \
                 (required - see relaunder_through_fonttools's doc comment for why): {e}\n\
                 Install Python and run `pip install fonttools`, then retry."
            )
        })?;
    if !output.status.success() {
        return Err(format!(
            "fontTools re-encode failed (python exit code {:?}):\nstdout: {}\nstderr: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(())
}
