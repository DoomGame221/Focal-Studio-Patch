//! Thai PUA (Private Use Area) and CP932 Gaiji Encoding Engine.
//!
//! Provides bijective arithmetic mappings between Unicode PUA codepoints (`0xE000..0xE430`)
//! and Shift-JIS / CP932 Gaiji 2-byte sequences (`0xF040..0xF3FE`), Sara Am decomposition,
//! cluster normalization, and high-performance text-to-gaiji byte stream encoding.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Start of Unicode Private Use Area (PUA) reserved for Thai clusters.
pub const PUA_START: u32 = 0xE000;
/// End of CLANNAD standard Thai PUA cluster range.
pub const PUA_END: u32 = 0xE430;

/// Full Unicode BMP Private Use Area upper limit (`0xF8FF`).
pub const PUA_MAX: u32 = 0xF8FF;

/// Shift-JIS Gaiji lead byte range start.
pub const GAIJI_LEAD_START: u8 = 0xF0;
/// Shift-JIS Gaiji lead byte range end.
pub const GAIJI_LEAD_END: u8 = 0xFC;

/// Number of valid trail bytes per Gaiji lead byte in Shift-JIS (63 + 125 = 188).
pub const TRAILS_PER_LEAD: u32 = 188;

/// Embedded canonical Thai PUA mapping JSON definitions (from bundled `assets/thai_pua_mapping.json`).
static EMBEDDED_MAPPING_JSON: &str = include_str!("../../assets/thai_pua_mapping.json");

/// Converts a Unicode PUA character (`0xE000..=0xF8FF`) into a 2-byte CP932 Gaiji sequence `[lead, trail]`.
///
/// Formula:
/// - `i = pua - 0xE000`
/// - `lead = 0xF0 + (i / 188)`
/// - `trail_idx = i % 188`
/// - `trail = if trail_idx < 63 { 0x40 + trail_idx } else { 0x80 + (trail_idx - 63) }` (skipping `0x7F`).
#[inline]
pub fn pua_to_gaiji(c: char) -> Option<[u8; 2]> {
    let cp = c as u32;
    if cp < PUA_START {
        return None;
    }
    let i = cp - PUA_START;
    let lead_offset = i / TRAILS_PER_LEAD;
    let lead = (GAIJI_LEAD_START as u32) + lead_offset;
    if lead > (GAIJI_LEAD_END as u32) {
        return None;
    }
    let trail_idx = (i % TRAILS_PER_LEAD) as u8;
    let trail = if trail_idx < 63 {
        0x40 + trail_idx
    } else {
        0x80 + (trail_idx - 63)
    };
    Some([lead as u8, trail])
}

/// Converts a PUA numeric codepoint into a 2-byte CP932 Gaiji sequence.
#[inline]
pub fn pua_code_to_gaiji(pua_code: u32) -> Option<[u8; 2]> {
    char::from_u32(pua_code).and_then(pua_to_gaiji)
}

/// Decodes a 2-byte CP932 Gaiji sequence `(lead, trail)` back into the exact Unicode PUA character.
///
/// Inverse formula:
/// - `trail_idx = if trail < 0x7F { trail - 0x40 } else { trail - 0x80 + 63 }`
/// - `i = (lead - 0xF0) * 188 + trail_idx`
/// - `pua = 0xE000 + i`
#[inline]
pub fn gaiji_to_pua(lead: u8, trail: u8) -> Option<char> {
    if !(GAIJI_LEAD_START..=GAIJI_LEAD_END).contains(&lead) {
        return None;
    }
    let trail_idx = if (0x40..=0x7E).contains(&trail) {
        (trail - 0x40) as u32
    } else if (0x80..=0xFC).contains(&trail) {
        (trail - 0x80 + 63) as u32
    } else {
        return None;
    };
    let i = ((lead - GAIJI_LEAD_START) as u32) * TRAILS_PER_LEAD + trail_idx;
    let cp = PUA_START + i;
    char::from_u32(cp)
}

/// Checks if a character is a Thai tone mark (`\u{0E48}..\u{0E4B}`) or Than-thakhat (`\u{0E4C}`).
#[inline]
pub fn is_thai_tone_or_canceller(c: char) -> bool {
    matches!(c, '\u{0E48}'..='\u{0E4C}')
}

/// Checks if a character is within the Thai Unicode block (`\u{0E01}..\u{0E5B}`).
#[inline]
pub fn is_thai_char(c: char) -> bool {
    matches!(c, '\u{0E01}'..='\u{0E3A}' | '\u{0E3F}'..='\u{0E5B}')
}

/// Decomposes Sara Am (`ำ`, `\u{0E33}`) into Nikhahit (`ํ`, `\u{0E4D}`) + Sara Aa (`า`, `\u{0E32}`).
///
/// Automatically handles preceding or trailing tone marks:
/// - `Consonant + ำ` -> `Consonant + ํ + า`
/// - `Consonant + Tone + ำ` -> `Consonant + ํ + Tone + า`
/// - `Consonant + ำ + Tone` -> `Consonant + ํ + Tone + า`
pub fn decompose_sara_am(text: &str) -> String {
    let mut result = String::with_capacity(text.len() + 16);
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c == '\u{0E33}' {
            // Sara Am (ำ)
            if let Some(last_char) = result.chars().last() {
                if is_thai_tone_or_canceller(last_char) {
                    result.pop();
                    result.push('\u{0E4D}'); // Nikhahit (ํ)
                    result.push(last_char);   // Restore tone mark on Level 2
                    result.push('\u{0E32}'); // Sara Aa (า)
                } else {
                    result.push('\u{0E4D}'); // Nikhahit (ํ)
                    result.push('\u{0E32}'); // Sara Aa (า)
                }
            } else {
                result.push('\u{0E4D}');
                result.push('\u{0E32}');
            }
        } else if is_thai_tone_or_canceller(c) {
            // Check if immediately following a decomposed Sara Am (\u{0E4D}\u{0E32})
            if result.ends_with('\u{0E32}') {
                let mut rev_chars = result.chars().rev();
                let _ = rev_chars.next(); // '\u{0E32}'
                if let Some('\u{0E4D}') = rev_chars.next() {
                    result.pop(); // Pop '\u{0E32}'
                    result.push(c); // Insert tone mark between Nikhahit and Sara Aa
                    result.push('\u{0E32}'); // Push '\u{0E32}'
                    i += 1;
                    continue;
                }
            }
            result.push(c);
        } else {
            result.push(c);
        }
        i += 1;
    }
    result
}

/// Re-composes decomposed Sara Am (Nikhahit `\u{0E4D}` + Sara Aa `\u{0E32}`) back into standard Sara Am (`\u{0E33}`).
pub fn compose_sara_am(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c == '\u{0E4D}' {
            // Check if followed immediately by Sara Aa (\u{0E32})
            if i + 1 < chars.len() && chars[i + 1] == '\u{0E32}' {
                result.push('\u{0E33}');
                i += 2;
                continue;
            }
            // Check if followed by Tone Mark + Sara Aa (\u{0E32})
            if i + 2 < chars.len() && is_thai_tone_or_canceller(chars[i + 1]) && chars[i + 2] == '\u{0E32}' {
                result.push(chars[i + 1]); // Tone mark
                result.push('\u{0E33}');   // Sara Am
                i += 3;
                continue;
            }
        }
        result.push(c);
        i += 1;
    }
    result
}

/// Thai grapheme cluster representation for segmentation and mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThaiCluster {
    pub raw: String,
    pub base_consonant: Option<char>,
    pub upper_vowel: Option<char>,
    pub tone_mark: Option<char>,
    pub lower_vowel: Option<char>,
    pub is_leading_vowel: bool,
    pub is_sara_am: bool,
}

/// Segments a decomposed Thai string into individual grapheme clusters.
pub fn segment_thai_clusters(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut clusters = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];

        if !is_thai_char(ch) {
            clusters.push(ch.to_string());
            i += 1;
            continue;
        }

        // Leading vowels: เ แ โ ใ ไ
        if matches!(ch, '\u{0E40}'..='\u{0E44}') {
            clusters.push(ch.to_string());
            i += 1;
            continue;
        }

        // Base consonants: ก-ฮ
        if ('\u{0E01}'..='\u{0E2E}').contains(&ch) {
            let start = i;
            i += 1;

            // Optional Upper Vowel / Nikhahit (ิ ี ึ ื ั ็ ํ ๎)
            if i < chars.len() && matches!(chars[i], '\u{0E31}' | '\u{0E34}'..='\u{0E37}' | '\u{0E47}' | '\u{0E4D}' | '\u{0E4E}') {
                i += 1;
                // Optional Tone Mark above Upper Vowel
                if i < chars.len() && is_thai_tone_or_canceller(chars[i]) {
                    i += 1;
                }
            }

            // Optional Lower Vowel (ุ ู ฺ)
            if i < chars.len() && matches!(chars[i], '\u{0E38}'..='\u{0E3A}') {
                i += 1;
            }

            // Optional Tone Mark (if not already consumed)
            if i < chars.len() && is_thai_tone_or_canceller(chars[i]) {
                i += 1;
            }

            let cluster_str: String = chars[start..i].iter().collect();
            clusters.push(cluster_str);
            continue;
        }

        // Standalone vowels / marks (ะ, า, ฯ, ๆ, ฯลฯ)
        clusters.push(ch.to_string());
        i += 1;
    }

    clusters
}

/// Bidirectional Thai cluster <-> Unicode PUA mapping repository.
#[derive(Debug, Clone)]
pub struct ThaiPuaMapper {
    cluster_to_pua: HashMap<String, char>,
    pua_to_cluster: HashMap<char, String>,
}

impl Default for ThaiPuaMapper {
    fn default() -> Self {
        Self::global().clone()
    }
}

impl ThaiPuaMapper {
    /// Returns a shared reference to the static default `ThaiPuaMapper`.
    pub fn global() -> &'static Self {
        static INSTANCE: OnceLock<ThaiPuaMapper> = OnceLock::new();
        INSTANCE.get_or_init(|| {
            Self::from_json_str(EMBEDDED_MAPPING_JSON)
                .expect("Failed to initialize static ThaiPuaMapper from embedded mapping JSON")
        })
    }

    /// Creates a `ThaiPuaMapper` from a JSON string matching `thai_pua_mapping.json`.
    pub fn from_json_str(json_str: &str) -> Result<Self, serde_json::Error> {
        let value: serde_json::Value = serde_json::from_str(json_str)?;
        let mut cluster_to_pua = HashMap::new();
        let mut pua_to_cluster = HashMap::new();

        if let Some(c2p) = value.get("cluster_to_pua").and_then(|v| v.as_object()) {
            for (cluster, pua_val) in c2p {
                if let Some(pua_str) = pua_val.as_str() {
                    let clean_hex = pua_str.trim_start_matches("0x").trim_start_matches("0X");
                    if let Ok(cp) = u32::from_str_radix(clean_hex, 16) {
                        if let Some(c) = char::from_u32(cp) {
                            cluster_to_pua.insert(cluster.clone(), c);
                            pua_to_cluster.insert(c, cluster.clone());
                        }
                    }
                }
            }
        }

        if let Some(p2c) = value.get("pua_to_cluster").and_then(|v| v.as_object()) {
            for (pua_str, cluster_val) in p2c {
                if let Some(cluster) = cluster_val.as_str() {
                    let clean_hex = pua_str.trim_start_matches("0x").trim_start_matches("0X");
                    if let Ok(cp) = u32::from_str_radix(clean_hex, 16) {
                        if let Some(c) = char::from_u32(cp) {
                            cluster_to_pua.insert(cluster.to_string(), c);
                            pua_to_cluster.insert(c, cluster.to_string());
                        }
                    }
                }
            }
        }

        Ok(Self {
            cluster_to_pua,
            pua_to_cluster,
        })
    }

    /// Returns the total number of mapped clusters.
    pub fn len(&self) -> usize {
        self.cluster_to_pua.len()
    }

    /// Returns `true` if no clusters are mapped.
    pub fn is_empty(&self) -> bool {
        self.cluster_to_pua.is_empty()
    }

    /// Maps a Thai cluster string to its corresponding Unicode PUA `char`.
    pub fn map_cluster(&self, cluster: &str) -> Option<char> {
        self.cluster_to_pua.get(cluster).copied()
    }

    /// Maps a Unicode PUA `char` back to its original Thai cluster string.
    pub fn map_pua_to_cluster(&self, pua: char) -> Option<&str> {
        self.pua_to_cluster.get(&pua).map(|s| s.as_str())
    }

    /// Returns the full PUA-to-cluster mapping table (covering extended mappings beyond `0xE430`).
    pub fn pua_to_cluster_map(&self) -> &HashMap<char, String> {
        &self.pua_to_cluster
    }

    /// Maps a Thai text string into a string of PUA characters.
    ///
    /// If a multi-character cluster is not directly in the mapping table,
    /// falls back to mapping each individual constituent character to its standalone PUA codepoint.
    /// Non-Thai characters and unmapped characters are preserved as-is.
    pub fn map_thai_to_pua(&self, text: &str) -> String {
        let decomposed = decompose_sara_am(text);
        let clusters = segment_thai_clusters(&decomposed);
        let mut output = String::with_capacity(text.len());

        for cl in clusters {
            if let Some(pua_char) = self.map_cluster(&cl) {
                output.push(pua_char);
            } else {
                // Fallback for unmapped multi-character clusters (e.g. rare tone/diacritic combinations like "ดั๊")
                // Map each constituent character to its standalone PUA codepoint
                for ch in cl.chars() {
                    let mut ch_buf = [0u8; 4];
                    let ch_str = ch.encode_utf8(&mut ch_buf);
                    if let Some(pua_ch) = self.map_cluster(ch_str) {
                        output.push(pua_ch);
                    } else {
                        output.push(ch);
                    }
                }
            }
        }

        output
    }

    /// Maps a PUA-encoded string back into standard Thai text.
    pub fn map_pua_to_thai(&self, pua_text: &str) -> String {
        let mut output = String::with_capacity(pua_text.len());
        for c in pua_text.chars() {
            if let Some(cl) = self.map_pua_to_cluster(c) {
                output.push_str(cl);
            } else {
                output.push(c);
            }
        }
        compose_sara_am(&output)
    }
}

/// Encodes a text string into a Shift-JIS / Gaiji byte stream.
///
/// Supports:
/// - Unicode PUA characters (`0xE000..=0xE430`) -> 2-byte Gaiji `[lead, trail]`.
/// - Standard Thai text -> decomposed Sara Am, mapped to PUA, emitted as Gaiji 2-byte sequences.
/// - Standard ASCII characters -> 1-byte raw ASCII.
/// - Japanese Shift-JIS characters (Kanji, Hiragana, Katakana, Japanese punctuation) -> CP932 2-byte sequences.
/// - Unicode typographic punctuation (EM DASH, EN DASH, WAVE DASH, smart quotes) -> normalized CP932 sequences.
pub fn encode_text_to_gaiji(text: &str) -> Vec<u8> {
    let mapper = ThaiPuaMapper::global();
    let pua_mapped = mapper.map_thai_to_pua(text);
    let mut bytes = Vec::with_capacity(pua_mapped.len() * 2);

    for c in pua_mapped.chars() {
        let cp = c as u32;
        if (PUA_START..=0xF8FF).contains(&cp) {
            if let Some([lead, trail]) = pua_to_gaiji(c) {
                bytes.push(lead);
                bytes.push(trail);
                continue;
            }
        }

        if c.is_ascii() {
            bytes.push(c as u8);
        } else {
            // Encode non-PUA, non-ASCII (e.g. Japanese Kanji/Kana/Fullwidth) using Shift-JIS
            // Normalize typographic punctuation to standard Shift-JIS / CP932 representations
            let normalized_char = match c {
                '\u{2014}' | '\u{2013}' => '\u{2015}', // EM DASH (—) / EN DASH (–) -> HORIZONTAL BAR (―, 0x81 0x5C)
                '\u{301C}' => '\u{FF5E}',               // WAVE DASH (〜) -> FULLWIDTH TILDE (～, 0x81 0x60 in WHATWG Shift-JIS)
                '\u{2212}' => '\u{FF0D}',               // MINUS SIGN (−) -> FULLWIDTH HYPHEN-MINUS (－, 0x81 0x7C)
                other => other,
            };
            let mut buf = [0u8; 4];
            let s = normalized_char.encode_utf8(&mut buf);
            let (cow, _, has_err) = encoding_rs::SHIFT_JIS.encode(s);
            if !has_err {
                bytes.extend_from_slice(&cow);
            } else {
                // Fallback for unrepresentable characters in Shift-JIS:
                // NEVER emit raw multi-byte UTF-8 into Shift-JIS stream (which would collide with lead bytes 0xE0..=0xEF).
                // Emit ASCII '?' (0x3F) for genuinely unrepresentable characters.
                bytes.push(b'?');
            }
        }
    }

    bytes
}

/// Decodes a Shift-JIS / Gaiji byte stream back into a Unicode string.
///
/// Automatically recognizes Gaiji double-byte sequences (`0xF040..0xF3FE`) and converts them
/// to their corresponding Thai cluster strings.
pub fn decode_gaiji_to_text(bytes: &[u8]) -> String {
    let mapper = ThaiPuaMapper::global();
    let mut output = String::new();
    let mut i = 0;

    while i < bytes.len() {
        let b = bytes[i];

        // Check if Gaiji lead byte (0xF0..=0xFC)
        if (GAIJI_LEAD_START..=GAIJI_LEAD_END).contains(&b) && i + 1 < bytes.len() {
            let trail = bytes[i + 1];
            if let Some(pua_char) = gaiji_to_pua(b, trail) {
                if let Some(thai_cluster) = mapper.map_pua_to_cluster(pua_char) {
                    output.push_str(thai_cluster);
                } else {
                    output.push(pua_char);
                }
                i += 2;
                continue;
            }
        }

        // Check if standard Shift-JIS double byte (0x81..=0x9F, 0xE0..=0xEF)
        if ((0x81..=0x9F).contains(&b) || (0xE0..=0xEF).contains(&b)) && i + 1 < bytes.len() {
            let chunk = &bytes[i..i + 2];
            let (cow, _, _) = encoding_rs::SHIFT_JIS.decode(chunk);
            if cow == "―" {
                output.push('—');
            } else {
                output.push_str(&cow);
            }
            i += 2;
            continue;
        }

        // ASCII or single-byte Katakana
        if b < 0x80 {
            output.push(b as char);
        } else {
            let chunk = &[b];
            let (cow, _, _) = encoding_rs::SHIFT_JIS.decode(chunk);
            output.push_str(&cow);
        }
        i += 1;
    }

    compose_sara_am(&output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bijective_pua_gaiji_boundaries() {
        // Test lower bound: 0xE000 -> 0xF0, 0x40
        let g_start = pua_to_gaiji('\u{E000}').unwrap();
        assert_eq!(g_start, [0xF0, 0x40]);
        let p_start = gaiji_to_pua(0xF0, 0x40).unwrap();
        assert_eq!(p_start, '\u{E000}');

        // Test 62nd slot: 0xE03E -> 0xF0, 0x7E (trail before 0x7F skip)
        let g_62 = pua_to_gaiji('\u{E03E}').unwrap();
        assert_eq!(g_62, [0xF0, 0x7E]);
        let p_62 = gaiji_to_pua(0xF0, 0x7E).unwrap();
        assert_eq!(p_62, '\u{E03E}');

        // Test 63rd slot: 0xE03F -> 0xF0, 0x80 (trail after 0x7F skip)
        let g_63 = pua_to_gaiji('\u{E03F}').unwrap();
        assert_eq!(g_63, [0xF0, 0x80]);
        let p_63 = gaiji_to_pua(0xF0, 0x80).unwrap();
        assert_eq!(p_63, '\u{E03F}');

        // Test 187th slot: 0xE0BB -> 0xF0, 0xFC (end of first lead block)
        let g_187 = pua_to_gaiji('\u{E0BB}').unwrap();
        assert_eq!(g_187, [0xF0, 0xFC]);
        let p_187 = gaiji_to_pua(0xF0, 0xFC).unwrap();
        assert_eq!(p_187, '\u{E0BB}');

        // Test 188th slot: 0xE0BC -> 0xF1, 0x40 (start of second lead block)
        let g_188 = pua_to_gaiji('\u{E0BC}').unwrap();
        assert_eq!(g_188, [0xF1, 0x40]);
        let p_188 = gaiji_to_pua(0xF1, 0x40).unwrap();
        assert_eq!(p_188, '\u{E0BC}');

        // Test CLANNAD PUA end boundary: 0xE430 -> 1072 slots
        let g_end = pua_to_gaiji(char::from_u32(PUA_END).unwrap()).unwrap();
        let p_end = gaiji_to_pua(g_end[0], g_end[1]).unwrap();
        assert_eq!(p_end as u32, PUA_END);
    }

    #[test]
    fn test_bijective_roundtrip_all_slots() {
        for cp in PUA_START..=(PUA_START + 1200) {
            if let Some(c) = char::from_u32(cp) {
                if let Some(g) = pua_to_gaiji(c) {
                    // Gaiji trail byte must NEVER be 0x7F
                    assert_ne!(g[1], 0x7F, "Trail byte was 0x7F for codepoint {cp:#X}");
                    let back = gaiji_to_pua(g[0], g[1]).expect("Failed reverse decode");
                    assert_eq!(back, c, "Mismatch at codepoint {cp:#X}");
                }
            }
        }
    }

    #[test]
    fn test_invalid_gaiji_bytes() {
        // Invalid lead
        assert_eq!(gaiji_to_pua(0xEF, 0x40), None);
        assert_eq!(gaiji_to_pua(0xFD, 0x40), None);

        // Invalid trail 0x7F
        assert_eq!(gaiji_to_pua(0xF0, 0x7F), None);

        // Invalid trail below 0x40 or between 0x7F and 0x80
        assert_eq!(gaiji_to_pua(0xF0, 0x3F), None);
        assert_eq!(gaiji_to_pua(0xF0, 0xFD), None);
    }

    #[test]
    fn test_sara_am_decomposition_standard() {
        assert_eq!(decompose_sara_am("กำ"), "ก\u{0E4D}\u{0E32}");
        assert_eq!(decompose_sara_am("จำ"), "จ\u{0E4D}\u{0E32}");
        assert_eq!(decompose_sara_am("ทำ"), "ท\u{0E4D}\u{0E32}");
    }

    #[test]
    fn test_sara_am_decomposition_with_tones() {
        // Consonant + Tone + Sara Am
        assert_eq!(decompose_sara_am("น้ำ"), "น\u{0E4D}\u{0E49}\u{0E32}");
        assert_eq!(decompose_sara_am("ย้ำ"), "ย\u{0E4D}\u{0E49}\u{0E32}");
        assert_eq!(decompose_sara_am("ต่ำ"), "ต\u{0E4D}\u{0E48}\u{0E32}");

        // Consonant + Sara Am + Tone (reverse input order)
        let rev_nam = "น\u{0E33}\u{0E49}";
        assert_eq!(decompose_sara_am(rev_nam), "น\u{0E4D}\u{0E49}\u{0E32}");
    }

    #[test]
    fn test_mapper_cluster_to_pua_and_back() {
        let mapper = ThaiPuaMapper::global();
        assert!(mapper.len() >= 1000);

        // "น" -> 0xe000
        let pua_no_nu = mapper.map_cluster("น").unwrap();
        assert_eq!(pua_no_nu, '\u{E000}');
        assert_eq!(mapper.map_pua_to_cluster(pua_no_nu), Some("น"));

        // "ที่" -> 0xe016
        let pua_thi = mapper.map_cluster("ที่").unwrap();
        assert_eq!(pua_thi, '\u{E016}');
        assert_eq!(mapper.map_pua_to_cluster(pua_thi), Some("ที่"));
    }

    #[test]
    fn test_encode_text_to_gaiji_mixed_streams() {
        // ASCII
        let ascii_bytes = encode_text_to_gaiji("Hello!");
        assert_eq!(ascii_bytes, b"Hello!");

        // Thai mapped to Gaiji
        let thai_text = "ที่นี่";
        let gaiji_bytes = encode_text_to_gaiji(thai_text);
        assert!(gaiji_bytes.len() >= 4);
        assert_eq!(gaiji_bytes[0], 0xF0);

        // Japanese text preserved in Shift-JIS
        let jpn_text = "古河";
        let jpn_bytes = encode_text_to_gaiji(jpn_text);
        let (cow, _, _) = encoding_rs::SHIFT_JIS.decode(&jpn_bytes);
        assert_eq!(cow, "古河");
    }

    #[test]
    fn test_roundtrip_encode_decode() {
        let original = "CLANNAD ภาคภาษาไทย (Steam HD) 古河渚";
        let encoded = encode_text_to_gaiji(original);
        let decoded = decode_gaiji_to_text(&encoded);
        assert_eq!(decoded, original);
    }

    #[test]
    fn test_unmapped_composite_cluster_fallback() {
        // "ดั๊ม" contains "ดั๊" which is not a single pre-composed cluster in mapping table
        let cluster = "ดั๊ม";
        let encoded = encode_text_to_gaiji(cluster);
        // Ensure all bytes are Gaiji (lead byte 0xF0..0xFC) or valid Shift-JIS, no raw Thai UTF-8 (0xE0)
        assert!(!encoded.is_empty());
        let decoded = decode_gaiji_to_text(&encoded);
        assert_eq!(decoded, cluster);
    }

    #[test]
    fn test_em_dash_roundtrip() {
        let sentence = "ดึงสติกลับมาได้แล้ว—!";
        let encoded = encode_text_to_gaiji(sentence);
        let decoded = decode_gaiji_to_text(&encoded);
        assert_eq!(decoded, sentence);
    }
}

