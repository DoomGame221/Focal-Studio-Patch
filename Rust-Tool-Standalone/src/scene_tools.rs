//! Scene-level translation progress queue (`queue` command).
//!
//! Ranks the untranslated scenes by how many dialogue slots still need a
//! translator, distinguishing real prose from engine furniture (`\p`, `\size{}`,
//! `\s{...}`) and punctuation-only slots.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use crate::pua::is_thai_char;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Scenes whose genuine bytecode is always packed through untouched because
/// modifying/recompiling them crashes or freezes the game. Thai written into
/// their `.utf` has no effect at all. Keep in step with `PROTECTED_SYSTEM_SCENE_IDS`.
pub const BLOCKED: &[&str] = &[
    "SEEN0001", "SEEN9032", "SEEN9033", "SEEN9034", "SEEN9075", "SEEN9820", "SEEN9999",
];

/// Slots that stay in English on purpose, so a scene is not offered again as
/// unfinished work. SEEN9074 is a flip-book arcade game-over card (`You Are Dead!`),
/// and SEEN0422 keeps three broken English jokes from Sunohara.
pub const KEPT_ENGLISH: &[(&str, usize)] = &[("SEEN9074", 40), ("SEEN0422", 3)];

#[derive(Debug, Clone)]
pub struct SceneStats {
    pub scene: String,
    pub slots: usize,
    /// Slots carrying at least one Thai codepoint.
    pub thai: usize,
    /// Slots that are punctuation only.
    pub symbolic: usize,
    /// Slots with nothing left once the furniture is stripped.
    pub blank: usize,
    /// Slots holding actual prose - the ones a translator has to read.
    pub real: usize,
    /// Prose slots still carrying English.
    pub left: usize,
    pub chars: usize,
    pub kept_english: usize,
    pub blocked: bool,
    pub first_english: String,
}

impl SceneStats {
    /// A BLOCKED scene is never counted as done however much Thai its `.utf`
    /// holds, because the compiler packs the genuine bytecode through and the
    /// player sees English.
    pub fn translated(&self) -> bool {
        self.left == 0 && !self.blocked
    }
}

fn read_utf8_lossy(path: &Path) -> Result<String> {
    Ok(String::from_utf8_lossy(&fs::read(path)?).into_owned())
}

fn contains_thai(s: &str) -> bool {
    s.chars().any(is_thai_char)
}

/// Strips the engine furniture a translator never touches, so what is left is
/// prose or nothing.
fn strip_furniture(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\\' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        i += 1; // the backslash
        while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
            i += 1;
        }
        if i < chars.len() && chars[i] == '{' {
            let mut depth = 0usize;
            while i < chars.len() {
                match chars[i] {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        } else if i < chars.len() && chars[i] == ' ' {
            i += 1; // the escaped space `\ `
        }
    }
    out
}

/// True when nothing is left but punctuation and whitespace.
fn symbols_only(s: &str) -> bool {
    s.chars().all(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '.' | '…' | '。' | '"' | '\'' | '!' | '?' | '*' | '~' | 'ー' | '─' | '―'
                    | '{' | '}' | '(' | ')' | '（' | '）' | '．' | '！' | '？' | '，' | '、'
                    | '：' | '；' | '　' | '“' | '”'
            )
    })
}

fn profile_scene(scene: &str, current: &str) -> SceneStats {
    let mut slots = 0usize;
    let mut thai = 0usize;
    let mut real = 0usize;
    let mut symbolic = 0usize;
    let mut blank = 0usize;
    let mut left = 0usize;
    let mut chars = 0usize;
    let mut first_english = String::new();

    for (_id, text) in slot_lines(current) {
        slots += 1;
        let is_thai = contains_thai(&text);
        if is_thai {
            thai += 1;
        }
        let stripped = strip_furniture(&text);
        let body = stripped.trim();
        if body.is_empty() {
            blank += 1;
        } else if symbols_only(body) {
            symbolic += 1;
        } else {
            real += 1;
            if !is_thai {
                left += 1;
                chars += body.chars().count();
                if first_english.is_empty() {
                    first_english = body.to_string();
                }
            }
        }
    }

    let kept = KEPT_ENGLISH
        .iter()
        .find(|(s, _)| *s == scene)
        .map(|(_, n)| *n)
        .unwrap_or(0);

    SceneStats {
        scene: scene.to_string(),
        slots,
        thai,
        symbolic,
        blank,
        real,
        left: left.saturating_sub(kept),
        chars,
        kept_english: kept,
        blocked: BLOCKED.contains(&scene),
        first_english,
    }
}

/// `<NNNN> text` lines, as (id, text).
fn slot_lines(text: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if !line.starts_with('<') {
            continue;
        }
        let Some(close) = line.find('>') else { continue };
        let Ok(id) = line[1..close].parse::<u32>() else {
            continue;
        };
        let body = line[close + 1..].strip_prefix(' ').unwrap_or(&line[close + 1..]);
        out.push((id, body.to_string()));
    }
    out
}

/// Profiles every scene in `decompiled`. No reference folder is needed: a slot
/// with no Thai in it still holds the pristine English, which is what the
/// "next English line" column quotes.
pub fn collect(decompiled: &Path) -> Result<Vec<SceneStats>> {
    let mut rows = Vec::new();
    let mut names: Vec<PathBuf> = fs::read_dir(decompiled)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension().and_then(|e| e.to_str()) == Some("utf")
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.starts_with("SEEN") && !s.contains("_temp"))
        })
        .collect();
    names.sort();

    for path in names {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let current = read_utf8_lossy(&path)?;
        rows.push(profile_scene(&stem, &current));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_speaker_tag_leaves_no_stray_brace() {
        assert_eq!(strip_furniture(r"\{\m{B}}").trim(), "");
        assert_eq!(strip_furniture(r"\{風子}หวา...").trim(), "หวา...");
    }

    #[test]
    fn substitution_and_page_break_are_furniture() {
        assert_eq!(strip_furniture(r"\s{strS[1011]}").trim(), "");
        assert_eq!(strip_furniture(r"...done \p").trim(), "...done");
        assert_eq!(strip_furniture(r"*Whack*\shake{3}").trim(), "*Whack*");
    }

    #[test]
    fn punctuation_only_slots_need_no_translator() {
        assert!(symbols_only("......"));
        assert!(symbols_only("．．．？"));
        assert!(symbols_only(""));
        assert!(!symbols_only("Snow..."));
    }
}
