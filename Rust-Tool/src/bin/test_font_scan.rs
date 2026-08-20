use std::fs;
use std::path::{Path, PathBuf};
use ttf_parser::{Face, name_id};

#[derive(Debug, Clone)]
pub struct DiscoveredFont {
    pub name: String,
    pub path: PathBuf,
    pub is_bold: bool,
}

pub fn scan_thai_fonts() -> Vec<DiscoveredFont> {
    let mut dirs = Vec::new();
    if let Ok(windir) = std::env::var("WINDIR") {
        dirs.push(PathBuf::from(windir).join("Fonts"));
    } else {
        dirs.push(PathBuf::from(r"C:\Windows\Fonts"));
    }
    
    // Also check local/custom paths
    dirs.push(PathBuf::from("Build-Font"));
    dirs.push(PathBuf::from("../Build-Font"));

    let mut list = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
                if ext != "ttf" && ext != "otf" && ext != "ttc" {
                    continue;
                }
                if let Ok(can) = fs::canonicalize(&path) {
                    if !seen_paths.insert(can) {
                        continue;
                    }
                }
                if let Ok(data) = fs::read(&path) {
                    if let Ok(face) = Face::parse(&data, 0) {
                        // Check if it has Thai consonant 'Ko Kai' U+0E01
                        if face.glyph_index('\u{0E01}').is_some() {
                            let mut family_name = None;
                            let mut style_name = None;
                            for name in face.names() {
                                if name.name_id == name_id::FULL_NAME || name.name_id == name_id::FAMILY {
                                    if family_name.is_none() && name.is_unicode() {
                                        if let Some(s) = name.to_string() {
                                            family_name = Some(s);
                                        }
                                    }
                                }
                                if name.name_id == name_id::SUBFAMILY && name.is_unicode() {
                                    if style_name.is_none() {
                                        if let Some(s) = name.to_string() {
                                            style_name = Some(s);
                                        }
                                    }
                                }
                            }
                            let base_fn = path.file_stem().and_then(|x| x.to_str()).unwrap_or("").to_string();
                            let fam = family_name.unwrap_or(base_fn);
                            let style = style_name.unwrap_or_default();
                            let is_bold = style.to_ascii_lowercase().contains("bold") || path.to_string_lossy().to_ascii_lowercase().contains("bd") || path.to_string_lossy().to_ascii_lowercase().contains("bold");
                            let display_name = if style.is_empty() || fam.ends_with(&style) {
                                fam
                            } else {
                                format!("{fam} {style}")
                            };
                            list.push(DiscoveredFont {
                                name: display_name,
                                path,
                                is_bold,
                            });
                        }
                    }
                }
            }
        }
    }

    // Sort fonts: Tahoma first, then Leelawadee UI, then Leelawadee, then others
    list.sort_by(|a, b| {
        let score_a = font_priority_score(&a.name, &a.path);
        let score_b = font_priority_score(&b.name, &b.path);
        score_a.cmp(&score_b).then_with(|| a.name.cmp(&b.name))
    });

    list
}

fn font_priority_score(name: &str, path: &Path) -> usize {
    let lower_name = name.to_ascii_lowercase();
    let lower_path = path.to_string_lossy().to_ascii_lowercase();
    if lower_path.ends_with("tahoma.ttf") || lower_name == "tahoma regular" || lower_name == "tahoma" {
        0
    } else if lower_path.ends_with("tahomabd.ttf") || lower_name.contains("tahoma bold") {
        1
    } else if lower_name.contains("leelawadee ui bold") {
        2
    } else if lower_name.contains("leelawadee ui") {
        3
    } else if lower_name.contains("leelawadee bold") {
        4
    } else if lower_name.contains("leelawadee") {
        5
    } else if lower_name.contains("noto") {
        6
    } else {
        10
    }
}

fn main() {
    let fonts = scan_thai_fonts();
    println!("Found {} Thai fonts:", fonts.len());
    for (i, f) in fonts.iter().enumerate() {
        println!("  [{}] {} ({}) [bold: {}]", i + 1, f.name, f.path.display(), f.is_bold);
    }
}
