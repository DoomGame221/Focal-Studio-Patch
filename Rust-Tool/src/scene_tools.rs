//! Two scene-level helpers that used to be Python scripts in the repo root,
//! ported on 2026-09-26 so the whole pipeline lives in one binary.
//!
//! * [`regen_org`] regenerates a scene's `.org` so it carries `#line`
//!   directives. `compile` refuses to build a scene without them and prints the
//!   command to run; having that command be a separate Python script meant the
//!   tool reporting the problem could not fix it.
//! * [`queue`] ranks the untranslated scenes by how many dialogue slots still
//!   need a translator.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

// ---------------------------------------------------------------- regen-org

/// The Thai font needs a taller cell than the Japanese one, so `Gameexe.ini`'s
/// `#WINDOW.000.MOJI_SIZE` was raised from the stock 36 to 49.
const STOCK_MOJI_SIZE: f64 = 36.0;
const MOJI_SIZE: f64 = 49.0;

/// Rescales every in-bytecode font size by `MOJI_SIZE / STOCK_MOJI_SIZE`.
///
/// A few scenes set a size of their own inside the bytecode as
/// `intA[1000] = N * 115` feeding `\size{intA[1001]}`, and those Ns have to be
/// scaled by the same ratio or the shout they style renders at the old size,
/// visibly smaller than the body text around it.
///
/// This belongs in the regeneration, not in the `.org`: a fresh disassembly
/// always carries the stock numbers. The scaling started life as a hand-edit on
/// top of the file, so the first regeneration threw it away without a word and
/// SEEN0415's "HYAAAAAGH!!" came back small.
fn scale_font_sizes(text: &str) -> (String, Vec<(u32, u32)>) {
    const TAIL: &str = " * 115";
    let mut out = String::with_capacity(text.len());
    let mut changes = Vec::new();

    for line in text.split_inclusive('\n') {
        // Looking for `intA[<digits>] = <digits> * 115`.
        let rewritten = (|| {
            let eq = line.find("] = ")?;
            if !line.trim_start().starts_with("intA[") {
                return None;
            }
            let rest = &line[eq + "] = ".len()..];
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            if digits.is_empty() || !rest[digits.len()..].starts_with(TAIL) {
                return None;
            }
            let base: u32 = digits.parse().ok()?;
            let scaled = (f64::from(base) * MOJI_SIZE / STOCK_MOJI_SIZE).round() as u32;
            if scaled == base {
                return None;
            }
            changes.push((base, scaled));
            Some(format!(
                "{}{scaled}{}",
                &line[..eq + "] = ".len()],
                &rest[digits.len()..]
            ))
        })();
        out.push_str(rewritten.as_deref().unwrap_or(line));
    }
    (out, changes)
}

/// The `#res<N>` ids referenced by a script, in file order.
fn resource_refs(text: &str) -> Vec<u32> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some(at) = rest.find("#res<") {
            rest = &rest[at + "#res<".len()..];
            if let Some(close) = rest.find('>') {
                if let Ok(id) = rest[..close].parse::<u32>() {
                    out.push(id);
                }
                rest = &rest[close..];
            } else {
                break;
            }
        }
    }
    out
}

pub struct RegenOutcome {
    pub scene: String,
    pub line_directives: usize,
    pub font_changes: Vec<(u32, u32)>,
    /// None when the scene was accepted; Some(reason) when it was refused.
    pub refused: Option<String>,
}

/// Regenerates one scene's `.org` from the baseline container.
///
/// The fresh disassembly comes out as CP932 with a `.sjs` resource reference,
/// so the header is rewritten to UTF-8 and `.utf` -- exactly the shape of
/// `SEEN6416.org`, the one `-g` org proven to work in-game.
#[allow(clippy::too_many_arguments)]
pub fn regen_org(
    scene: &str,
    kprl: &Path,
    kfn: &Path,
    baseline: &Path,
    decompiled: &Path,
    root: &Path,
    apply: bool,
) -> Result<RegenOutcome> {
    let num = scene.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let tmp = std::env::temp_dir().join("_clannad_regen_org");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;

    // No `-f`: SEEN6416.org, the one -g org proven to work in-game, was made
    // without it and leaves opcodes unnamed as `op<0:003:00205, 0>`. That exact
    // spelling is what `compile_scene` counts to know the page breaks were
    // hoisted out of the resource strings. Passing -f names them instead, the
    // count comes back 0, and every trailing \p is dropped with nothing left to
    // provide it.
    let out = Command::new(kprl)
        .arg("-d")
        .arg("-g")
        .arg("-o")
        .arg(&tmp)
        .arg("-kfn")
        .arg(kfn)
        .arg(baseline)
        .arg(num)
        .current_dir(root)
        .output()?;

    let fresh_path = tmp.join(format!("{scene}.org"));
    if !fresh_path.exists() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Ok(RegenOutcome {
            scene: scene.to_string(),
            line_directives: 0,
            font_changes: Vec::new(),
            refused: Some(format!(
                "kprl produced no .org ({})",
                err.chars().take(120).collect::<String>()
            )),
        });
    }

    let fresh_bytes = fs::read(&fresh_path)?;
    let (fresh, _) = crate::decode_text_auto(&fresh_bytes);
    let current_path = decompiled.join(format!("{scene}.org"));
    let current = crate::read_utf8_lossy(&current_path)?;

    // The two passes name opcodes differently, so the instruction text cannot
    // be compared line for line. The `#res<N>` sequence is the thing that has
    // to agree: it is what ties the bytecode to our translated resource file.
    let a = resource_refs(&current);
    let b = resource_refs(&fresh);
    if a != b {
        return Ok(RegenOutcome {
            scene: scene.to_string(),
            line_directives: 0,
            font_changes: Vec::new(),
            refused: Some(format!(
                "resource references differ ({} vs {}) - NOT replaced",
                a.len(),
                b.len()
            )),
        });
    }
    if a.len() != a.iter().collect::<BTreeSet<_>>().len() {
        return Ok(RegenOutcome {
            scene: scene.to_string(),
            line_directives: 0,
            font_changes: Vec::new(),
            refused: Some("duplicate resource references - NOT replaced".to_string()),
        });
    }

    let line_directives = fresh.matches("\n#line ").count();
    let fresh = fresh.replacen("{-# cp cp932 #-", "{-# cp utf8 #-", 1);
    let fresh = fresh.replacen(
        &format!("#resource '{scene}.sjs'"),
        &format!("#resource '{scene}.utf'"),
        1,
    );
    let (fresh, font_changes) = scale_font_sizes(&fresh);

    if apply {
        let backup = decompiled.join(format!(
            "{scene}.org.pre-line-info-{}.bak",
            crate::timestamp_tag()
        ));
        fs::copy(&current_path, &backup)?;
        fs::write(&current_path, fresh.replace("\r\n", "\n").as_bytes())?;
    }

    Ok(RegenOutcome {
        scene: scene.to_string(),
        line_directives,
        font_changes,
        refused: None,
    })
}

// -------------------------------------------------------------------- queue

/// Scenes the compiler refuses to rebuild: `compile_scene` packs their genuine
/// bytecode straight through, because recompiling them crashes or freezes the
/// game. Thai written into them has no effect at all. Keep in step with
/// `system_subroutines` in main.rs.
pub const BLOCKED: &[&str] = &[
    "SEEN0001", "SEEN9032", "SEEN9033", "SEEN9034", "SEEN9075", "SEEN9820", "SEEN9999",
];

/// Slots that stay in English on purpose, so a scene is not offered again as
/// unfinished work. SEEN9074 is a flip-book, not dialogue: its `You Are Dead!` /
/// `You Are Die!` frames are an arcade game-over card whose joke IS the broken
/// English, they arrive one English word at a time, and the slide is made out of
/// the leading ideographic spaces.
/// SEEN0422 keeps three: Sunohara showing off his English ("I, am, pretty,
/// dog." / "It's miracle!!"). The joke IS that the English is broken, and
/// Tomoya's next line says there is too much wrong with it to know where to
/// start -- rendering it in Thai would leave that line answering nothing.
pub const KEPT_ENGLISH: &[(&str, usize)] = &[("SEEN9074", 40), ("SEEN0422", 3)];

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
    /// player sees English. SEEN0423 is fully translated and still counts as
    /// remaining, which is the honest number: progress here means what reaches
    /// the player, not what has been typed.
    pub fn translated(&self) -> bool {
        self.left == 0 && !self.blocked
    }
}

/// Strips the engine furniture a translator never touches, so what is left is
/// prose or nothing.
///
/// Brace counting, not a regex: `\{\m{B}}` nests, and matching `\\\{[^}]*\}`
/// left a stray `}` behind that then read as English prose and kept finished
/// scenes on the queue forever.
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
        // The command name, which is NOT always one letter: `\shake{3}` and
        // `\size{}` are both real, and assuming a single letter left "hake{3}"
        // in the text as apparent English prose.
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
        let is_thai = crate::contains_thai(&text);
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
                // A real slot still carrying English: this is the work left,
                // and `chars` measures only that, so a finished scene is 0.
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
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default().to_string();
        let current = crate::read_utf8_lossy(&path)?;
        rows.push(profile_scene(&stem, &current));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_speaker_tag_leaves_no_stray_brace() {
        // The regex version left the outer `}` behind, which then read as
        // English prose and kept finished scenes on the queue forever.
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

    #[test]
    fn font_sizes_scale_by_the_window_ratio() {
        let (out, changes) = scale_font_sizes("intA[1000] = 36 * 115\n");
        assert_eq!(out, "intA[1000] = 49 * 115\n");
        assert_eq!(changes, vec![(36, 49)]);
        // 40 -> 54 and 22 -> 30, the other two sizes the scenes use.
        let (_, changes) = scale_font_sizes("intA[1000] = 40 * 115\nintA[1] = 22 * 115\n");
        assert_eq!(changes, vec![(40, 54), (22, 30)]);
    }

    #[test]
    fn unrelated_int_assignments_are_left_alone() {
        let src = "intF[1101] = 0\nintA[1000] = 36 * 200\n";
        let (out, changes) = scale_font_sizes(src);
        assert_eq!(out, src);
        assert!(changes.is_empty());
    }

    #[test]
    fn resource_refs_are_read_in_order() {
        assert_eq!(resource_refs("#res<0003>\nfarcall\n#res<0004>"), vec![3, 4]);
    }
}
