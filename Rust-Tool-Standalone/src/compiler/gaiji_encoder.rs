//! Direct Native Shift-JIS & Thai PUA Gaiji 2-Byte Encoder.
//!
//! Replaces legacy Python/rlc2026 placeholder byte-patching hacks with direct,
//! deterministic 2-byte Shift-JIS / Gaiji (`0xF040..0xF3FE`) emission.

use crate::pua::encode_text_to_gaiji;
use crate::translation::{LENTICULAR_CLOSE_BYTES, LENTICULAR_OPEN_BYTES};

/// Encodes dialogue or scenario text directly to Shift-JIS / Gaiji byte stream.
pub fn encode_text(text: &str) -> Vec<u8> {
    encode_text_to_gaiji(text)
}

/// Encodes dynamic speaker / player name references:
/// - `\l{A}` -> `0x81 0x93 0x82 0x60`
/// - `\l{B}` -> `0x81 0x93 0x82 0x61`
/// - `\l{C}` -> `0x81 0x93 0x82 0x62`
/// - `\m{A}` -> `0x81 0x96 0x82 0x60`
/// - `\m{B}` -> `0x81 0x96 0x82 0x61`
/// - `\m{C}` -> `0x81 0x96 0x82 0x62`
/// - `\m{B, 0}` -> `0x81 0x96 0x82 0x61 0x82 0x4F`
pub fn encode_dynamic_placeholder(placeholder: &str) -> Option<Vec<u8>> {
    let trimmed = placeholder.trim();
    match trimmed {
        r"\l{A}" | "{A}" => Some(vec![0x81, 0x93, 0x82, 0x60]),
        r"\l{B}" | "{B}" => Some(vec![0x81, 0x93, 0x82, 0x61]),
        r"\l{C}" | "{C}" => Some(vec![0x81, 0x93, 0x82, 0x62]),
        r"\l{D}" | "{D}" => Some(vec![0x81, 0x93, 0x82, 0x63]),
        r"\m{A}" => Some(vec![0x81, 0x96, 0x82, 0x60]),
        r"\m{B}" => Some(vec![0x81, 0x96, 0x82, 0x61]),
        r"\m{C}" => Some(vec![0x81, 0x96, 0x82, 0x62]),
        r"\m{D}" => Some(vec![0x81, 0x96, 0x82, 0x63]),
        r"\m{B, 0}" | r"\m{B,0}" => Some(vec![0x81, 0x96, 0x82, 0x61, 0x82, 0x4F]),
        r"\m{B, 1}" | r"\m{B,1}" => Some(vec![0x81, 0x96, 0x82, 0x61, 0x82, 0x50]),
        _ => None,
    }
}

/// Encodes a speaker name into the RealLive lenticular bracket format:
/// `"` (`0x22`) + `【` (`0x81 0x79`) + `<encoded_name>` + `】` (`0x81 0x7A`) + `"` (`0x22`).
pub fn encode_speaker_tag_bytes(speaker: &str) -> Vec<u8> {
    let clean = speaker
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']');

    let mut out = Vec::new();
    out.push(0x22); // Quote reset
    out.extend_from_slice(&LENTICULAR_OPEN_BYTES); // 0x81, 0x79

    // Check if the speaker is a dynamic placeholder
    if let Some(dyn_bytes) = encode_dynamic_placeholder(clean) {
        out.extend_from_slice(&dyn_bytes);
    } else if clean.starts_with(r"\{") && clean.ends_with('}') {
        // Nested \{...} inside
        let inner = &clean[2..clean.len() - 1];
        if let Some(dyn_bytes) = encode_dynamic_placeholder(inner) {
            out.extend_from_slice(&dyn_bytes);
        } else {
            out.extend_from_slice(&encode_text(inner));
        }
    } else {
        out.extend_from_slice(&encode_text(clean));
    }

    out.extend_from_slice(&LENTICULAR_CLOSE_BYTES); // 0x81, 0x7A
    out.push(0x22); // Quote reset
    out
}

/// Encodes dialogue text, handling embedded placeholders like `\l{A}`, `\m{B}`, or `{A}`.
pub fn encode_dialogue_text_body(text: &str) -> Vec<u8> {
    // Process text and replace dynamic tags if found
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();

    let mut buffer = String::new();

    while let Some(c) = chars.next() {
        if c == '\\' {
            if chars.peek() == Some(&'l') || chars.peek() == Some(&'m') {
                let tag_type = chars.next().unwrap();
                if chars.peek() == Some(&'{') {
                    chars.next(); // consume '{'
                    let mut tag_content = String::new();
                    while let Some(tc) = chars.next() {
                        if tc == '}' {
                            break;
                        }
                        tag_content.push(tc);
                    }
                    // Flush accumulated text buffer
                    if !buffer.is_empty() {
                        out.extend_from_slice(&encode_text(&buffer));
                        buffer.clear();
                    }
                    let full_tag = format!("\\{}{{{}}}", tag_type, tag_content);
                    if let Some(tag_bytes) = encode_dynamic_placeholder(&full_tag) {
                        out.extend_from_slice(&tag_bytes);
                    } else {
                        // Fallback: encode as text
                        out.extend_from_slice(&encode_text(&full_tag));
                    }
                    continue;
                } else {
                    buffer.push('\\');
                    buffer.push(tag_type);
                    continue;
                }
            } else {
                buffer.push(c);
            }
        } else if c == '{' {
            // Check for human placeholder `{A}`, `{B}`, etc.
            let mut tag_content = String::new();
            let mut is_placeholder = false;
            let mut rest_chars = Vec::new();
            while let Some(&tc) = chars.peek() {
                chars.next();
                if tc == '}' {
                    is_placeholder = true;
                    break;
                }
                rest_chars.push(tc);
                tag_content.push(tc);
                if tag_content.len() > 10 {
                    break;
                }
            }
            if is_placeholder && (tag_content == "A" || tag_content == "B" || tag_content == "C" || tag_content == "D") {
                if !buffer.is_empty() {
                    out.extend_from_slice(&encode_text(&buffer));
                    buffer.clear();
                }
                let placeholder = format!("{{{}}}", tag_content);
                if let Some(tag_bytes) = encode_dynamic_placeholder(&placeholder) {
                    out.extend_from_slice(&tag_bytes);
                }
            } else {
                buffer.push('{');
                for rc in rest_chars {
                    buffer.push(rc);
                }
                if is_placeholder {
                    buffer.push('}');
                }
            }
        } else {
            buffer.push(c);
        }
    }

    if !buffer.is_empty() {
        out.extend_from_slice(&encode_text(&buffer));
    }

    out
}

/// Encodes a complete dialogue step into byte stream.
/// Format: `[speaker_tag]? [dialogue_text] 0x00`
pub fn encode_dialogue_line(speaker: Option<&str>, text: &str) -> Vec<u8> {
    let mut out = Vec::new();

    if let Some(spk) = speaker {
        let clean = spk.trim();
        if !clean.is_empty() {
            out.extend_from_slice(&encode_speaker_tag_bytes(clean));
        }
    }

    out.extend_from_slice(&encode_dialogue_text_body(text));
    out.push(0x00); // Dialogue string null terminator
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_speaker_tag_nagisa() {
        let bytes = encode_speaker_tag_bytes("渚");
        assert_eq!(bytes[0], 0x22);
        assert_eq!(bytes[1..3], [0x81, 0x79]); // 【
        assert_eq!(bytes[bytes.len() - 3..bytes.len() - 1], [0x81, 0x7A]); // 】
        assert_eq!(*bytes.last().unwrap(), 0x22);
    }

    #[test]
    fn test_encode_dynamic_placeholders() {
        assert_eq!(encode_dynamic_placeholder(r"\l{A}"), Some(vec![0x81, 0x93, 0x82, 0x60]));
        assert_eq!(encode_dynamic_placeholder(r"\m{B}"), Some(vec![0x81, 0x96, 0x82, 0x61]));
        assert_eq!(encode_dynamic_placeholder(r"\m{B, 0}"), Some(vec![0x81, 0x96, 0x82, 0x61, 0x82, 0x4F]));
    }

    #[test]
    fn test_encode_dialogue_with_thai() {
        let line = encode_dialogue_line(Some("Nagisa"), "สวัสดีครับ");
        assert!(line.contains(&0x00));
        assert!(line.len() > 10);
    }
}
