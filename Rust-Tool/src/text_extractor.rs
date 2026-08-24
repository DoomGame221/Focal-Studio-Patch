use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Extracts speaker tag with proper nested brace matching (e.g. \{\m{B}}, \{\l{A}}, \{女の子})
pub fn extract_speaker_tag(s: &str) -> Option<(String, usize)> {
    if !s.starts_with(r"\{") {
        return None;
    }
    let mut depth = 0;
    let mut end_idx = 0;
    for (i, c) in s.char_indices() {
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                end_idx = i + c.len_utf8();
                break;
            }
        }
    }
    if depth == 0 && end_idx > 0 {
        Some((s[..end_idx].to_string(), end_idx))
    } else {
        None
    }
}

/// Known speaker mappings for cleaner translator readability
fn map_speaker_code(tag: &str) -> &'static str {
    match tag {
        r"\{\m{B}}" => "[Tomoya]",
        r"\{\l{A}}" => "[Partner]",
        r"\{\l{B}}" => "[Character B]",
        r"\{\l{C}}" => "[Character C]",
        r"\{女の子}" => "[Girl]",
        r"\{少女}" => "[Young Girl]",
        r"\{春原}" => "[Sunohara]",
        r"\{渚}" => "[Nagisa]",
        r"\{古河}" => "[Furukawa]",
        r"\{杏}" => "[Kyou]",
        r"\{椋}" => "[Ryou]",
        r"\{智代}" => "[Tomoyo]",
        r"\{ことみ}" => "[Kotomi]",
        r"\{風子}" => "[Fuko]",
        r"\{伊吹}" => "[Ibuki]",
        r"\{公子}" => "[Kouko]",
        r"\{秋生}" => "[Akio]",
        r"\{早苗}" => "[Sanae]",
        r"\{美佐枝}" => "[Misae]",
        r"\{芳野}" => "[Yoshino]",
        r"\{宮沢}" | r"\{有紀寧}" => "[Yukine]",
        r"\{勝平}" => "[Kappei]",
        r"\{幸村}" => "[Yukimura]",
        r"\{汐}" => "[Ushio]",
        r"\{志麻}" => "[Shima]",
        r"\{教師}" => "[Teacher]",
        r"\{声}" => "[Voice]",
        r"\{男性}" | r"\{男}" => "[Male]",
        r"\{女性}" | r"\{女}" => "[Female]",
        r"\{男子生徒}" | r"\{男子}" => "[Male Student]",
        r"\{女生徒}" | r"\{女子}" => "[Female Student]",
        _ => "",
    }
}

/// Extracted dialogue entry
#[derive(Debug, Clone)]
pub struct ExtractedDialogue {
    pub tag: String,
    pub original_speaker_tag: String,
    pub speaker_label: String,
    pub dialogue_text: String,
}

/// Parses a line of .utf file into an ExtractedDialogue if it contains a <NNNN> tag
pub fn parse_utf_line(line: &str) -> Option<ExtractedDialogue> {
    let trimmed = line.trim();
    if !trimmed.starts_with('<') {
        return None;
    }
    let end_bracket = trimmed.find('>')?;
    let tag = trimmed[..=end_bracket].to_string();
    let rest = trimmed[end_bracket + 1..].trim_start();

    let mut original_speaker_tag = String::new();
    let mut speaker_label = String::new();
    let mut text_start = 0;

    if let Some((sp_tag, sp_len)) = extract_speaker_tag(rest) {
        original_speaker_tag = sp_tag.clone();
        let mapped = map_speaker_code(&sp_tag);
        if !mapped.is_empty() {
            speaker_label = mapped.to_string();
        } else {
            let inner = sp_tag.trim_start_matches(r"\{").trim_end_matches('}');
            speaker_label = format!("[{inner}]");
        }
        text_start = sp_len;
    }

    let mut raw_text = rest[text_start..].trim_start().to_string();
    // Normalize inline dynamic character tags \l{A}, \l{B}, \l{C} into readable placeholders
    raw_text = raw_text
        .replace(r"\l{A}", "{A}")
        .replace(r"\l{B}", "{B}")
        .replace(r"\l{C}", "{C}");

    Some(ExtractedDialogue {
        tag,
        original_speaker_tag,
        speaker_label,
        dialogue_text: raw_text,
    })
}

/// Exports a single .utf / .sjs scene into a clean translation text file
pub fn export_scene_text(utf_path: &Path, out_path: &Path) -> Result<usize> {
    let content = fs::read_to_string(utf_path)?;
    let mut out_lines = Vec::new();
    let scene_name = utf_path.file_stem().and_then(|s| s.to_str()).unwrap_or("SCENE");

    out_lines.push(format!("# ========================================================================"));
    out_lines.push(format!("# CLANNAD Dialogue Translation File: {scene_name}"));
    out_lines.push(format!("# Format: <tag> [Speaker] Text to translate"));
    out_lines.push(format!("# Lines starting with # are comments and will be ignored during import."));
    out_lines.push(format!("# ========================================================================\n"));

    let mut count = 0;
    for line in content.lines() {
        if let Some(entry) = parse_utf_line(line) {
            count += 1;
            if !entry.speaker_label.is_empty() {
                if !entry.dialogue_text.is_empty() {
                    out_lines.push(format!("{} {} {}", entry.tag, entry.speaker_label, entry.dialogue_text));
                } else {
                    out_lines.push(format!("{} {}", entry.tag, entry.speaker_label));
                }
            } else {
                out_lines.push(format!("{} {}", entry.tag, entry.dialogue_text));
            }
        }
    }

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_path, out_lines.join("\r\n") + "\r\n")?;

    Ok(count)
}

/// Imports translated text back into target .utf, using template_utf to preserve metadata and structure
pub fn import_scene_text(template_utf_path: &Path, trans_txt_path: &Path, out_utf_path: &Path) -> Result<usize> {
    let trans_file = fs::File::open(trans_txt_path)?;
    let reader = BufReader::new(trans_file);
    let mut translations: HashMap<String, String> = HashMap::new();

    for line in reader.lines() {
        let l = line?;
        let trimmed = l.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('<') {
            if let Some(end_tag) = trimmed.find('>') {
                let tag = trimmed[..=end_tag].to_string();
                let mut text = trimmed[end_tag + 1..].trim_start();
                // Strip human speaker tag like [Tomoya], [Nagisa], [Partner] if translator retained it
                if text.starts_with('[') {
                    if let Some(close_bracket) = text.find(']') {
                        text = text[close_bracket + 1..].trim_start();
                    }
                }
                // Convert back placeholder tags {A}, {B}, {C} -> \l{A}, \l{B}, \l{C}
                let restored_text = text
                    .replace("{A}", r"\l{A}")
                    .replace("{B}", r"\l{B}")
                    .replace("{C}", r"\l{C}");
                translations.insert(tag, restored_text);
            }
        }
    }

    let template_content = fs::read_to_string(template_utf_path)?;
    let mut out_utf_lines = Vec::new();
    let mut replaced_count = 0;

    for line in template_content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('<') && trimmed.contains('>') {
            let end_b = trimmed.find('>').unwrap();
            let tag = trimmed[..=end_b].to_string();
            let rest = trimmed[end_b + 1..].trim_start();
            let (sp_tag, _) = extract_speaker_tag(rest).unwrap_or((String::new(), 0));

            if let Some(translated_text) = translations.get(&tag) {
                replaced_count += 1;
                let final_line = if !sp_tag.is_empty() {
                    if !translated_text.is_empty() {
                        format!("{} {}{}", tag, sp_tag, translated_text)
                    } else {
                        format!("{} {}", tag, sp_tag)
                    }
                } else {
                    format!("{} {}", tag, translated_text)
                };
                out_utf_lines.push(final_line);
            } else {
                // If not in translations, retain template line
                out_utf_lines.push(line.to_string());
            }
        } else {
            // Header lines, #character definitions, comments, blank lines
            out_utf_lines.push(line.to_string());
        }
    }

    if let Some(parent) = out_utf_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_utf_path, out_utf_lines.join("\r\n") + "\r\n")?;

    Ok(replaced_count)
}
