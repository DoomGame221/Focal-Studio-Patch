//! Pure Rust Thai VWF Word-Wrapper backed by bundled ICU dictionary (`assets/thai_wordlist_icu.txt`)
//! and `pua_advance_units` metrics (`assets/thai_pua_mapping.json`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

use crate::pua::{decompose_sara_am, segment_thai_clusters, ThaiPuaMapper};

static EMBEDDED_WORDLIST: &str = include_str!("../../assets/thai_wordlist_icu.txt");
static EMBEDDED_MAPPING: &str = include_str!("../../assets/thai_pua_mapping.json");

#[derive(Default)]
struct TrieNode {
    is_word: bool,
    children: HashMap<char, Box<TrieNode>>,
}

/// Prefix-tree Thai dictionary supporting longest-match segmentation.
pub struct ThaiWordDict {
    root: TrieNode,
}

impl ThaiWordDict {
    /// Returns the shared global ICU wordlist dictionary (`assets/thai_wordlist_icu.txt`).
    pub fn global() -> &'static Self {
        static INSTANCE: OnceLock<ThaiWordDict> = OnceLock::new();
        INSTANCE.get_or_init(|| {
            let mut dict = Self::new();
            dict.load_str(EMBEDDED_WORDLIST);
            dict
        })
    }

    pub fn new() -> Self {
        let mut dict = Self {
            root: TrieNode::default(),
        };
        for word in ["ฉัน", "เธอ", "เขา", "คุณ", "เรา", "ครับ", "ค่ะ", "นะ", "ไม่", "ใช่", "ได้", "แล้ว"] {
            dict.insert(word);
        }
        dict
    }

    pub fn load_str(&mut self, content: &str) {
        for line in content.lines() {
            let w = line.trim();
            if !w.is_empty() && !w.starts_with('#') {
                self.insert(w);
            }
        }
    }

    pub fn insert(&mut self, word: &str) {
        if word.is_empty() {
            return;
        }
        let mut cur = &mut self.root;
        for ch in word.chars() {
            cur = cur.children.entry(ch).or_default();
        }
        cur.is_word = true;
    }

    /// Greedy maximal-matching Thai word segmentation (preserving non-Thai runs).
    pub fn segment(&self, text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let mut tokens = Vec::new();
        let mut i = 0;

        while i < chars.len() {
            let c = chars[i];
            if !is_thai_char(c) {
                let start = i;
                while i < chars.len() && !is_thai_char(chars[i]) {
                    if chars[i].is_whitespace() != chars[start].is_whitespace() {
                        break;
                    }
                    i += 1;
                }
                tokens.push(chars[start..i].iter().collect());
                continue;
            }

            let mut cur = &self.root;
            let mut last_match_end = None;
            let mut j = i;
            while j < chars.len() {
                if let Some(next) = cur.children.get(&chars[j]) {
                    cur = next;
                    j += 1;
                    if cur.is_word {
                        last_match_end = Some(j);
                    }
                } else {
                    break;
                }
            }

            let end = last_match_end.unwrap_or(i + 1);
            tokens.push(chars[i..end].iter().collect());
            i = end;
        }

        tokens
    }
}

impl Default for ThaiWordDict {
    fn default() -> Self {
        Self::new()
    }
}

/// Metrics & dictionary context for VWF display-cell line wrapping.
#[derive(Clone)]
pub struct WordWrapContext {
    pub pua_advance_units: HashMap<char, u16>,
    pub vwf_cell_units: f64,
    pub max_cells: f64,
}

impl WordWrapContext {
    /// Loads VWF metrics from embedded `assets/thai_pua_mapping.json`.
    pub fn embedded() -> Self {
        Self::from_json_str(EMBEDDED_MAPPING)
    }

    /// Loads VWF metrics from an optional file path (falling back to embedded JSON).
    pub fn from_optional_path(path: Option<&Path>) -> Self {
        if let Some(p) = path {
            if let Ok(raw) = std::fs::read_to_string(p) {
                return Self::from_json_str(&raw);
            }
        }
        Self::embedded()
    }

    pub fn from_json_str(json_str: &str) -> Self {
        let mut pua_advance_units = HashMap::new();
        let mut vwf_cell_units = 629.0f64;

        if let Ok(val) = serde_json::from_str::<serde_json::Value>(json_str) {
            if let Some(cell) = val.get("vwf_cell_units").and_then(|v| v.as_f64()) {
                if cell > 100.0 {
                    vwf_cell_units = cell;
                }
            }
            if let Some(obj) = val.get("pua_advance_units").and_then(|v| v.as_object()) {
                for (hex_str, adv_val) in obj {
                    let clean = hex_str.trim_start_matches("0x").trim_start_matches("0X");
                    if let (Ok(cp), Some(adv)) = (u32::from_str_radix(clean, 16), adv_val.as_u64()) {
                        if let Some(ch) = char::from_u32(cp) {
                            pua_advance_units.insert(ch, adv as u16);
                        }
                    }
                }
            }
        }

        let max_cells = match std::env::var("CLANNAD_TH_WRAP_CELLS") {
            Ok(v) => v.trim().parse::<f64>().ok().filter(|&n| n > 0.0).unwrap_or(44.5),
            Err(_) => 44.5,
        };

        Self {
            pua_advance_units,
            vwf_cell_units,
            max_cells,
        }
    }

    /// Computes width in RealLive nominal cells matching `Rust-Tool/src/main.rs::display_cells`.
    pub fn display_cells(&self, s: &str, mapper: &ThaiPuaMapper) -> f64 {
        let pua = mapper.map_thai_to_pua(s);
        if !self.pua_advance_units.is_empty() && self.vwf_cell_units > 100.0 {
            pua.chars()
                .map(|ch| {
                    if let Some(&adv) = self.pua_advance_units.get(&ch) {
                        (adv as f64) / self.vwf_cell_units
                    } else if ch.is_ascii() {
                        500.0 / self.vwf_cell_units
                    } else {
                        1000.0 / self.vwf_cell_units
                    }
                })
                .sum()
        } else {
            let decomposed = decompose_sara_am(s);
            let mut cells = 0.0f64;
            for cl in segment_thai_clusters(&decomposed) {
                if cl.chars().all(|c| c.is_ascii()) {
                    cells += 0.5 * (cl.len() as f64);
                } else {
                    cells += 1.0;
                }
            }
            cells
        }
    }

    /// Inserts explicit `\n` breaks at Thai word boundaries while preserving inline `\tag{...}` tokens.
    pub fn wrap_thai_for_display(&self, text: &str, mapper: &ThaiPuaMapper) -> String {
        let dict = ThaiWordDict::global();
        let mut out = String::with_capacity(text.len() + 16);
        let mut used = 0.0f64;

        for part in split_tags(text) {
            if part.starts_with('\\') {
                if part == "\\n" || part == "\\r" || part == "\\p" {
                    used = 0.0;
                }
                out.push_str(&part);
                continue;
            }
            if !part.chars().any(is_thai_char) {
                used += self.display_cells(&part, mapper);
                out.push_str(&part);
                continue;
            }

            let mut words: Vec<String> = Vec::new();
            for token in dict.segment(&part) {
                let joins_back = starts_with_dependent_sign(&token)
                    || is_trailing_punctuation(&token)
                    || words
                        .last()
                        .is_some_and(|w| ends_with_leading_vowel(w) || ends_with_dangling_vowel(w));
                match words.last_mut() {
                    Some(prev) if joins_back => prev.push_str(&token),
                    _ => words.push(token),
                }
            }

            for word in words {
                let w = self.display_cells(&word, mapper);
                let is_space = !word.is_empty() && word.chars().all(char::is_whitespace);
                let overflows = used + w >= self.max_cells;
                if used > 0.0 && overflows {
                    out.push_str("\\n");
                    used = 0.0;
                    if is_space {
                        continue;
                    }
                }
                out.push_str(&word);
                used += w;
            }
        }

        out
    }
}

#[inline]
fn is_thai_char(c: char) -> bool {
    ('\u{0E00}'..='\u{0E7F}').contains(&c)
}

fn starts_with_dependent_sign(s: &str) -> bool {
    matches!(
        s.chars().next(),
        Some('\u{0E31}'..='\u{0E3A}') | Some('\u{0E45}'..='\u{0E4E}')
    )
}

fn ends_with_leading_vowel(s: &str) -> bool {
    matches!(s.chars().last(), Some('\u{0E40}'..='\u{0E44}'))
}

fn ends_with_dangling_vowel(s: &str) -> bool {
    matches!(
        s.chars().last(),
        Some('\u{0E31}' | '\u{0E36}' | '\u{0E37}' | '\u{0E3A}' | '\u{0E4D}')
    )
}

fn is_trailing_punctuation(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| {
            matches!(
                c,
                '.' | ',' | '!' | '?' | ':' | ';' | ')' | ']' | '}'
                    | '\u{3002}' | '\u{3001}' | '\u{FF0E}' | '\u{FF0C}'
                    | '\u{FF01}' | '\u{FF1F}' | '\u{FF1A}' | '\u{FF1B}'
                    | '\u{FF09}' | '\u{2026}' | '\u{2015}'
            )
        })
}

/// Splits a `.utf` dialogue string into plain-text segments and `\tag` / `\tag{...}` control tokens.
pub fn split_tags(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut plain_start = 0usize;

    let flush_plain = |parts: &mut Vec<String>, start: usize, end: usize| {
        if end > start {
            parts.push(chars[start..end].iter().collect());
        }
    };

    while i < chars.len() {
        if chars[i] != '\\' || i + 1 >= chars.len() {
            i += 1;
            continue;
        }
        let next = chars[i + 1];
        if matches!(next, '\\' | '"' | '\'' | '{' | '<' | '/' | '-') {
            // Escaped punctuation (except \{speaker} which is also a non-wrapping speaker tag)
            if next == '{' {
                if let Some(close) = chars[i + 2..].iter().position(|&c| c == '}') {
                    let close_idx = i + 2 + close;
                    // Look for inner \m{...} / \l{...} inside \{...}: keep searching until matching outer }
                    let mut depth = 1usize;
                    let mut j = i + 2;
                    while j < chars.len() && depth > 0 {
                        if chars[j] == '{' {
                            depth += 1;
                        } else if chars[j] == '}' {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        j += 1;
                    }
                    let end_idx = if depth == 0 { j } else { close_idx };
                    flush_plain(&mut parts, plain_start, i);
                    parts.push(chars[i..=end_idx].iter().collect());
                    i = end_idx + 1;
                    plain_start = i;
                    continue;
                }
            }
            i += 2;
            continue;
        }

        if next.is_ascii_alphabetic() {
            flush_plain(&mut parts, plain_start, i);
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j < chars.len() && chars[j] == '{' {
                if let Some(close) = chars[j + 1..].iter().position(|&c| c == '}') {
                    j = j + 1 + close + 1;
                }
            }
            parts.push(chars[i..j].iter().collect());
            i = j;
            plain_start = i;
            continue;
        }

        i += 1;
    }

    flush_plain(&mut parts, plain_start, chars.len());
    parts
}
