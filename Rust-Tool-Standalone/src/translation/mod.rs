//! Translation Parsing, Speaker Tag Encoding, and Placeholder Management Engine.
//!
//! Handles parsing `<tag> [Speaker] text` dialogue files, bidirectional conversion
//! of `{A}` dynamic character name placeholders (`\l{A}`), and Shift-JIS lenticular bracket
//! speaker tag encoding (`\{...}` <-> `0x81 0x79` ... `0x81 0x7A`).

use std::collections::HashMap;
use serde::{Deserialize, Serialize};

/// Shift-JIS byte sequence for opening lenticular bracket `【` (`\{`).
pub const LENTICULAR_OPEN_BYTES: [u8; 2] = [0x81, 0x79];
/// Shift-JIS byte sequence for closing lenticular bracket `】` (`}`).
pub const LENTICULAR_CLOSE_BYTES: [u8; 2] = [0x81, 0x7A];

/// Represents a single parsed dialogue entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueEntry {
    /// Line / Scenario tag (e.g. `<0001>`, `<0414_0012>`).
    pub tag: String,
    /// Human-readable speaker clean name (e.g. `Tomoya`, `Nagisa`, `Furukawa`), without enclosing brackets, if present.
    pub speaker: Option<String>,
    /// Original engine speaker tag (e.g. `\{\m{B}}`, `\{渚}`), if known or extracted.
    pub original_speaker_tag: Option<String>,
    /// Dialogue text content with human placeholders `{A}`, `{B}`, `{C}`.
    pub text: String,
}

impl DialogueEntry {
    /// Creates a new `DialogueEntry`.
    pub fn new(tag: impl Into<String>, speaker: Option<String>, text: impl Into<String>) -> Self {
        let clean_speaker = speaker.map(|s| {
            s.trim().trim_start_matches('[').trim_end_matches(']').to_string()
        });
        Self {
            tag: tag.into(),
            speaker: clean_speaker,
            original_speaker_tag: None,
            text: text.into(),
        }
    }

    /// Returns the engine-ready text with placeholders converted to `\l{A}`, `\l{B}`, `\l{C}`.
    pub fn engine_text(&self) -> String {
        placeholders_to_engine(&self.text)
    }

    /// Formats the entry into `<tag> [Speaker] text` standard line syntax.
    pub fn to_line_string(&self) -> String {
        if let Some(sp) = &self.speaker {
            let clean = sp.trim_start_matches('[').trim_end_matches(']');
            if self.text.is_empty() {
                format!("{} [{clean}]", self.tag)
            } else {
                format!("{} [{clean}] {}", self.tag, self.text)
            }
        } else if self.text.is_empty() {
            self.tag.clone()
        } else {
            format!("{} {}", self.tag, self.text)
        }
    }
}

/// Converts human placeholders `{A}`, `{B}`, `{C}` to RealLive engine tags `\l{A}`, `\l{B}`, `\l{C}`.
pub fn placeholders_to_engine(text: &str) -> String {
    text.replace("{A}", r"\l{A}")
        .replace("{B}", r"\l{B}")
        .replace("{C}", r"\l{C}")
}

/// Converts RealLive engine tags `\l{A}`, `\l{B}`, `\l{C}` to human placeholders `{A}`, `{B}`, `{C}`.
pub fn placeholders_to_human(text: &str) -> String {
    text.replace(r"\l{A}", "{A}")
        .replace(r"\l{B}", "{B}")
        .replace(r"\l{C}", "{C}")
}

/// Extracts a speaker tag with nested brace matching (e.g. `\{\m{B}}`, `\{\l{A}}`, `\{女の子}`).
/// Returns `Some((tag_string, consumed_byte_length))`.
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

/// Safely strips the single outer `\{` and `}` wrapper from a speaker tag, preserving inner nested braces.
pub fn unwrap_speaker_tag(tag: &str) -> &str {
    let mut s = tag;
    if s.starts_with(r"\{") {
        s = &s[2..];
    }
    if s.ends_with('}') {
        s = &s[..s.len() - 1];
    }
    s
}

/// Maps engine speaker tag codes into human-readable English character labels (clean name without brackets).
pub fn tag_to_speaker_label(tag: &str) -> String {
    match tag {
        // Special engine speaker tags
        r"\{\m{B}}" | r"\{\m{A}}" => "Tomoya".to_string(),
        r"\{\l{A}}" => "Partner".to_string(),
        r"\{\l{B}}" => "Character B".to_string(),
        r"\{\l{C}}" | r"\{\m{C}}" => "Character C".to_string(),
        r"\{\m{B} & Sunohara}" | r"\{＊Ｂ & Sunohara}" => "Tomoya & Sunohara".to_string(),
        r"\{\m{B} & Misae}" => "Tomoya & Misae".to_string(),
        r"\{\m{B}＆杏}" => "Tomoya & Kyou".to_string(),
        // Main Cast
        r"\{渚}" => "Nagisa".to_string(),
        r"\{古河}" | r"\{古Í}" => "Furukawa".to_string(),
        r"\{古Í・父}" | r"\{秋生}" => "Akio".to_string(),
        r"\{早苗}" => "Sanae".to_string(),
        r"\{春原}" | r"\{ようへい}" => "Sunohara".to_string(),
        r"\{è衣}" | r"\{芽衣}" => "Mei".to_string(),
        r"\{杏}" => "Kyou".to_string(),
        r"\{椋}" => "Ryou".to_string(),
        r"\{智代}" => "Tomoyo".to_string(),
        r"\{ことみ}" => "Kotomi".to_string(),
        r"\{風子}" => "Fuko".to_string(),
        r"\{伊吹}" => "Ibuki".to_string(),
        r"\{公子}" => "Kouko".to_string(),
        r"\{美佐枝}" => "Misae".to_string(),
        r"\{芳野}" | r"\{祐介}" | r"\{祐î}" => "Yoshino".to_string(),
        r"\{宮沢}" | r"\{有紀寧}" => "Yukine".to_string(),
        r"\{勝平}" => "Kappei".to_string(),
        r"\{幸村}" => "Yukimura".to_string(),
        r"\{汐}" => "Ushio".to_string(),
        r"\{志麻}" => "Shima".to_string(),
        r"\{仁科}" | r"\{仁È}" => "Nishina".to_string(),
        r"\{杉坂}" => "Sugisaka".to_string(),
        r"\{三井}" => "Mitsui".to_string(),
        r"\{ボタン}" => "Botan".to_string(),
        r"\{サキ}" => "Saki".to_string(),
        r"\{史乃}" => "Shino".to_string(),
        r"\{勇}" => "Isamu".to_string(),
        r"\{ユキ}" => "Yuki".to_string(),
        r"\{五十嵐}" => "Igarashi".to_string(),
        r"\{八木}" => "Yagi".to_string(),
        r"\{鷹文}" => "Takafumi".to_string(),
        r"\{谷口}" => "Taniguchi".to_string(),
        r"\{田村}" => "Tamura".to_string(),
        r"\{辻本}" => "Tsujimoto".to_string(),
        r"\{勇の母}" => "Isamu's Mother".to_string(),
        r"\{大上}" => "Oogami".to_string(),
        r"\{ジョニー}" => "Johnny".to_string(),
        r"\{柳本}" => "Yanagimoto".to_string(),
        r"\{関口}" => "Sekiguchi".to_string(),
        r"\{ナベ}" => "Nabe".to_string(),
        r"\{木º}" => "Kino".to_string(),
        // Roles & NPCs
        r"\{女の子}" => "Girl".to_string(),
        r"\{少女}" => "Young Girl".to_string(),
        r"\{男の子}" => "Boy".to_string(),
        r"\{子供}" => "Child".to_string(),
        r"\{教師}" | r"\{先生}" => "Teacher".to_string(),
        r"\{担任}" => "Homeroom Teacher".to_string(),
        r"\{女性教師}" => "Female Teacher".to_string(),
        r"\{声}" => "Voice".to_string(),
        r"\{男性}" | r"\{男}" => "Male".to_string(),
        r"\{女性}" | r"\{女}" | r"\{女の人}" => "Female".to_string(),
        r"\{男子生徒}" | r"\{男子}" => "Male Student".to_string(),
        r"\{女生徒}" | r"\{女子}" => "Female Student".to_string(),
        r"\{生徒}" => "Student".to_string(),
        r"\{ガキども}" => "Bratty Kids".to_string(),
        r"\{クラスメイトたち}" | r"\{クラスメイト一同}" | r"\{クラス一同}" => "Classmates".to_string(),
        r"\{一同}" | r"\{全員}" => "Everyone".to_string(),
        r"\{店員}" => "Clerk".to_string(),
        r"\{店長}" => "Store Manager".to_string(),
        r"\{店主}" => "Shopkeeper".to_string(),
        r"\{ウェイトレス}" => "Waitress".to_string(),
        r"\{客}" => "Customer".to_string(),
        r"\{親父}" | r"\{父}" => "Father".to_string(),
        r"\{母親}" | r"\{母}" => "Mother".to_string(),
        r"\{不良}" | r"\{不良ども}" | r"\{不良一同}" => "Delinquents".to_string(),
        r"\{？？}" | r"\{？}" => "???".to_string(),
        _ => {
            let inner = unwrap_speaker_tag(tag);
            inner.to_string()
        }
    }
}

/// Maps human speaker labels back into RealLive engine speaker tags.
pub fn speaker_label_to_tag(label: &str) -> String {
    let clean = label.trim().trim_start_matches('[').trim_end_matches(']');
    match clean {
        "Tomoya" => r"\{\m{B}}".to_string(),
        "Partner" => r"\{\l{A}}".to_string(),
        "Character B" => r"\{\l{B}}".to_string(),
        "Character C" => r"\{\l{C}}".to_string(),
        "Nagisa" => r"\{渚}".to_string(),
        "Furukawa" => r"\{古河}".to_string(),
        "Akio" => r"\{秋生}".to_string(),
        "Sanae" => r"\{早苗}".to_string(),
        "Sunohara" => r"\{春原}".to_string(),
        "Mei" => r"\{芽衣}".to_string(),
        "Kyou" => r"\{杏}".to_string(),
        "Ryou" => r"\{椋}".to_string(),
        "Tomoyo" => r"\{智代}".to_string(),
        "Kotomi" => r"\{ことみ}".to_string(),
        "Fuko" => r"\{風子}".to_string(),
        "Ibuki" => r"\{伊吹}".to_string(),
        "Kouko" => r"\{公子}".to_string(),
        "Misae" => r"\{美佐枝}".to_string(),
        "Yoshino" | "Yusuke" => r"\{芳野}".to_string(),
        "Yukine" => r"\{有紀寧}".to_string(),
        "Kappei" => r"\{勝平}".to_string(),
        "Yukimura" => r"\{幸村}".to_string(),
        "Ushio" => r"\{汐}".to_string(),
        "Shima" => r"\{志麻}".to_string(),
        "Nishina" => r"\{仁科}".to_string(),
        "Sugisaka" => r"\{杉坂}".to_string(),
        "Mitsui" => r"\{三井}".to_string(),
        "Botan" => r"\{ボタン}".to_string(),
        "Girl" => r"\{女の子}".to_string(),
        "Boy" => r"\{男の子}".to_string(),
        "Child" => r"\{子供}".to_string(),
        "Teacher" => r"\{先生}".to_string(),
        "Voice" => r"\{声}".to_string(),
        "Male" => r"\{男性}".to_string(),
        "Female" => r"\{女性}".to_string(),
        "Student" => r"\{生徒}".to_string(),
        "???" | "?" => r"\{？？}".to_string(),
        other => format!(r"\{{{other}}}"),
    }
}

/// Encodes a speaker tag into Shift-JIS lenticular bracket bytes (`0x81 0x79` ... `0x81 0x7A`).
///
/// If input is an engine tag like `\{\m{B}}`, it encodes the inner characters in Shift-JIS.
/// If input is a label like `[Tomoya]`, it resolves the tag first.
pub fn encode_speaker_tag(tag_or_label: &str) -> Vec<u8> {
    let tag = if tag_or_label.starts_with(r"\{") {
        tag_or_label.to_string()
    } else {
        speaker_label_to_tag(tag_or_label)
    };

    let inner = unwrap_speaker_tag(&tag);
    let mut bytes = Vec::new();
    // Open lenticular bracket 【 (0x81 0x79)
    bytes.extend_from_slice(&LENTICULAR_OPEN_BYTES);

    // Inner speaker code / name
    if inner == r"\m{B}" {
        bytes.extend_from_slice(&[0x81, 0x96, 0x82, 0x61]); // \m{B}
    } else if inner == r"\l{A}" {
        bytes.extend_from_slice(&[0x81, 0x93, 0x82, 0x60]); // \l{A}
    } else if inner == r"\l{B}" {
        bytes.extend_from_slice(&[0x81, 0x93, 0x82, 0x61]); // \l{B}
    } else if inner == r"\l{C}" {
        bytes.extend_from_slice(&[0x81, 0x93, 0x82, 0x62]); // \l{C}
    } else {
        let (cow, _, _) = encoding_rs::SHIFT_JIS.encode(inner);
        bytes.extend_from_slice(&cow);
    }

    // Close lenticular bracket 】 (0x81 0x7A)
    bytes.extend_from_slice(&LENTICULAR_CLOSE_BYTES);
    bytes
}

/// Decodes Shift-JIS lenticular bracket bytes starting at `bytes` into `Some((tag_string, consumed_len))`.
pub fn decode_speaker_bytes(bytes: &[u8]) -> Option<(String, usize)> {
    if bytes.len() < 4 || bytes[0] != 0x81 || bytes[1] != 0x79 {
        return None;
    }

    // Search for close bracket 0x81 0x7A
    let mut end_pos = None;
    let mut i = 2;
    while i + 1 < bytes.len() {
        if bytes[i] == 0x81 && bytes[i + 1] == 0x7A {
            end_pos = Some(i);
            break;
        }
        // Advance Shift-JIS characters
        if (0x81..=0x9F).contains(&bytes[i]) || (0xE0..=0xFC).contains(&bytes[i]) {
            i += 2;
        } else {
            i += 1;
        }
    }

    let end_idx = end_pos?;
    let inner_bytes = &bytes[2..end_idx];

    let inner_str = if inner_bytes == [0x81, 0x96, 0x82, 0x61] {
        r"\m{B}".to_string()
    } else if inner_bytes == [0x81, 0x93, 0x82, 0x60] {
        r"\l{A}".to_string()
    } else if inner_bytes == [0x81, 0x93, 0x82, 0x61] {
        r"\l{B}".to_string()
    } else if inner_bytes == [0x81, 0x93, 0x82, 0x62] {
        r"\l{C}".to_string()
    } else {
        let (cow, _, _) = encoding_rs::SHIFT_JIS.decode(inner_bytes);
        cow.to_string()
    };

    let full_tag = format!(r"\{{{inner_str}}}");
    Some((full_tag, end_idx + 2))
}

/// Parses a single line from a translation file or `.utf` script.
///
/// Supports `<tag> [Speaker] text` or `<tag> \{speaker} text` or `<tag> text`.
pub fn parse_translation_line(line: &str) -> Option<DialogueEntry> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || !trimmed.starts_with('<') {
        return None;
    }

    let end_bracket = trimmed.find('>')?;
    let tag = trimmed[..=end_bracket].to_string();
    let mut rest = trimmed[end_bracket + 1..].trim_start();

    let mut speaker = None;
    let mut original_speaker_tag = None;

    // Check for engine speaker tag `\{...}`
    if let Some((sp_tag, sp_len)) = extract_speaker_tag(rest) {
        original_speaker_tag = Some(sp_tag.clone());
        let label = tag_to_speaker_label(&sp_tag);
        speaker = Some(label);
        rest = rest[sp_len..].trim_start();
    } else if rest.starts_with('[') {
        // Check for human speaker tag `[...]`
        if let Some(close_b) = rest.find(']') {
            let label = rest[1..close_b].to_string();
            speaker = Some(label);
            rest = rest[close_b + 1..].trim_start();
        }
    }

    let human_text = placeholders_to_human(rest);

    Some(DialogueEntry {
        tag,
        speaker,
        original_speaker_tag,
        text: human_text,
    })
}

/// Parses an entire dialogue translation file string into a list of `DialogueEntry`.
pub fn parse_translation_file(content: &str) -> Vec<DialogueEntry> {
    content
        .lines()
        .filter_map(parse_translation_line)
        .collect()
}

/// Exports dialogue entries to the standard translation file format (`.txt`).
pub fn export_translation_file(entries: &[DialogueEntry], scene_name: &str) -> String {
    let mut out = String::new();
    out.push_str("# ========================================================================\r\n");
    out.push_str(&format!("# CLANNAD Dialogue Translation File: {scene_name}\r\n"));
    out.push_str("# Format: <tag> [Speaker] Text to translate\r\n");
    out.push_str("# Lines starting with # are comments and will be ignored during import.\r\n");
    out.push_str("# ========================================================================\r\n\r\n");

    for entry in entries {
        out.push_str(&entry.to_line_string());
        out.push_str("\r\n");
    }

    out
}

/// Trait for types that can provide dialogue entries for import into `.utf` templates.
pub trait AsDialogueEntries {
    fn to_dialogue_entries(&self) -> Vec<DialogueEntry>;
}

impl AsDialogueEntries for str {
    fn to_dialogue_entries(&self) -> Vec<DialogueEntry> {
        parse_translation_file(self)
    }
}

impl AsDialogueEntries for &str {
    fn to_dialogue_entries(&self) -> Vec<DialogueEntry> {
        parse_translation_file(self)
    }
}

impl AsDialogueEntries for String {
    fn to_dialogue_entries(&self) -> Vec<DialogueEntry> {
        parse_translation_file(self)
    }
}

impl AsDialogueEntries for [DialogueEntry] {
    fn to_dialogue_entries(&self) -> Vec<DialogueEntry> {
        self.to_vec()
    }
}

impl AsDialogueEntries for Vec<DialogueEntry> {
    fn to_dialogue_entries(&self) -> Vec<DialogueEntry> {
        self.clone()
    }
}

impl AsDialogueEntries for &Vec<DialogueEntry> {
    fn to_dialogue_entries(&self) -> Vec<DialogueEntry> {
        (*self).clone()
    }
}

/// Injects translation entries into an existing `.utf` scenario template,
/// preserving scenario structure, `#character` definitions, comments, and engine tags.
pub fn import_translation_into_utf<T: AsDialogueEntries + ?Sized>(
    template_utf: &str,
    translations: &T,
) -> Result<(String, usize), String> {
    let entries = translations.to_dialogue_entries();
    let mut trans_map: HashMap<String, DialogueEntry> = HashMap::new();
    for entry in entries {
        trans_map.insert(entry.tag.clone(), entry);
    }

    let mut out_lines = Vec::new();
    let mut replaced_count = 0;

    for line in template_utf.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('<') && trimmed.contains('>') {
            let end_b = trimmed.find('>').unwrap();
            let tag = trimmed[..=end_b].to_string();
            let rest = trimmed[end_b + 1..].trim_start();
            let (sp_tag, _) = extract_speaker_tag(rest).unwrap_or((String::new(), 0));

            if let Some(trans_entry) = trans_map.get(&tag) {
                replaced_count += 1;
                let engine_text = trans_entry.engine_text();
                let final_line = if !sp_tag.is_empty() {
                    if !engine_text.is_empty() {
                        format!("{} {}{}", tag, sp_tag, engine_text)
                    } else {
                        format!("{} {}", tag, sp_tag)
                    }
                } else if let Some(orig_sp) = &trans_entry.original_speaker_tag {
                    if !engine_text.is_empty() {
                        format!("{} {}{}", tag, orig_sp, engine_text)
                    } else {
                        format!("{} {}", tag, orig_sp)
                    }
                } else if let Some(sp_label) = &trans_entry.speaker {
                    let tag_resolved = speaker_label_to_tag(sp_label);
                    if !engine_text.is_empty() {
                        format!("{} {}{}", tag, tag_resolved, engine_text)
                    } else {
                        format!("{} {}", tag, tag_resolved)
                    }
                } else {
                    format!("{} {}", tag, engine_text)
                };
                out_lines.push(final_line);
            } else {
                out_lines.push(line.to_string());
            }
        } else {
            out_lines.push(line.to_string());
        }
    }

    Ok((out_lines.join("\r\n") + "\r\n", replaced_count))
}

/// Normalizes ASCII and typographic punctuation into standard Japanese full-width punctuation used in RealLive.
pub fn normalize_punctuation(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '!' => out.push('！'),
            '?' => out.push('？'),
            ',' => out.push('，'),
            '.' => out.push('．'),
            ':' => out.push('：'),
            ';' => out.push('；'),
            '(' => out.push('（'),
            ')' => out.push('）'),
            '-' => out.push('―'),
            '\u{2014}' | '\u{2013}' => out.push('―'), // \u{2015} HORIZONTAL BAR
            '\u{FF5E}' => out.push('\u{301C}'),         // WAVE DASH
            '\u{2212}' => out.push('\u{FF0D}'),         // FULLWIDTH HYPHEN-MINUS
            other => out.push(other),
        }
    }
    out
}

/// Collapses spurious whitespace between Thai characters that would cause incorrect line wrapping.
pub fn collapse_thai_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c == ' ' && i > 0 && i + 1 < chars.len() {
            let prev = chars[i - 1];
            let next = chars[i + 1];
            if crate::pua::is_thai_char(prev) && crate::pua::is_thai_char(next) {
                // Collapse inter-Thai consonant space
                i += 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_placeholders_bidirectional() {
        let original = "Hello, {A}! Have you seen {B} and {C}?";
        let engine = placeholders_to_engine(original);
        assert_eq!(engine, r"Hello, \l{A}! Have you seen \l{B} and \l{C}?");

        let restored = placeholders_to_human(&engine);
        assert_eq!(restored, original);
    }

    #[test]
    fn test_parse_translation_line_various_formats() {
        // Tag + [Speaker] + Text
        let line1 = "<0001> [Nagisa] Do you like this school?";
        let entry1 = parse_translation_line(line1).unwrap();
        assert_eq!(entry1.tag, "<0001>");
        assert_eq!(entry1.speaker.as_deref(), Some("Nagisa"));
        assert_eq!(entry1.text, "Do you like this school?");

        // Tag + Text (no speaker)
        let line2 = "<0000> April 14 (Mon.)";
        let entry2 = parse_translation_line(line2).unwrap();
        assert_eq!(entry2.tag, "<0000>");
        assert_eq!(entry2.speaker, None);
        assert_eq!(entry2.text, "April 14 (Mon.)");

        // Tag + Engine speaker tag
        let line3 = r"<0015> \{渚} คุณชอบโรงเรียนนี้ไหมคะ?";
        let entry3 = parse_translation_line(line3).unwrap();
        assert_eq!(entry3.tag, "<0015>");
        assert_eq!(entry3.speaker.as_deref(), Some("Nagisa"));
        assert_eq!(entry3.text, "คุณชอบโรงเรียนนี้ไหมคะ?");

        // Comment line ignored
        let comment = "# This is a comment";
        assert_eq!(parse_translation_line(comment), None);
    }

    #[test]
    fn test_speaker_tag_lenticular_bracket_encoding_decoding() {
        // Tomoya \{\m{B}}
        let encoded_tomoya = encode_speaker_tag(r"\{\m{B}}");
        assert_eq!(&encoded_tomoya[0..2], &LENTICULAR_OPEN_BYTES);
        assert_eq!(&encoded_tomoya[encoded_tomoya.len() - 2..], &LENTICULAR_CLOSE_BYTES);
        let (decoded_tag, len) = decode_speaker_bytes(&encoded_tomoya).unwrap();
        assert_eq!(len, encoded_tomoya.len());
        assert_eq!(decoded_tag, r"\{\m{B}}");

        // Partner \{\l{A}}
        let encoded_partner = encode_speaker_tag(r"\{\l{A}}");
        let (decoded_partner, _) = decode_speaker_bytes(&encoded_partner).unwrap();
        assert_eq!(decoded_partner, r"\{\l{A}}");

        // Japanese Kanji name \{渚}
        let encoded_nagisa = encode_speaker_tag(r"\{渚}");
        let (decoded_nagisa, _) = decode_speaker_bytes(&encoded_nagisa).unwrap();
        assert_eq!(decoded_nagisa, r"\{渚}");

        // From human label [Tomoya]
        let from_label = encode_speaker_tag("[Tomoya]");
        let (decoded_from_label, _) = decode_speaker_bytes(&from_label).unwrap();
        assert_eq!(decoded_from_label, r"\{\m{B}}");
    }

    #[test]
    fn test_import_export_cycle() {
        let entries = vec![
            DialogueEntry::new("<0000>", None, "April 14 (Mon.)"),
            DialogueEntry::new("<0001>", Some("Tomoya".to_string()), "I'm on my way to school with {A}."),
            DialogueEntry::new("<0002>", Some("Nagisa".to_string()), "Good morning!"),
        ];

        let exported = export_translation_file(&entries, "SEEN0414");
        assert!(exported.contains("<0000> April 14 (Mon.)"));
        assert!(exported.contains("<0001> [Tomoya] I'm on my way to school with {A}."));
        assert!(exported.contains("<0002> [Nagisa] Good morning!"));

        let parsed_back = parse_translation_file(&exported);
        assert_eq!(parsed_back.len(), 3);
        assert_eq!(parsed_back[0].tag, "<0000>");
        assert_eq!(parsed_back[1].speaker.as_deref(), Some("Tomoya"));
        assert_eq!(parsed_back[1].engine_text(), r"I'm on my way to school with \l{A}.");
    }

    #[test]
    fn test_import_into_utf_template() {
        let template_utf = "\
#file 'SEEN0414.TXT'\r\n\
#resource 'SEEN0414.utf'\r\n\
\r\n\
<0000> 4月14日(月)\r\n\
<0001> \\{\\m{B}}坂道を登っていく。\r\n\
<0002> \\{渚}この学校は好きですか？\r\n";

        let trans_content = "\
<0000> April 14 (Mon.)\r\n\
<0001> [Tomoya] Walking up the hill path with {A}.\r\n\
<0002> [Nagisa] Do you like this school?\r\n";

        let (injected_utf, count) = import_translation_into_utf(template_utf, trans_content).unwrap();
        assert_eq!(count, 3);
        assert!(injected_utf.contains("<0000> April 14 (Mon.)"));
        assert!(injected_utf.contains(r"<0001> \{\m{B}}Walking up the hill path with \l{A}."));
        assert!(injected_utf.contains(r"<0002> \{渚}Do you like this school?"));
        assert!(injected_utf.starts_with("#file 'SEEN0414.TXT'"));
    }

    #[test]
    fn test_normalize_punctuation_typographic() {
        let input = "Em dash — En dash – Wave tilde ～ Minus −";
        let normalized = normalize_punctuation(input);
        assert_eq!(normalized, "Em dash ― En dash ― Wave tilde 〜 Minus －");
    }
}

