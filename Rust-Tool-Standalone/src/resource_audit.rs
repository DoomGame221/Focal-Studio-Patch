//! Structural audit of a translated `.utf` / `.sjs` resource file against the
//! pristine resource that was disassembled straight out of the game.
//!
//! # Why this module exists (SEEN6416 "stray `i` + soft-lock" bug)
//!
//! `rlc` resolves every `#res<NNNN>` reference in the `.org` script against a
//! line in the resource file. If that line exists but carries **no text at
//! all**, `rlc` emits *nothing* for it -- the whole text statement is dropped
//! from the compiled bytecode, silently, without a warning.
//!
//! That is fatal in CLANNAD because of the player-name interpolation pattern:
//!
//! ```text
//! #res<0013>            "\{古河}I'm glad it was you, "
//! farcall (9820, 41)    <- SEEN9820:41 prints \m{B} (the player's name)
//! #res<0014>            "-san."
//! pause
//! ```
//!
//! Blank out `<0014>` and the compiled scene becomes
//! `text -> farcall -> pause`: the engine injects the name and then finds no
//! trailing text to close the line, renders a stray glyph and stops advancing.
//! SEEN6416 shipped with **12** such blank slots -- 10 of them sitting exactly
//! on a `farcall (9820, 41)` site -- which is what soft-locked the bakery
//! dinner scene.
//!
//! Verified empirically by recompiling SEEN6416 with rldev-go and
//! disassembling the result:
//!
//! | `<0014>` content | text statements in bytecode |
//! |------------------|-----------------------------|
//! | `-san.` (原文)    | 652 (baseline)              |
//! | `` (blank)       | 651  **statement deleted**  |
//! | `\ `             | 652 OK                      |
//! | `　` (U+3000)     | 652 OK                      |
//! | `.`              | 652 OK                      |
//!
//! So the repair is simply "never leave the slot empty"; `\ ` is used because
//! that is what the original English script itself puts in the continuation
//! slots around a name insertion.
//!
//! The audit also reports (as warnings, never fatal) the other defects found
//! in the same investigation: lost `\p` page breaks, speaker tags that drifted
//! out of sync with the script, `#character` names corrupted by a broken
//! Shift-JIS round-trip (`古河` -> `古Í`), and doubled `\r\r\n` line endings.

use encoding_rs::SHIFT_JIS;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// One parsed resource file.
#[derive(Debug, Default, Clone)]
pub struct Resource {
    /// Raw `#character '...'` header lines, in file order.
    pub character_decls: Vec<String>,
    /// `<NNNN>` slot index -> the text that follows `"> "`, untrimmed.
    pub lines: BTreeMap<u32, String>,
    /// Number of `\r\r\n` (doubled carriage return) sequences in the file.
    pub double_cr: usize,
}

/// Splits a `<NNNN> text` line into its index and its text.
///
/// Mirrors `dialog_line` in `main.rs` but tolerates a slot written without the
/// space after `>` (`<0014>`), which is exactly how a hand-edited blank slot
/// tends to end up on disk.
pub fn parse_slot(line: &str) -> Option<(u32, &str)> {
    let line = line.strip_suffix('\r').unwrap_or(line);
    let rest = line.strip_prefix('<')?;
    let close = rest.find('>')?;
    let digits = &rest[..close];
    if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let index: u32 = digits.parse().ok()?;
    let text = &rest[close + 1..];
    let text = text.strip_prefix(' ').unwrap_or(text);
    Some((index, text))
}

/// The two resource slots adjacent to one `farcall (9820, 4X)` name
/// interpolation: the slot immediately before it (needs a *trailing* space
/// if the translation ends right at the insertion point) and the slot
/// immediately after (needs a *leading* space if the translation starts
/// right at it). Either side can be `None` if the farcall sits at the very
/// start/end of the resource's `#res<>` run.
#[derive(Debug, Clone, Copy, Default)]
pub struct NameInsertionSite {
    pub before: Option<u32>,
    pub after: Option<u32>,
}

/// Scans a `.org` script for every `farcall (9820, 4X)` name-insertion call
/// (see the module doc comment) and returns the `#res<NNNN>` slots
/// immediately before and after each one, in file order.
///
/// The engine concatenates the interpolated player/character name directly
/// into the text stream with **zero automatic whitespace** on either side --
/// a translated slot butting right up against one of these sites needs its
/// own space typed into the resource text, exactly the way the English
/// original does it naturally (e.g. `"...you, "` before the name, or the
/// name followed directly by `"-kun"` with no space when it's meant to
/// attach as a suffix -- so only the SIDE that's actually touching prose
/// needs fixing, never both unconditionally).
///
/// A short look-ahead/look-behind (skipping nothing else meaningful, matching
/// how kidoku comments sit between `#res<>` and the opcode that consumes it)
/// mirrors the one-line gap seen in practice.
pub fn find_name_insertion_sites(org_text: &str) -> Vec<NameInsertionSite> {
    let lines: Vec<&str> = org_text.lines().collect();

    fn nearest_res_id(lines: &[&str], start: usize, step: isize) -> Option<u32> {
        let mut i = start as isize;
        for _ in 0..3 {
            i += step;
            if i < 0 || i as usize >= lines.len() {
                return None;
            }
            let trimmed = lines[i as usize].trim();
            if let Some(rest) = trimmed.strip_prefix("#res<") {
                let close = rest.find('>')?;
                return rest[..close].parse::<u32>().ok();
            }
            if trimmed.starts_with("{- kidoku") {
                continue;
            }
            return None;
        }
        None
    }

    // The engine splices two kinds of text into the stream with no whitespace
    // of its own: the player's name (`farcall (9820, 4X)`) and a literal word
    // (`(9820, 3, special<1>('...'))`, in any of the three spellings the
    // disassembler uses). Only the first was covered here, so a Thai slot
    // butting against a WORD splice never got its space and shipped glued --
    // CLANNAD SEEN0423 printed "Ikkokudouเหรอ?" and "kotatsuหรือไม่ก็..."
    // in-game on 2026-09-29.
    fn splices_text(trimmed: &str) -> bool {
        if trimmed.starts_with("farcall (9820, 4") {
            return true;
        }
        let Some(at) = trimmed.find("(9820,") else {
            return false;
        };
        let head = trimmed[..at].trim_end();
        if !(head == "farcall" || head == "farcall_with" || head.ends_with('>')) {
            return false;
        }
        let args = trimmed[at + "(9820,".len()..].trim_start();
        match args.split_once(',') {
            Some((first, rest)) => {
                first.trim() == "3" && rest.trim_start().starts_with("special<1>(")
            }
            None => false,
        }
    }

    let mut sites = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if !splices_text(line.trim()) {
            continue;
        }
        let before = nearest_res_id(&lines, i, -1);
        let after = nearest_res_id(&lines, i, 1);
        if before.is_some() || after.is_some() {
            sites.push(NameInsertionSite { before, after });
        }
    }
    sites
}

/// Returns every `#res<NNNN>` that the script follows with a call into 9820,
/// i.e. the resources the engine continues with an interpolated name.
///
/// This is the authoritative answer to "does the next resource share a display
/// line with this one?", and the wrapper needs it. The wrapper used to infer it
/// from a trailing space on the resource text, which is how the English writes
/// such an opener (`"It's morning, "`) -- but plenty of pristine lines simply
/// end in stray whitespace. `SEEN2428` has four (`<0048>` `<0053>` `<0075>`
/// `<0084>`), and each one made the wrapper reserve the opener's width plus a
/// phantom name on the FOLLOWING resource, which then broke far too early:
/// `<0085>` came out as "แต่โชค / ร้ายดวงตา…", a break inside a word.
///
/// Deliberately broader than [`find_name_insertion_sites`], which only matches
/// `farcall (9820, 4X)` because the spacing repair it feeds is only correct for
/// the player-name forms. Here every spelling counts, including `farcall_with`
/// and the unnamed `op<0:Jmp:00018, 0>` disassembly of the same call, because
/// they all concatenate onto the same display line -- `SEEN0419` splices the
/// word "kotatsu" with `farcall_with (9820, 3, special<1>('kotatsu'))`.
/// Maps each opener's resource id to the width the splice will occupy, in
/// display cells: `None` for a player-name call, whose text is not in the
/// script, and `Some(cells)` for a literal, whose spelling is right there in
/// the opcode. Reserving a flat guess for a literal was wrong in both
/// directions -- 'Dango' is 2.5 cells, 'Bomb a Head' is 5.5.
pub fn find_name_interpolation_openers(org_text: &str) -> BTreeMap<u32, Option<f64>> {
    // Not every call into 9820 puts text on the line. `(9820, 4,
    // special<0>(N))` sits directly after a resource and is followed by
    // `pause`: it closes the line rather than continuing it, and counting it
    // made the wrapper reserve a name that never arrives. Only two shapes
    // actually interpolate, and both are attested in the scripts:
    //   * `(9820, NN)` -- two arguments, a bare subroutine number. The
    //     player-name calls (41, 42, 45, 46, 47).
    //   * `(9820, 3, special<1>('word'))` -- subroutine 3 splices a literal,
    //     e.g. 'Anpan' in SEEN0415 or 'kotatsu' in SEEN0419.
    /// `None` when the call does not interpolate at all; otherwise the width
    /// to reserve, which is unknown (`None`) for a player name.
    fn interpolates(args: &str) -> Option<Option<f64>> {
        let args = args.trim();
        match args.split_once(',') {
            None => args
                .trim_end_matches(')')
                .trim()
                .parse::<u32>()
                .ok()
                .map(|_| None),
            Some((first, rest)) => {
                if first.trim() != "3" {
                    return None;
                }
                let rest = rest.trim_start().strip_prefix("special<1>(")?;
                // The literal is quoted; anything else is a form we do not
                // know how to measure, so fall back to the name reservation.
                let word = rest
                    .trim_start()
                    .strip_prefix('\'')
                    .and_then(|w| w.split_once('\'').map(|(w, _)| w));
                // Every character the engine splices in here is ASCII, and the
                // compiler charges ASCII half a cell.
                Some(word.map(|w| w.chars().count() as f64 * 0.5))
            }
        }
    }

    let lines: Vec<&str> = org_text.lines().collect();
    let mut openers = BTreeMap::new();
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        let reserve = match trimmed.find("(9820,") {
            Some(at) => {
                let head = trimmed[..at].trim_end();
                if head == "farcall" || head == "farcall_with" || head.ends_with('>') {
                    interpolates(&trimmed[at + "(9820,".len()..])
                } else {
                    None
                }
            }
            None => None,
        };
        let Some(reserve) = reserve else {
            continue;
        };
        // `nearest_res_id` walks back over the `{- kidoku -}` comment that sits
        // between a `#res<>` and the opcode consuming it.
        let mut j = i as isize;
        for _ in 0..3 {
            j -= 1;
            if j < 0 {
                break;
            }
            let prev = lines[j as usize].trim();
            if let Some(rest) = prev.strip_prefix("#res<") {
                if let Some(close) = rest.find('>') {
                    if let Ok(id) = rest[..close].parse::<u32>() {
                        openers.insert(id, reserve);
                    }
                }
                break;
            }
            if !prev.starts_with("{- kidoku") {
                break;
            }
        }
    }

    // A resource followed by `timeExC` and then straight into the NEXT resource
    // -- no `pause` between them -- also keeps printing on the same display
    // line; the opcode is only a timed wait sized to the voice clip. SEEN0424
    // is full of them ("...despite how I might look... " / "and a toilet seat
    // cover."). Nothing is spliced in, so the reservation is zero width, but
    // the opener's used width still has to carry, or the continuation starts
    // counting from column 0 and runs off the line.
    for (i, line) in lines.iter().enumerate() {
        let Some(rest) = line.trim().strip_prefix("#res<") else {
            continue;
        };
        let Some(id) = rest.find('>').and_then(|c| rest[..c].parse::<u32>().ok()) else {
            continue;
        };
        if !lines
            .get(i + 1)
            .is_some_and(|l| l.trim().starts_with("timeExC"))
        {
            continue;
        }
        let continues = lines[i + 2..]
            .iter()
            .find(|l| !l.trim().starts_with("{- kidoku"))
            .is_some_and(|l| l.trim().starts_with("#res<"));
        if continues {
            openers.entry(id).or_insert(Some(0.0));
        }
    }
    openers
}

/// Applies the whitespace fix described on [`find_name_insertion_sites`]:
/// appends a trailing space to each `before` slot and prepends a leading
/// space to each `after` slot, but only where the touching end (a) contains
/// at least one Thai script codepoint and (b) isn't already whitespace, and
/// -- for the `after`/leading side specifically -- doesn't start with `-`
/// (an honorific suffix like `-คุง`/`-ซัง` is meant to attach directly, the
/// same way the English `-kun`/`-san` does). Non-Thai (still-English
/// fallback) slots are left untouched. Returns the rewritten resource text
/// and the list of slot indices that were actually changed.
pub fn fix_name_insertion_spacing(
    resource_text: &str,
    sites: &[NameInsertionSite],
) -> (String, Vec<u32>) {
    let mut before_set: BTreeSet<u32> = BTreeSet::new();
    let mut after_set: BTreeSet<u32> = BTreeSet::new();
    for site in sites {
        if let Some(id) = site.before {
            before_set.insert(id);
        }
        if let Some(id) = site.after {
            after_set.insert(id);
        }
    }
    if before_set.is_empty() && after_set.is_empty() {
        return (resource_text.to_string(), Vec::new());
    }

    let is_thai = |c: char| ('\u{0E00}'..='\u{0E7F}').contains(&c);
    let mut fixed = Vec::new();
    let out: Vec<String> = resource_text
        .split('\n')
        .map(|raw| {
            let had_cr = raw.ends_with('\r');
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let Some((index, text)) = parse_slot(line) else {
                return raw.to_string();
            };

            let needs_trailing = before_set.contains(&index)
                && !text.ends_with(' ')
                && !text.ends_with('\t')
                && text.chars().any(is_thai);
            let needs_leading = after_set.contains(&index)
                && !text.starts_with(' ')
                && !text.starts_with('\t')
                && !text.starts_with('-')
                && text.chars().next().is_some_and(is_thai);

            if !needs_trailing && !needs_leading {
                return raw.to_string();
            }
            fixed.push(index);
            let mut rebuilt = String::new();
            rebuilt.push_str(&format!("<{index:04}> "));
            if needs_leading {
                rebuilt.push(' ');
            }
            rebuilt.push_str(text);
            if needs_trailing {
                rebuilt.push(' ');
            }
            if had_cr {
                rebuilt.push('\r');
            }
            rebuilt
        })
        .collect();
    (out.join("\n"), fixed)
}

/// Extracts the leading speaker tag of a dialogue line, i.e. the `X` in
/// `\{X}...`. Brace-aware so that `\{\m{B}}` yields `\m{B}`.
pub fn speaker_tag(text: &str) -> Option<String> {
    let rest = text.strip_prefix("\\{")?;
    let mut depth = 1usize;
    let mut out = String::new();
    for ch in rest.chars() {
        match ch {
            '{' => {
                depth += 1;
                out.push(ch);
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(out);
                }
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    None
}

/// True when the slot carries nothing the compiler can turn into a statement.
fn is_blank(text: &str) -> bool {
    text.trim().is_empty()
}

fn ends_with_page_break(text: &str) -> bool {
    text.trim_end().ends_with("\\p")
}

/// An engine directive written in the resource text: `\name{arg}`.
///
/// `\m{X}` / `\l{X}` are excluded -- those are player-name slots that belong to
/// the speaker tag, not standalone directives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    pub name: String,
    pub arg: String,
}

/// Extracts the ordered list of `\name{arg}` directives from a slot's text.
pub fn directives(text: &str) -> Vec<Directive> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '\\' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
            j += 1;
        }
        if j == i + 1 || j >= chars.len() || chars[j] != '{' {
            i = j.max(i + 1);
            continue;
        }
        let name: String = chars[i + 1..j].iter().collect();
        let mut k = j + 1;
        let mut arg = String::new();
        while k < chars.len() && chars[k] != '}' {
            arg.push(chars[k]);
            k += 1;
        }
        if k < chars.len() && name != "m" && name != "l" {
            out.push(Directive { name, arg });
        }
        i = k + 1;
    }
    out
}

/// Rewrites the `\name{arg}` directives of `text` so they match `original`,
/// and drops the bare `{...}` group a mistyped directive tends to leave behind.
///
/// SEEN0414 <0139> shipped as `ปัง\shake{2}{2}` where the script says
/// `*Slam*\shake{4}`: rlc compiled the wrong shake amplitude AND turned the
/// leftover `{2}` into an extra text statement, so every `#res<>` after it
/// pointed one line off.
pub fn repair_directives(text: &str, original: &str) -> String {
    let want = directives(original);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut seen = 0usize;
    while i < chars.len() {
        if chars[i] != '\\' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
            j += 1;
        }
        if j == i + 1 || j >= chars.len() || chars[j] != '{' {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let name: String = chars[i + 1..j].iter().collect();
        let mut k = j + 1;
        while k < chars.len() && chars[k] != '}' {
            k += 1;
        }
        if k >= chars.len() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        if name == "m" || name == "l" {
            out.extend(&chars[i..=k]);
            i = k + 1;
            continue;
        }
        match want.get(seen) {
            Some(d) => out.push_str(&format!("\\{}{{{}}}", d.name, d.arg)),
            None => {} // an extra directive the script does not have: drop it
        }
        seen += 1;
        i = k + 1;
        // Drop a bare `{...}` left over from a mistyped directive.
        if i < chars.len() && chars[i] == '{' {
            let mut m = i + 1;
            while m < chars.len() && chars[m] != '}' {
                m += 1;
            }
            if m < chars.len() {
                i = m + 1;
            }
        }
    }
    for d in want.iter().skip(seen) {
        out.push_str(&format!("\\{}{{{}}}", d.name, d.arg));
    }
    out
}

/// Finds `\name\{` -- a control code whose brace got an extra backslash.
///
/// `\size{}` is a font-size reset; written as `\size\{}` the stray backslash
/// makes rlc lex `\{` as a SPEAKER tag and `}` as its closer, so the line
/// compiles into a completely different statement stream. SEEN0414 <0147> and
/// <0174> did this and the scene gained 4 phantom text statements.
fn has_malformed_control_code(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i + 1 < chars.len() {
        if chars[i] == '\\' && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_') {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            if j + 1 < chars.len() && chars[j] == '\\' && chars[j + 1] == '{' {
                return true;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    false
}

/// True when the text ends with a backslash that has no character after it.
///
/// `lexResourceText` in rlc consumes `\X` as an escape, but the final `\` of a
/// line has no `X` to consume, so it falls through and is written into the
/// bytecode as a raw `0x5C`. Inside the quoted string rlc wraps that text in,
/// the RealLive VM reads `0x5C` as an escape for the next byte -- which is the
/// closing `0x22`. The string then runs on into the opcode stream.
///
/// Verified by compiling SEEN0415 twice with rldev-go and diffing the bytes:
///
/// ```text
/// slot text `\`    ->  22 5C 22    <- 0x5C escapes the closing 0x22: VM desyncs
/// slot text `\ `   ->  22 20 22    <- correct: a quoted space
/// ```
fn has_dangling_backslash(text: &str) -> bool {
    let mut trailing = 0usize;
    for ch in text.chars().rev() {
        if ch == '\\' {
            trailing += 1;
        } else {
            break;
        }
    }
    trailing % 2 == 1
}

/// True when every char of `s` survives a round trip through CP932. A `false`
/// here on a `#character` name is the signature of the `古河` -> `古Í`
/// corruption (the Shift-JIS lead byte `0x89` was dropped, leaving the trail
/// byte `0xCD` to be re-read as U+00CD).
fn is_cp932_encodable(s: &str) -> bool {
    let (_, _, had_errors) = SHIFT_JIS.encode(s);
    !had_errors
}

fn character_name(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("#character")?.trim_start();
    let rest = rest.strip_prefix('\'')?;
    let end = rest.rfind('\'')?;
    Some(&rest[..end])
}

pub fn parse(src: &str) -> Resource {
    let mut res = Resource {
        double_cr: src.matches("\r\r\n").count(),
        ..Default::default()
    };
    for raw in src.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);
        if let Some((index, text)) = parse_slot(line) {
            res.lines.insert(index, text.to_string());
        } else if line.trim_start().starts_with("#character") {
            res.character_decls.push(line.trim_end().to_string());
        }
    }
    res
}

/// Everything the audit found. Only `dropped_statements` and a slot-count
/// mismatch are treated as build-breaking; the rest are advisory.
#[derive(Debug, Default, Clone)]
pub struct AuditReport {
    pub scene: String,
    pub reference_used: bool,
    /// Slots that are blank here but carry text in the pristine resource.
    /// `rlc` deletes the whole text statement for each of these.
    pub dropped_statements: Vec<(u32, String)>,
    /// Blank slots seen with no reference available to judge them against.
    pub blank_slots: Vec<u32>,
    /// Slots whose text ends with a dangling `\`. rlc has no character left to
    /// escape, so it emits a raw `0x5C` into the quoted string -- which the
    /// RealLive VM reads as an escape for the *closing* quote. The string then
    /// never terminates and the engine starts printing bytecode.
    pub trailing_backslash: Vec<(u32, String)>,
    /// `#character` names present in the pristine resource but missing here.
    pub missing_character_decls: Vec<String>,
    /// Slots carrying a control code written as `\name\{...}` instead of
    /// `\name{...}`. The stray backslash makes rlc read `\{` as a SPEAKER tag,
    /// so the line compiles into different statements than the script expects.
    pub malformed_control_codes: Vec<(u32, String)>,
    /// Slots whose `\name{arg}` engine directives differ from the script's.
    /// These are compiled into opcodes, so a changed argument (or an extra
    /// brace group) rewrites the statement stream.
    pub directive_mismatch: Vec<(u32, String, String)>,
    /// Slots where the original ends with `\p` but the translation does not.
    pub lost_page_breaks: Vec<u32>,
    /// Slots whose `\{speaker}` differs from the original.
    pub speaker_mismatches: Vec<u32>,
    /// `(current, reference)` when the two files hold a different slot count.
    pub slot_count: Option<(usize, usize)>,
    /// `\{name}` used in the body but never declared with `#character`.
    pub undeclared_speakers: Vec<String>,
    /// `#character` names that cannot round-trip through CP932.
    pub corrupt_character_decls: Vec<String>,
    pub double_cr: usize,
}

impl AuditReport {
    /// A fatal report means: compiling this file would produce bytecode whose
    /// statement stream no longer matches the script. Never ship that.
    pub fn is_fatal(&self) -> bool {
        !self.dropped_statements.is_empty()
            || !self.trailing_backslash.is_empty()
            || !self.malformed_control_codes.is_empty()
            || !self.directive_mismatch.is_empty()
            || self.slot_count.is_some()
    }

    /// Contiguous runs of mismatching speaker tags, e.g. `[(125, 320)]`.
    /// A long run means the translation slipped out of alignment with the
    /// script rather than a single line being retagged.
    pub fn speaker_mismatch_ranges(&self) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        let mut iter = self.speaker_mismatches.iter().copied();
        let Some(first) = iter.next() else {
            return out;
        };
        let (mut start, mut prev) = (first, first);
        for n in iter {
            if n == prev + 1 {
                prev = n;
            } else {
                out.push((start, prev));
                start = n;
                prev = n;
            }
        }
        out.push((start, prev));
        out
    }

    pub fn fatal_message(&self) -> String {
        let mut msg = format!("{}: refusing to compile.\n", self.scene);

        if !self.dropped_statements.is_empty() {
            msg.push_str(&format!(
                "\n{} dialogue slot(s) are EMPTY but carry text in the pristine resource.\n\
                 rlc deletes the whole text statement for an empty slot (silently, no warning), so \
                 the compiled scene would no longer match the script -- this is what makes the game \
                 render a stray character and soft-lock at a `farcall (9820, 41)` name insertion.\n\
                 Put `\\ ` (backslash + space) in each slot, or run \
                 `clannad-thai-tool-rs audit {} --fix`.\n\nEmpty slots:\n",
                self.dropped_statements.len(),
                self.scene
            ));
            for (index, original) in self.dropped_statements.iter().take(40) {
                msg.push_str(&format!("  <{index:04}>  original: {original:?}\n"));
            }
            if self.dropped_statements.len() > 40 {
                msg.push_str(&format!(
                    "  ... and {} more\n",
                    self.dropped_statements.len() - 40
                ));
            }
        }

        if !self.trailing_backslash.is_empty() {
            msg.push_str(&format!(
                "\n{} dialogue slot(s) end with a dangling `\\` (nothing after the backslash).\n\
                 rlc emits that as a raw 0x5C inside the quoted string, and the RealLive VM reads \
                 0x5C as an escape for the CLOSING quote -- the string never ends, so the engine \
                 prints the quote and the following bytecode bytes (you see something like \
                 `...\"#` in the message box) and then locks up.\n\
                 The slot is almost always meant to be `\\ ` -- backslash AND a space. Run \
                 `clannad-thai-tool-rs audit {} --fix`.\n\nSlots:\n",
                self.trailing_backslash.len(),
                self.scene
            ));
            for (index, original) in self.trailing_backslash.iter().take(40) {
                msg.push_str(&format!("  <{index:04}>  pristine: {original:?}\n"));
            }
        }

        if !self.malformed_control_codes.is_empty() {
            msg.push_str(&format!(
                "\n{} dialogue slot(s) write a control code as `\\name\\{{...}}` instead of \
                 `\\name{{...}}`.\nThe stray backslash makes rlc lex `\\{{` as a SPEAKER tag, so \
                 the line compiles into a different statement stream than the script expects \
                 (SEEN0414 gained 4 phantom text statements this way). Run \
                 `clannad-thai-tool-rs audit {} --fix`.\n\nSlots:\n",
                self.malformed_control_codes.len(),
                self.scene
            ));
            for (index, text) in self.malformed_control_codes.iter().take(20) {
                msg.push_str(&format!("  <{index:04}>  {text:?}\n"));
            }
        }

        if !self.directive_mismatch.is_empty() {
            msg.push_str(&format!(
                "\n{} dialogue slot(s) changed an engine directive (`\\size{{}}`, `\\shake{{N}}` \
                 ...).\nThose compile to opcodes, not text, so a different argument or a stray \
                 brace group rewrites the statement stream and every `#res<>` after it resolves \
                 to the wrong line. Run `clannad-thai-tool-rs audit {} --fix`.\n\nSlots:\n",
                self.directive_mismatch.len(),
                self.scene
            ));
            for (index, original, current) in self.directive_mismatch.iter().take(20) {
                msg.push_str(&format!("  <{index:04}>  script: {original:?}\n"));
                msg.push_str(&format!("           here:   {current:?}\n"));
            }
        }

        if let Some((current, reference)) = self.slot_count {
            msg.push_str(&format!(
                "\nSlot count mismatch: this file has {current} `<NNNN>` slots, the pristine \
                 resource has {reference}. Every `#res<>` after the first missing slot would \
                 resolve to the wrong line.\n"
            ));
        }
        msg
    }

    /// Prints the non-fatal findings. Cheap to call on every compile.
    pub fn print_warnings(&self) {
        if !self.blank_slots.is_empty() {
            eprintln!(
                "  warning: {}: {} empty dialogue slot(s) {:?} -- rlc drops the text statement for \
                 each of them. No pristine resource was found to verify against; pass \
                 --reference-dir to enable the full check.",
                self.scene,
                self.blank_slots.len(),
                &self.blank_slots[..self.blank_slots.len().min(12)]
            );
        }
        if !self.lost_page_breaks.is_empty() {
            eprintln!(
                "  warning: {}: `\\p` page break lost on slot(s) {:?}",
                self.scene, self.lost_page_breaks
            );
        }
        if !self.speaker_mismatches.is_empty() {
            let ranges = self.speaker_mismatch_ranges();
            let drifted = ranges.iter().filter(|(a, b)| b - a >= 3).count();
            eprintln!(
                "  warning: {}: {} line(s) have a different \\{{speaker}} than the original{}",
                self.scene,
                self.speaker_mismatches.len(),
                if drifted > 0 {
                    format!(
                        " -- {drifted} long run(s) {:?}: the translation is probably shifted onto \
                         the wrong slots",
                        ranges
                            .iter()
                            .filter(|(a, b)| b - a >= 3)
                            .take(6)
                            .collect::<Vec<_>>()
                    )
                } else {
                    String::new()
                }
            );
        }
        if !self.corrupt_character_decls.is_empty() {
            eprintln!(
                "  warning: {}: #character name(s) {:?} are not representable in CP932 (broken \
                 Shift-JIS round trip); rlc will write a blank name into the bytecode header",
                self.scene, self.corrupt_character_decls
            );
        }
        if !self.missing_character_decls.is_empty() {
            eprintln!(
                "  warning: {}: #character declaration(s) {:?} exist in the pristine resource but \
                 not here; `--fix` copies the whole block back",
                self.scene, self.missing_character_decls
            );
        }
        if !self.undeclared_speakers.is_empty() {
            eprintln!(
                "  warning: {}: speaker tag(s) {:?} are used in the body but never declared with \
                 #character",
                self.scene, self.undeclared_speakers
            );
        }
        if self.double_cr > 0 {
            eprintln!(
                "  warning: {}: {} doubled `\\r\\r\\n` line ending(s)",
                self.scene, self.double_cr
            );
        }
    }
}

/// Audits `current` on its own (no pristine resource available).
pub fn audit_standalone(scene: &str, current: &str) -> AuditReport {
    let cur = parse(current);
    let mut report = AuditReport {
        scene: scene.to_string(),
        reference_used: false,
        double_cr: cur.double_cr,
        ..Default::default()
    };
    report.blank_slots = cur
        .lines
        .iter()
        .filter(|(_, text)| is_blank(text))
        .map(|(index, _)| *index)
        .collect();
    report.trailing_backslash = cur
        .lines
        .iter()
        .filter(|(_, text)| has_dangling_backslash(text))
        .map(|(index, text)| (*index, text.clone()))
        .collect();
    report.malformed_control_codes = cur
        .lines
        .iter()
        .filter(|(_, text)| has_malformed_control_code(text))
        .map(|(index, text)| (*index, text.clone()))
        .collect();
    fill_character_findings(&cur, &mut report);
    report
}

/// Audits `current` against the pristine `reference` resource.
pub fn audit(scene: &str, current: &str, reference: &str) -> AuditReport {
    let cur = parse(current);
    let refr = parse(reference);
    let mut report = AuditReport {
        scene: scene.to_string(),
        reference_used: true,
        double_cr: cur.double_cr,
        ..Default::default()
    };

    if cur.lines.len() != refr.lines.len() {
        report.slot_count = Some((cur.lines.len(), refr.lines.len()));
    }

    for (index, original) in &refr.lines {
        let Some(translated) = cur.lines.get(index) else {
            continue;
        };
        if is_blank(translated) && !is_blank(original) {
            // Kept verbatim (no trim): the reader needs to see that the
            // pristine slot was `\ ` -- a backslash *and a space* -- not `\`.
            report
                .dropped_statements
                .push((*index, original.clone()));
        }
        if directives(original) != directives(translated) {
            report.directive_mismatch.push((
                *index,
                original.clone(),
                translated.clone(),
            ));
        }
        if has_dangling_backslash(translated) {
            report
                .trailing_backslash
                .push((*index, original.clone()));
        }
        if ends_with_page_break(original) && !ends_with_page_break(translated) {
            report.lost_page_breaks.push(*index);
        }
        if speaker_tag(original) != speaker_tag(translated) {
            report.speaker_mismatches.push(*index);
        }
    }
    for (index, translated) in &cur.lines {
        if !refr.lines.contains_key(index) && has_dangling_backslash(translated) {
            report
                .trailing_backslash
                .push((*index, translated.clone()));
        }
    }
    report.trailing_backslash.sort_by_key(|(index, _)| *index);
    report.malformed_control_codes = cur
        .lines
        .iter()
        .filter(|(_, text)| has_malformed_control_code(text))
        .map(|(index, text)| (*index, text.clone()))
        .collect();
    // Blank slots that are blank in the original too are legitimate (a handful
    // of stock scenes ship that way), so they are not reported at all here.
    fill_character_findings(&cur, &mut report);
    let declared: BTreeSet<&str> = cur
        .character_decls
        .iter()
        .filter_map(|line| character_name(line))
        .collect();
    report.missing_character_decls = refr
        .character_decls
        .iter()
        .filter_map(|line| character_name(line))
        .filter(|name| !declared.contains(name))
        .map(str::to_string)
        .collect();
    report
}

fn fill_character_findings(cur: &Resource, report: &mut AuditReport) {
    let declared: BTreeSet<&str> = cur
        .character_decls
        .iter()
        .filter_map(|line| character_name(line))
        .collect();
    for line in &cur.character_decls {
        if let Some(name) = character_name(line) {
            if !is_cp932_encodable(name) {
                report.corrupt_character_decls.push(name.to_string());
            }
        }
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    for text in cur.lines.values() {
        if let Some(tag) = speaker_tag(text) {
            // `\m{B}` / `\l{C}` are engine name slots, not dramatis personae.
            if !tag.starts_with('\\') {
                used.insert(tag);
            }
        }
    }
    report.undeclared_speakers = used
        .into_iter()
        .filter(|name| !declared.contains(name.as_str()))
        .collect();
}

/// What [`autofix`] changed.
#[derive(Debug, Default)]
pub struct FixSummary {
    /// Slots that were blank and got `\ ` written into them.
    pub filled: Vec<u32>,
    /// Slots that got their `\p` page break back.
    pub page_breaks: Vec<u32>,
    /// `(broken, repaired)` `#character` name lists.
    pub characters: Vec<(String, String)>,
    /// Slots whose dangling `\` got its missing character back.
    pub dangling_backslash: Vec<u32>,
    /// How many body `\{speaker}` tags were repaired alongside the header.
    pub speaker_tags: usize,
    /// Slots whose `\name\{...}` control code lost its stray backslash.
    pub control_codes: Vec<u32>,
    /// Slots whose `\name{arg}` directives were restored from the script.
    pub directives: Vec<u32>,
    /// How many `\r\r\n` sequences were collapsed to `\r\n`.
    pub double_cr: usize,
}

impl FixSummary {
    pub fn is_empty(&self) -> bool {
        self.filled.is_empty()
            && self.page_breaks.is_empty()
            && self.characters.is_empty()
            && self.dangling_backslash.is_empty()
            && self.speaker_tags == 0
            && self.control_codes.is_empty()
            && self.directives.is_empty()
            && self.double_cr == 0
    }
}

/// The filler written into a slot that must stay in the bytecode. `\ ` is what
/// the original English script uses for its own name-continuation slots, and it
/// compiles to a real (visually empty) text statement.
pub const SLOT_FILLER: &str = "\\ ";

/// The name-box marker signature of a resource line: `S` per `\{` speaker
/// block and `N` per `\m{X}`/`\l{X}` player-name macro, in order. Everything
/// else -- readable text, `\"`/`'`/`"` quote glyphs, `\ ` fillers, `\p`,
/// `\shake{}` and other engine directives -- is dropped. (Quote-glyph choice
/// never changes the bytecode shape; directive drift is caught separately by
/// the audit's `directive_mismatch` check.) A signature difference means the
/// translation was pasted onto a slot whose speaker structure is different,
/// i.e. it came from a different version of the scene.
pub fn marker_signature(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut sig = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() {
            match chars[i + 1] {
                '{' => {
                    sig.push('S');
                    i += 2;
                    continue;
                }
                'm' | 'l' if i + 2 < chars.len() && chars[i + 2] == '{' => {
                    sig.push('N');
                    i += 3;
                    continue;
                }
                _ => {
                    i += 2; // any other escape: skip both chars, no signature
                    continue;
                }
            }
        }
        i += 1;
    }
    sig
}

/// Replaces every `<NNNN>` slot whose marker signature or `\{speaker}` tag no
/// longer matches the pristine `reference` slot with the pristine (English)
/// text. This is the "translator pasted dialogue from a different scene
/// version" case (SEEN6416 `<0125>`-`<0319>` per `UTF/SEEN6416_DESYNC_REPORT.md`,
/// also parts of SEEN2417 / SEEN0417): once the compiler quotes `#res` text
/// these no longer soft-lock, but they would display the wrong line/speaker.
///
/// Returns the rewritten file (`\r\n` endings) and the sorted list of reverted
/// slot indices. Blank pristine slots are never used as a revert target.
pub fn revert_mismatched_lines(current: &str, reference: &str) -> (String, Vec<u32>) {
    let refr = parse(reference);
    let mut reverted: Vec<u32> = Vec::new();
    let mut out: Vec<String> = Vec::new();

    for raw in current.split('\n') {
        let line = raw.trim_end_matches('\r');
        if let Some((index, text)) = parse_slot(line) {
            if let Some(original) = refr.lines.get(&index) {
                // A blank / `\ ` filler is the audit's job, not a mis-slot.
                let translated_is_filler = is_blank(text) || text.trim() == SLOT_FILLER.trim();
                let mismatch = marker_signature(text) != marker_signature(original)
                    || speaker_tag(text) != speaker_tag(original);
                if mismatch && !is_blank(original) && !translated_is_filler {
                    out.push(format!("<{index:04}> {}", original.trim_end_matches('\r')));
                    reverted.push(index);
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }

    reverted.sort_unstable();
    (out.join("\r\n"), reverted)
}

/// Rewrites every `\name\{` back to `\name{`.
fn repair_control_codes(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && i + 1 < chars.len() && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_') {
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            out.extend(&chars[i..j]);
            i = j;
            if i + 1 < chars.len() && chars[i] == '\\' && chars[i + 1] == '{' {
                i += 1; // drop the stray backslash, keep the brace
            }
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Repairs `current` using `reference` as the source of truth. Returns the
/// rewritten file (always with `\r\n` endings) and a summary of the changes.
pub fn autofix(current: &str, reference: &str) -> (String, FixSummary) {
    let refr = parse(reference);
    let cur = parse(current);
    let mut summary = FixSummary {
        double_cr: current.matches("\r\r\n").count(),
        ..Default::default()
    };

    // The `#character` block is pure metadata copied out of the game, so the
    // pristine one is always right: drop whatever we have and re-emit theirs.
    // That repairs corrupted names (`古Í`), restores names the translation
    // dropped, and puts the block back when it went missing entirely.
    let rewrite_characters = !refr.character_decls.is_empty()
        && refr.character_decls != cur.character_decls;
    let mut name_repairs: Vec<(String, String)> = Vec::new();
    if rewrite_characters {
        let old: Vec<String> = cur
            .character_decls
            .iter()
            .filter_map(|line| character_name(line))
            .map(str::to_string)
            .collect();
        let new: Vec<String> = refr
            .character_decls
            .iter()
            .filter_map(|line| character_name(line))
            .map(str::to_string)
            .collect();
        // A corrupted declaration means the body `\{name}` tags are corrupted
        // the same way. Pair them up positionally so the tags can be repaired
        // too -- otherwise the header says `古河` and the body still says `古Í`.
        if old.len() == new.len() {
            for (broken, good) in old.iter().zip(new.iter()) {
                if broken != good && !is_cp932_encodable(broken) {
                    name_repairs.push((broken.clone(), good.clone()));
                }
            }
        }
        summary.characters.push((old.join(", "), new.join(", ")));
    }

    let mut out: Vec<String> = Vec::new();
    let mut emitted_characters = false;
    let first_slot = current
        .split('\n')
        .position(|raw| parse_slot(raw.trim_end_matches('\r')).is_some());

    for (line_no, raw) in current.split('\n').enumerate() {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let line = line.strip_suffix('\r').unwrap_or(line);

        if line.trim_start().starts_with("#character") {
            if !rewrite_characters {
                out.push(line.to_string());
            } else if !emitted_characters {
                out.extend(refr.character_decls.iter().cloned());
                emitted_characters = true;
            }
            // A stale declaration we are replacing is simply dropped.
            continue;
        }

        // The file had no `#character` block at all: put the pristine one in
        // just before the first dialogue slot.
        if rewrite_characters && !emitted_characters && Some(line_no) == first_slot {
            out.extend(refr.character_decls.iter().cloned());
            out.push(String::new());
            emitted_characters = true;
        }

        if let Some((index, text)) = parse_slot(line) {
            // NEVER trim the slot text. `\ ` (backslash + space) is a real
            // escape: strip the space and rlc emits a bare 0x5C, which escapes
            // the closing quote of the string and desyncs the RealLive VM
            // (the `...\"#` in the message box, then a hard soft-lock).
            let mut text = text.to_string();
            let original = refr.lines.get(&index);

            for (broken, good) in &name_repairs {
                let tag = format!("\\{{{broken}}}");
                if text.starts_with(&tag) {
                    text = format!("\\{{{good}}}{}", &text[tag.len()..]);
                    summary.speaker_tags += 1;
                    break;
                }
            }

            if is_blank(&text) {
                if let Some(original) = original {
                    if !is_blank(original) {
                        text = SLOT_FILLER.to_string();
                        summary.filled.push(index);
                    }
                }
            }

            if has_malformed_control_code(&text) {
                text = repair_control_codes(&text);
                summary.control_codes.push(index);
            }

            if let Some(original) = original {
                if directives(original) != directives(&text) {
                    text = repair_directives(&text, original);
                    summary.directives.push(index);
                }
            }

            if has_dangling_backslash(&text) {
                // Restore the pristine slot when it is a plain continuation
                // marker, otherwise just give the backslash its space back.
                text = match original {
                    Some(original) if !is_blank(original) && !has_dangling_backslash(original) => {
                        original.clone()
                    }
                    _ => format!("{text} "),
                };
                summary.dangling_backslash.push(index);
            }

            if let Some(original) = original {
                if ends_with_page_break(original) && !ends_with_page_break(&text) {
                    text = if text.ends_with(char::is_whitespace) {
                        format!("{text}\\p")
                    } else {
                        format!("{text} \\p")
                    };
                    summary.page_breaks.push(index);
                }
            }

            out.push(format!("<{index:04}> {text}"));
            continue;
        }

        out.push(line.to_string());
    }

    (out.join("\r\n"), summary)
}

/// Locates the directory holding the pristine resources disassembled from the
/// game (`UTF-Original/` by convention).
pub fn find_reference_dir(root: &Path, explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        return dir.is_dir().then(|| dir.to_path_buf());
    }
    let candidates = [
        root.join("UTF-Original"),
        root.join("..").join("UTF-Original"),
        root.join("UTF").join("UTF-Original"),
        root.join("UTF-Original").join("decompiled_go"),
    ];
    candidates.into_iter().find(|dir| dir.is_dir())
}

/// Finds the pristine resource for one scene, preferring the same extension as
/// the file being compiled.
pub fn reference_file(dir: &Path, scene: &str, ext: &str) -> Option<PathBuf> {
    let mut names = vec![format!("{scene}.{ext}")];
    for fallback in ["utf", "sjs"] {
        if fallback != ext {
            names.push(format!("{scene}.{fallback}"));
        }
    }
    names
        .into_iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

/// Reads a resource file as UTF-8, falling back to CP932 for legacy `.sjs`.
pub fn read_resource(path: &Path) -> std::io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => SHIFT_JIS.decode(err.as_bytes()).0.into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolation_openers_measure_the_literal_they_splice() {
        let org = "#res<0012>\r\n\
            farcall (9820, 41)\r\n\
            #res<0034>\r\n\
            op<0:Jmp:00018, 0> (9820, 3, special<1>('Dango'))\r\n\
            #res<0056>\r\n\
            op<0:Jmp:00018, 0> (9820, 3, special<1>('Bomb a Head'))\r\n\
            #res<0078>\r\n\
            op<0:Jmp:00018, 0> (9820, 4, special<0>(18))\r\n";
        let openers = find_name_interpolation_openers(org);
        // A player-name call carries no spelling, so no width.
        assert_eq!(openers.get(&12), Some(&None));
        // ASCII is half a cell each: 5 and 11 characters.
        assert_eq!(openers.get(&34), Some(&Some(2.5)));
        assert_eq!(openers.get(&56), Some(&Some(5.5)));
        // `(9820, 4, special<0>(N))` closes a line; it is not an opener.
        assert!(!openers.contains_key(&78));
    }

    const REFERENCE: &str = "// Resources for SEEN6416.TXT\r\n\
        \r\n\
        #character '\u{53E4}\u{6CB3}'\r\n\
        \r\n\
        <0013> \\{\u{53E4}\u{6CB3}}I'm glad it was you, \r\n\
        <0014> -san.\r\n\
        <0015> \\{\u{53E4}\u{6CB3}}Something. \\p\r\n";

    #[test]
    fn parses_slots_with_and_without_the_space() {
        assert_eq!(parse_slot("<0014> -san."), Some((14, "-san.")));
        assert_eq!(parse_slot("<0014>"), Some((14, "")));
        assert_eq!(parse_slot("<0014> "), Some((14, "")));
        assert_eq!(parse_slot("#character 'x'"), None);
        assert_eq!(parse_slot("<014> hi"), None);
    }

    #[test]
    fn speaker_tag_is_brace_aware() {
        assert_eq!(speaker_tag("\\{\u{53E4}\u{6CB3}}hello").as_deref(), Some("\u{53E4}\u{6CB3}"));
        assert_eq!(speaker_tag("\\{\\m{B}}hello").as_deref(), Some("\\m{B}"));
        assert_eq!(speaker_tag("plain line"), None);
    }

    #[test]
    fn blank_slot_is_fatal_when_the_original_has_text() {
        let translated = "#character '\u{53E4}\u{6CB3}'\r\n\
            <0013> \\{\u{53E4}\u{6CB3}}...\r\n\
            <0014> \r\n\
            <0015> \\{\u{53E4}\u{6CB3}}...\r\n";
        let report = audit("SEEN6416", translated, REFERENCE);
        assert!(report.is_fatal());
        assert_eq!(report.dropped_statements, vec![(14, "-san.".to_string())]);
        assert!(report.fatal_message().contains("<0014>"));
    }

    #[test]
    fn filler_slot_is_accepted() {
        let translated = "#character '\u{53E4}\u{6CB3}'\r\n\
            <0013> \\{\u{53E4}\u{6CB3}}...\r\n\
            <0014> \\ \r\n\
            <0015> \\{\u{53E4}\u{6CB3}}... \\p\r\n";
        let report = audit("SEEN6416", translated, REFERENCE);
        assert!(!report.is_fatal());
        assert!(report.dropped_statements.is_empty());
        assert!(report.lost_page_breaks.is_empty());
    }

    #[test]
    fn detects_lost_page_break_and_speaker_drift() {
        let translated = "#character '\u{53E4}\u{6CB3}'\r\n\
            <0013> \\{\u{79CB}\u{751F}}...\r\n\
            <0014> \\ \r\n\
            <0015> \\{\u{53E4}\u{6CB3}}...\r\n";
        let report = audit("SEEN6416", translated, REFERENCE);
        assert!(!report.is_fatal());
        assert_eq!(report.lost_page_breaks, vec![15]);
        assert_eq!(report.speaker_mismatches, vec![13]);
    }

    #[test]
    fn flags_a_broken_shift_jis_character_name() {
        let translated = "#character '\u{53E4}\u{00CD}'\r\n\
            <0013> \\{\u{53E4}\u{6CB3}}...\r\n\
            <0014> \\ \r\n\
            <0015> \\{\u{53E4}\u{6CB3}}... \\p\r\n";
        let report = audit("SEEN6416", translated, REFERENCE);
        assert_eq!(report.corrupt_character_decls, vec!["\u{53E4}\u{00CD}".to_string()]);
        assert_eq!(report.undeclared_speakers, vec!["\u{53E4}\u{6CB3}".to_string()]);
    }

    #[test]
    fn autofix_repairs_everything_it_can() {
        let translated = "#character '\u{53E4}\u{00CD}'\r\r\n\
            <0013> \\{\u{53E4}\u{6CB3}}...\r\r\n\
            <0014> \r\r\n\
            <0015> \\{\u{53E4}\u{6CB3}}...\r\r\n";
        let (fixed, summary) = autofix(translated, REFERENCE);
        assert_eq!(summary.filled, vec![14]);
        assert_eq!(summary.page_breaks, vec![15]);
        assert_eq!(
            summary.characters,
            vec![("\u{53E4}\u{00CD}".to_string(), "\u{53E4}\u{6CB3}".to_string())]
        );
        assert!(summary.dangling_backslash.is_empty());
        assert!(!fixed.contains("\r\r\n"));
        assert!(fixed.contains("<0014> \\ "));
        assert!(fixed.contains("\\p"));

        let report = audit("SEEN6416", &fixed, REFERENCE);
        assert!(!report.is_fatal());
        assert!(report.corrupt_character_decls.is_empty());
    }

    #[test]
    fn blank_in_both_files_is_not_reported() {
        let reference = "<0000> hi\r\n<0001> \r\n";
        let translated = "<0000> \u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35}\r\n<0001> \r\n";
        let report = audit("SEEN0001", translated, reference);
        assert!(!report.is_fatal());
        assert!(report.blank_slots.is_empty());
    }

    #[test]
    fn slot_count_mismatch_is_fatal() {
        let translated = "<0013> a\r\n<0014> b\r\n";
        let report = audit("SEEN6416", translated, REFERENCE);
        assert!(report.is_fatal());
        assert_eq!(report.slot_count, Some((2, 3)));
    }

    #[test]
    fn standalone_audit_reports_blanks_as_warnings() {
        let translated = "<0013> a\r\n<0014> \r\n";
        let report = audit_standalone("SEEN6416", translated);
        assert!(!report.is_fatal());
        assert_eq!(report.blank_slots, vec![14]);
    }

    /// Regression test for the bug this module itself shipped: `autofix` used
    /// to `trim_end()` every slot, which turned the continuation marker `\ `
    /// into a bare `\`. That compiles to `22 5C 22` -- the 0x5C escapes the
    /// closing quote, the string runs into the opcode stream, and the player
    /// sees `...Tomoya"#` and the game locks up (SEEN0415 <0683>).
    #[test]
    fn autofix_never_strips_the_space_after_a_backslash() {
        let reference = "<0682> \\{\\m{B}}My name's \r\n<0683> \\ \r\n<0684> , from class D.\r\n";
        let translated = "<0682> \\{\\m{B}}...\r\n<0683> \\ \r\n<0684> ...\r\n";
        let (fixed, summary) = autofix(translated, reference);
        assert!(fixed.contains("<0683> \\ "), "got: {fixed:?}");
        assert!(!fixed.contains("<0683> \\\r"), "the space was stripped: {fixed:?}");
        assert!(summary.dangling_backslash.is_empty());
        assert!(!audit("SEEN0415", &fixed, reference).is_fatal());
    }

    #[test]
    fn dangling_backslash_is_fatal_and_repairable() {
        let reference = "<0682> \\{\\m{B}}My name's \r\n<0683> \\ \r\n<0684> , from class D.\r\n";
        let damaged = "<0682> \\{\\m{B}}...\r\n<0683> \\\r\n<0684> ...\r\n";
        let report = audit("SEEN0415", damaged, reference);
        assert!(report.is_fatal());
        assert_eq!(report.trailing_backslash, vec![(683, "\\ ".to_string())]);
        assert!(report.fatal_message().contains("dangling"));

        let (fixed, summary) = autofix(damaged, reference);
        assert_eq!(summary.dangling_backslash, vec![683]);
        assert!(fixed.contains("<0683> \\ "));
        assert!(!audit("SEEN0415", &fixed, reference).is_fatal());
    }

    #[test]
    fn malformed_control_code_is_fatal_and_repairable() {
        let reference = "<0147> Dammit!\\size{}\r\n<0174> *BOOM*\\size{}\\shake{4}\r\n";
        let damaged = "<0147> \u{0E1A}\u{0E49}\u{0E32}!\\size\\{}\r\n\
                       <0174> \u{0E15}\u{0E36}\u{0E07}\\size\\{}\\shake\\{4}\r\n";
        let report = audit("SEEN0414", damaged, reference);
        assert!(report.is_fatal());
        assert_eq!(report.malformed_control_codes.len(), 2);
        assert!(report.fatal_message().contains("SPEAKER tag"));

        let (fixed, summary) = autofix(damaged, reference);
        assert_eq!(summary.control_codes, vec![147, 174]);
        assert!(fixed.contains("\\size{}"));
        assert!(fixed.contains("\\shake{4}"));
        assert!(!fixed.contains("\\size\\{"));
        assert!(!audit("SEEN0414", &fixed, reference).is_fatal());
    }

    /// SEEN0414 <0139>: `*Slam*\shake{4}` was translated as `ปัง\shake{2}{2}`.
    /// The wrong argument changes the opcode and the leftover `{2}` becomes an
    /// extra text statement, shifting every `#res<>` after it by one.
    #[test]
    fn directive_drift_is_fatal_and_repairable() {
        let reference = "<0139> *Slam*\\shake{4}\r\n";
        let damaged = "<0139> \u{0E1B}\u{0E31}\u{0E07}\\shake{2}{2}\r\n";
        let report = audit("SEEN0414", damaged, reference);
        assert!(report.is_fatal());
        assert_eq!(report.directive_mismatch.len(), 1);
        assert!(report.fatal_message().contains("engine directive"));

        let (fixed, summary) = autofix(damaged, reference);
        assert_eq!(summary.directives, vec![139]);
        assert!(fixed.contains("\\shake{4}"), "got {fixed:?}");
        assert!(!fixed.contains("{2}"), "leftover brace group: {fixed:?}");
        assert!(!audit("SEEN0414", &fixed, reference).is_fatal());
    }

    #[test]
    fn speaker_and_name_slots_are_not_treated_as_directives() {
        assert!(directives("\\{\\m{B}}hello").is_empty());
        assert!(directives("\\{\u{53E4}\u{6CB3}}hi").is_empty());
        assert_eq!(
            directives("x\\size{}y\\shake{4}"),
            vec![
                Directive { name: "size".into(), arg: "".into() },
                Directive { name: "shake".into(), arg: "4".into() },
            ]
        );
    }

    #[test]
    fn detects_only_a_stray_brace_backslash() {
        assert!(has_malformed_control_code("x\\size\\{}"));
        assert!(!has_malformed_control_code("x\\size{}"));
        assert!(!has_malformed_control_code("\\{\u{53E4}\u{6CB3}}hi"));
        assert!(!has_malformed_control_code("\\{\\m{B}}hi"));
        assert_eq!(repair_control_codes("a\\size\\{}b"), "a\\size{}b");
        assert_eq!(repair_control_codes("\\{\\m{B}}hi"), "\\{\\m{B}}hi");
    }

    #[test]
    fn an_escaped_backslash_pair_is_not_dangling() {
        assert!(has_dangling_backslash("\\"));
        assert!(!has_dangling_backslash("\\ "));
        assert!(!has_dangling_backslash("\\\\"));
        assert!(has_dangling_backslash("\\\\\\"));
        assert!(!has_dangling_backslash("plain text"));
    }

    #[test]
    fn a_missing_character_block_is_reported_and_restored() {
        let reference = "// Resources for SEEN3416.TXT\r\n\r\n\
            #character '\u{FF0A}\u{FF22}'\r\n\
            #character '\u{58F0}'\r\n\r\n\
            <0000> hello\r\n<0001> \\{\u{58F0}}hi\r\n";
        let translated = "// Resources for SEEN3416.TXT\r\n\r\n\
            <0000> \u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35}\r\n<0001> \\{\u{58F0}}\u{0E2E}\u{0E31}\u{0E25}\u{0E42}\u{0E2B}\r\n";
        let report = audit("SEEN3416", translated, reference);
        assert!(!report.is_fatal());
        assert_eq!(
            report.missing_character_decls,
            vec!["\u{FF0A}\u{FF22}".to_string(), "\u{58F0}".to_string()]
        );

        let (fixed, summary) = autofix(translated, reference);
        assert!(!summary.characters.is_empty());
        assert!(fixed.contains("#character '\u{58F0}'"));
        // The block must land before the first dialogue slot.
        assert!(fixed.find("#character").unwrap() < fixed.find("<0000>").unwrap());
        let after = audit("SEEN3416", &fixed, reference);
        assert!(after.missing_character_decls.is_empty());
        assert!(after.undeclared_speakers.is_empty());
    }

    #[test]
    fn repairing_a_character_name_also_repairs_the_body_tags() {
        let reference = "#character '\u{53E4}\u{6CB3}'\r\n\
            <0000> \\{\u{53E4}\u{6CB3}}hello\r\n\
            <0001> \\{\u{53E4}\u{6CB3}}bye\r\n";
        let translated = "#character '\u{53E4}\u{00CD}'\r\n\
            <0000> \\{\u{53E4}\u{00CD}}\u{0E2A}\u{0E27}\u{0E31}\u{0E2A}\u{0E14}\u{0E35}\r\n\
            <0001> \\{\u{53E4}\u{00CD}}\u{0E25}\u{0E32}\u{0E01}\u{0E48}\u{0E2D}\u{0E19}\r\n";
        let (fixed, summary) = autofix(translated, reference);
        assert_eq!(summary.speaker_tags, 2);
        assert!(!fixed.contains('\u{00CD}'), "corrupt tag survived: {fixed:?}");
        let after = audit("SEEN0415", &fixed, reference);
        assert!(after.corrupt_character_decls.is_empty());
        assert!(after.undeclared_speakers.is_empty());
        assert!(after.speaker_mismatches.is_empty());
    }

    #[test]
    fn speaker_mismatch_ranges_are_collapsed() {
        let report = AuditReport {
            speaker_mismatches: vec![1, 2, 3, 7, 9, 10],
            ..Default::default()
        };
        assert_eq!(
            report.speaker_mismatch_ranges(),
            vec![(1, 3), (7, 7), (9, 10)]
        );
    }

    #[test]
    fn revert_swaps_only_marker_mismatched_slots() {
        // <0000> narration in both (match) -> keep Thai.
        // <0001> narration in ref, speaker line in Thai (mis-slot) -> revert.
        // <0002> speaker line in both, same tag (match) -> keep Thai.
        // <0003> \m{B} in ref, plain in Thai -> revert.
        let reference = "#character '\u{58F0}'\r\n\
            <0000> Second period begins.\r\n\
            <0001> I grab my empty bag.\r\n\
            <0002> \\{\u{58F0}}Huh?\r\n\
            <0003> \\{\\m{B}}I feel like shit.\r\n";
        let translated = "#character '\u{58F0}'\r\n\
            <0000> \u{0E04}\u{0E32}\u{0E1A}\u{0E40}\u{0E23}\u{0E35}\u{0E22}\u{0E19}\r\n\
            <0001> \\{\u{58F0}}\u{0E40}\u{0E2D}\u{0E48}\u{0E2D}\r\n\
            <0002> \\{\u{58F0}}\u{0E2B}\u{0E32}?\r\n\
            <0003> \u{0E23}\u{0E39}\u{0E49}\u{0E2A}\u{0E36}\u{0E01}\u{0E41}\u{0E22}\u{0E48}\r\n";
        let (fixed, reverted) = revert_mismatched_lines(translated, reference);
        assert_eq!(reverted, vec![1, 3]);
        assert!(fixed.contains("<0001> I grab my empty bag."));
        assert!(fixed.contains("<0003> \\{\\m{B}}I feel like shit."));
        // untouched slots keep their Thai
        assert!(fixed.contains("<0000> \u{0E04}"));
        assert!(fixed.contains("<0002> \\{\u{58F0}}\u{0E2B}\u{0E32}?"));
        // and the rewrite must still audit clean for speaker tags
        assert!(audit("SEEN0416", &fixed, reference).speaker_mismatches.is_empty());
    }

    #[test]
    fn marker_signature_ignores_readable_text_and_quote_glyphs() {
        assert_eq!(marker_signature("plain narration"), "");
        assert_eq!(marker_signature("\\{\u{53E4}\u{6CB3}}hello"), "S");
        assert_eq!(marker_signature("\\{\\m{B}}(hi)"), "SN");
        // literal quote glyphs and swapping ' <-> " must NOT count
        assert_eq!(marker_signature("a \"quoted\" bit"), "");
        assert_eq!(marker_signature("'\u{0E44}\u{0E17}\u{0E22}'"), "");
        // \" escaped quote (translator's internal-quote style) must NOT count
        assert_eq!(marker_signature("he said \\\"no\\\" firmly"), "");
        // engine directives like \p are dropped too (directive_mismatch owns them)
        assert_eq!(marker_signature("done.\\p"), "");
        // a genuine speaker-structure change is still caught
        assert_ne!(
            marker_signature("\\{\u{58F0}}line"),
            marker_signature("plain line")
        );
    }

    #[test]
    fn revert_leaves_quote_glyph_swaps_and_fillers_alone() {
        let reference = "<0000> \"...Don't be late.\"\r\n<0001> .\r\n<0002> \\{\\m{B}}\"A or B\"?\r\n";
        let translated = "<0000> '...\u{0E2D}\u{0E22}\u{0E48}\u{0E32}\u{0E21}\u{0E32}\u{0E2A}\u{0E32}\u{0E22}'\r\n\
            <0001> \\ \r\n\
            <0002> \\{\\m{B}}\u{0E08}\u{0E33}\u{0E44}\u{0E14}\u{0E49}\u{0E21}\u{0E31}\u{0E49}\u{0E22}?\r\n";
        let (_, reverted) = revert_mismatched_lines(translated, reference);
        assert!(reverted.is_empty(), "false-positive reverts: {reverted:?}");
    }
}
