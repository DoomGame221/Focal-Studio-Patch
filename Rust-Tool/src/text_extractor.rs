use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Known speaker mappings for cleaner translator readability
fn map_speaker_code(tag: &str) -> &'static str {
    match tag {
        r"\{\m{B}}" => "[Tomoya]",
        r"\{女の子}" => "[Nagisa]",
        r"\{春原}" => "[Sunohara]",
        r"\{教師}" => "[Teacher]",
        r"\{古河}" => "[Furukawa]",
        r"\{声}" => "[Voice]",
        r"\{男性}" => "[Male]",
        r"\{女性}" => "[Female]",
        r"\{男子生徒}" | r"\{男子}" => "[Male Student]",
        r"\{女生徒}" | r"\{女子}" => "[Female Student]",
        r"\{美佐枝}" => "[Misae]",
        r"\{ことみ}" => "[Kotomi]",
        r"\{智代}" => "[Tomoyo]",
        r"\{杏}" => "[Kyou]",
        r"\{椋}" => "[Ryou]",
        r"\{風子}" => "[Fuko]",
        r"\{幸村}" => "[Yukimura]",
        r"\{秋生}" => "[Akio]",
        r"\{早苗}" => "[Sanae]",
        r"\{公子}" => "[Kouko]",
        r"\{芳野}" => "[Yoshino]",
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

    // Check for speaker tags like \{\m{B}} or \{女の子}
    let mut original_speaker_tag = String::new();
    let mut speaker_label = String::new();
    let mut text_start = 0;

    if rest.starts_with(r"\{\m{B}}") {
        original_speaker_tag = r"\{\m{B}}".to_string();
        speaker_label = "[Tomoya]".to_string();
        text_start = r"\{\m{B}}".len();
    } else if rest.starts_with(r"\{") {
        if let Some(close_brace) = rest.find('}') {
            let full_tag = &rest[..=close_brace];
            original_speaker_tag = full_tag.to_string();
            let mapped = map_speaker_code(full_tag);
            if !mapped.is_empty() {
                speaker_label = mapped.to_string();
            } else {
                let inner = &full_tag[2..close_brace];
                speaker_label = format!("[{inner}]");
            }
            text_start = close_brace + 1;
        }
    }

    let dialogue_text = rest[text_start..].trim_start().to_string();

    Some(ExtractedDialogue {
        tag,
        original_speaker_tag,
        speaker_label,
        dialogue_text,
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
                out_lines.push(format!("{} {} {}", entry.tag, entry.speaker_label, entry.dialogue_text));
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
                // Strip human speaker tag like [Tomoya] or [Nagisa] if translator left it
                if text.starts_with('[') {
                    if let Some(close_bracket) = text.find(']') {
                        text = text[close_bracket + 1..].trim_start();
                    }
                }
                translations.insert(tag, text.to_string());
            }
        }
    }

    let template_content = fs::read_to_string(template_utf_path)?;
    let mut out_utf_lines = Vec::new();
    let mut replaced_count = 0;

    for line in template_content.lines() {
        let trimmed = line.trim();
        if let Some(entry) = parse_utf_line(trimmed) {
            if let Some(translated_text) = translations.get(&entry.tag) {
                replaced_count += 1;
                let final_line = if !entry.original_speaker_tag.is_empty() {
                    format!("{} {}{}", entry.tag, entry.original_speaker_tag, translated_text)
                } else {
                    format!("{} {}", entry.tag, translated_text)
                };
                out_utf_lines.push(final_line);
            } else {
                out_utf_lines.push(line.to_string());
            }
        } else {
            out_utf_lines.push(line.to_string());
        }
    }

    if let Some(parent) = out_utf_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_utf_path, out_utf_lines.join("\r\n") + "\r\n")?;

    Ok(replaced_count)
}
