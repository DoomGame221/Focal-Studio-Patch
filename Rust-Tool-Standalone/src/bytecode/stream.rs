//! Pure Rust RealLive V2 (`ver=10002`) Bytecode Scanner, Jump/Entrypoint Relocator & Verifier.
//!
//! Parses decompressed RealLive scenario bytecode streams end-to-end (matching `rldev-source-code/kprl/pkg/disasm`),
//! records every instruction boundary, jump pointer, header entrypoint, and `#res<NNNN>` resource slot,
//! supports lossless jump/entrypoint relocation when replacing text slots, and verifies structural integrity.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

/// Error returned by RealLive bytecode scanning, encoding, relocation, or patching.
#[derive(Debug, Clone)]
pub struct BytecodeError {
    pub message: String,
}

impl BytecodeError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self {
            message: msg.into(),
        }
    }
}

impl std::fmt::Display for BytecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Bytecode error: {}", self.message)
    }
}

impl std::error::Error for BytecodeError {}

/// RealLive opcode identifier parsed from `# <type> <module> <func:u16> <argc:u16> <overload>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opcode {
    pub op_type: u8,
    pub op_module: u8,
    pub func_num: u16,
    pub argc: u16,
    pub overload: u8,
}

/// Byte offset inside the code body of a 4-byte little-endian `i32` jump target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JumpPatchSite {
    pub patch_offset: usize,
    pub target: i32,
}

/// How a `#res<NNNN>` slot sits in the RealLive bytecode stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceSlotKind {
    /// Dialogue/narration textout chain (may fold consecutive textouts & inline ccodes like `\shake`, `\size`).
    TextoutSpan,
    /// Item inside a `select* { ... }` menu block (must NOT word-wrap with `\n`).
    SelectItem,
    /// String parameter inside `title`, `grpTextout`, `objOfText`, etc. (must NOT word-wrap with `\n`).
    InlineArg,
}

/// Located `#res<NNNN>` resource byte slice inside the code body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceSlot {
    pub res_idx: usize,
    pub kind: ResourceSlotKind,
    pub byte_range: Range<usize>,
}

/// Complete structural index of a single RealLive V2 scene's uncompressed bytecode.
#[derive(Debug, Clone)]
pub struct ScannedScene {
    pub data_offset: usize,
    pub uncompressed_size: usize,
    pub entry_points: [i32; 100],
    pub kidoku_count: usize,
    pub boundaries: Vec<usize>,
    pub jump_sites: Vec<JumpPatchSite>,
    pub slots: Vec<ResourceSlot>,
}

/// Verification summary for a single scene.
#[derive(Debug, Clone)]
pub struct SceneVerifyReport {
    pub instruction_count: usize,
    pub jump_count: usize,
    pub entrypoint_count: usize,
    pub slot_count: usize,
    pub noop_relocation_identical: bool,
}

const SEEN_END_PREFIX: &[u8; 14] = &[
    0x82, 0x72, // Ｓ
    0x82, 0x85, // ｅ
    0x82, 0x85, // ｅ
    0x82, 0x8E, // ｎ
    0x82, 0x64, // Ｅ
    0x82, 0x8E, // ｎ
    0x82, 0x84, // ｄ
];

#[inline]
fn is_sjis_lead(b: u8) -> bool {
    matches!(b, 0x81..=0x9F | 0xE0..=0xFC)
}

#[inline]
fn is_ascii_string_start(b: u8) -> bool {
    matches!(b, b'A'..=b'Z' | b'0'..=b'9' | b'?' | b'_' | b'-')
}

#[inline]
fn is_select_block_fn(op_type: u8, op_module: u8, func_num: u16) -> bool {
    op_type == 0
        && op_module == 2
        && matches!(func_num, 0 | 1 | 2 | 3 | 10 | 11 | 12 | 13)
}

#[inline]
fn inline_res_param_index(op: Opcode) -> Option<usize> {
    match (op.op_type, op.op_module, op.func_num) {
        (1, 4, 0) => Some(0),                                    // title(res 'text')
        (1, 33, 30) => Some(0),                                  // grpTextout(res 'text', ...)
        (1, 71, 1200) | (1, 72, 1200) => Some(1),                // objOfText / objBgOfText(buf, #res 'text', ...)
        (1, 81, 1024) | (1, 82, 1024) if op.argc >= 2 => Some(1), // objSetText / objBgSetText(buf, #res 'text')
        (1, 90, 1024) | (1, 91, 1024) if op.argc >= 3 => Some(2), // objRangeSetText / objBgRangeSetText(min, max, #res 'text')
        _ => None,
    }
}

/// Classifies ccode-form opcodes matching `reallive.kfn` (`{...}`).
/// Returns `Some((is_textout_flag, is_fontsize))`.
#[inline]
fn classify_ccode(op: Opcode) -> Option<(bool, bool)> {
    match (op.op_type, op.op_module, op.func_num) {
        (0, 3, 3) => Some((false, false)),   // par {*=r} (folds into prev textout, never starts own resource)
        (0, 3, 101) => Some((false, true)),  // FontSize {size}
        (0, 3, 105) => Some((false, false)), // FontColour {c}
        (0, 3, 201) => Some((false, false)), // br {*=n} (folds into prev textout, never starts own resource)
        (0, 3, 205) => Some((false, false)), // spause {=p}
        (0, 3, 300) | (0, 3, 301) => Some((false, false)), // SetIndent / ClearIndent
        (0, 3, 310..=312) | (0, 3, 320..=322) => Some((false, false)), // TextPos* / TextOffset*
        (1, 4, 100) => Some((false, false)), // wait {}
        (1, 10, 100) => Some((true, false)), // strout {*s} / intout {*i} (has FlagIsTextout)
        (1, 33, 32) => Some((false, false)), // shake {}
        _ => None,
    }
}

struct ByteReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    #[inline]
    fn at_end(&self) -> bool {
        self.pos >= self.data.len()
    }

    #[inline]
    fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    #[inline]
    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.data.get(self.pos + offset).copied()
    }

    #[inline]
    fn next(&mut self) -> Result<u8, BytecodeError> {
        if self.pos >= self.data.len() {
            return Err(BytecodeError::new(format!(
                "Unexpected EOF at code offset {:#X}",
                self.pos
            )));
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }

    #[inline]
    fn read_u16(&mut self) -> Result<u16, BytecodeError> {
        if self.pos + 2 > self.data.len() {
            return Err(BytecodeError::new(format!(
                "Unexpected EOF reading u16 at {:#X}",
                self.pos
            )));
        }
        let v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    #[inline]
    fn read_i32_site(&mut self) -> Result<JumpPatchSite, BytecodeError> {
        if self.pos + 4 > self.data.len() {
            return Err(BytecodeError::new(format!(
                "Unexpected EOF reading i32 jump target at {:#X}",
                self.pos
            )));
        }
        let patch_offset = self.pos;
        let target = i32::from_le_bytes([
            self.data[self.pos],
            self.data[self.pos + 1],
            self.data[self.pos + 2],
            self.data[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(JumpPatchSite {
            patch_offset,
            target,
        })
    }

    #[inline]
    fn expect(&mut self, expected: u8, ctx: &str) -> Result<(), BytecodeError> {
        let b = self.next()?;
        if b != expected {
            return Err(BytecodeError::new(format!(
                "{ctx}: expected {expected:#04X}, got {b:#04X} at {:#X}",
                self.pos - 1
            )));
        }
        Ok(())
    }

    #[inline]
    fn look_ahead_bytes(&self, pat: &[u8]) -> bool {
        self.data.get(self.pos..self.pos + pat.len()) == Some(pat)
    }

    #[inline]
    fn look_ahead_print_marker(&self) -> bool {
        self.look_ahead_bytes(b"###PRINT(")
            || self.look_ahead_bytes(b"###PR\x01\x00T(")
    }

    #[inline]
    fn match_print_marker(&mut self) -> bool {
        if self.look_ahead_bytes(b"###PRINT(") {
            self.pos += 9;
            true
        } else if self.look_ahead_bytes(b"###PR\x01\x00T(") {
            self.pos += 9;
            true
        } else {
            false
        }
    }

    #[inline]
    fn match_backslash_op(&mut self, lo: u8, hi: u8) -> Option<u8> {
        if self.pos + 1 < self.data.len() && self.data[self.pos] == 0x5C {
            let b1 = self.data[self.pos + 1];
            if (lo..=hi).contains(&b1) {
                self.pos += 2;
                return Some(b1);
            }
        }
        None
    }

    fn scan_expr(&mut self) -> Result<(), BytecodeError> {
        self.scan_expr_cond()?;
        while self.match_backslash_op(0x3C, 0x3D).is_some() {
            self.scan_expr_cond()?;
        }
        Ok(())
    }

    fn scan_expr_cond(&mut self) -> Result<(), BytecodeError> {
        self.scan_expr_arith()?;
        while self.match_backslash_op(0x28, 0x2D).is_some() {
            self.scan_expr_arith()?;
        }
        Ok(())
    }

    fn scan_expr_arith(&mut self) -> Result<(), BytecodeError> {
        let skip_hi = |r: &mut Self| -> Result<(), BytecodeError> {
            while r.match_backslash_op(0x02, 0x09).is_some() {
                r.scan_expr_term()?;
            }
            Ok(())
        };
        self.scan_expr_term()?;
        skip_hi(self)?;
        while self.match_backslash_op(0x00, 0x01).is_some() {
            self.scan_expr_term()?;
            skip_hi(self)?;
        }
        Ok(())
    }

    fn scan_expr_term(&mut self) -> Result<(), BytecodeError> {
        let b = self.next()?;
        match b {
            b'$' => self.scan_expr_token(),
            b'(' => {
                self.scan_expr()?;
                if self.peek() == Some(b')') {
                    self.pos += 1;
                }
                Ok(())
            }
            0x5C => {
                let b1 = self.next()?;
                match b1 {
                    0x00 | 0x01 => self.scan_expr_term(),
                    _ => Err(BytecodeError::new(format!(
                        "Unexpected 0x5C {b1:#04X} in expr term at {:#X}",
                        self.pos - 2
                    ))),
                }
            }
            _ => Err(BytecodeError::new(format!(
                "Expected $/\\/( in expr term, got {b:#04X} at {:#X}",
                self.pos - 1
            ))),
        }
    }

    fn scan_expr_token(&mut self) -> Result<(), BytecodeError> {
        let tok = self.next()?;
        match tok {
            0xFF => {
                if self.pos + 4 > self.data.len() {
                    return Err(BytecodeError::new(format!(
                        "EOF in i32 literal at {:#X}",
                        self.pos
                    )));
                }
                self.pos += 4;
                Ok(())
            }
            0xC8 => Ok(()),
            _ => {
                if self.peek() == Some(b'[') {
                    self.pos += 1;
                }
                self.scan_expr()?;
                if self.peek() == Some(b']') {
                    self.pos += 1;
                }
                Ok(())
            }
        }
    }

    fn quoted_close_delimiter(b: u8) -> bool {
        matches!(b, 0 | b')' | b',' | b'\n' | b'}' | b'$')
    }

    fn has_quote_before_close_delimiter(&self, select_text_mode: bool) -> bool {
        let mut i = self.pos;
        while i < self.data.len() {
            match self.data[i] {
                b'"' => return true,
                b')' | b'\n' | b'}' | b'$' => return false,
                b',' => {
                    if !select_text_mode {
                        return false;
                    }
                    let ends = match self.data.get(i + 1).copied() {
                        None => true,
                        Some(b'"' | b'\n' | b'(' | b',' | b'}') => true,
                        _ => false,
                    };
                    if ends {
                        return false;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        false
    }

    fn scan_string_quot(
        &mut self,
        stop_after_close: bool,
        select_text_mode: bool,
        wrote_any: &mut bool,
    ) -> bool {
        while let Some(&c) = self.data.get(self.pos) {
            self.pos += 1;
            match c {
                b'\\' => {
                    if self.peek() == Some(b'"') {
                        self.pos += 1;
                    }
                    *wrote_any = true;
                }
                b'"' => {
                    if stop_after_close {
                        if let Some(next) = self.peek() {
                            if next == b'"' {
                                let after = self.peek_at(1).unwrap_or(0);
                                if Self::quoted_close_delimiter(after) {
                                    self.pos += 1;
                                    *wrote_any = true;
                                }
                                return false;
                            }
                            if !Self::quoted_close_delimiter(next)
                                && self.has_quote_before_close_delimiter(select_text_mode)
                            {
                                *wrote_any = true;
                                continue;
                            }
                            if next == b'#' || is_ascii_string_start(next) || is_sjis_lead(next) {
                                return true;
                            }
                        }
                        return false;
                    }
                    return true;
                }
                _ => {
                    if is_sjis_lead(c) && self.pos < self.data.len() {
                        self.pos += 1;
                    }
                    *wrote_any = true;
                }
            }
        }
        false
    }

    fn scan_string_unquot(
        &mut self,
        split_adjacent: bool,
        quote_delimiter: bool,
        select_text_mode: bool,
    ) -> Result<Range<usize>, BytecodeError> {
        let start = self.pos;
        let mut wrote_any = false;

        while let Some(c) = self.peek() {
            match c {
                b'"' => {
                    if split_adjacent && wrote_any {
                        self.pos += 1;
                        break;
                    }
                    if quote_delimiter
                        && wrote_any
                        && Self::quoted_close_delimiter(self.peek_at(1).unwrap_or(0))
                    {
                        self.pos += 1;
                        break;
                    }
                    let stop_after_close = !wrote_any;
                    self.pos += 1;
                    if !self.scan_string_quot(stop_after_close, select_text_mode, &mut wrote_any) {
                        break;
                    }
                }
                b'#' => {
                    if self.match_print_marker() {
                        self.scan_expr()?;
                        let _ = self.expect(b')', "string_unquot/print");
                        wrote_any = true;
                    } else {
                        break;
                    }
                }
                _ if is_ascii_string_start(c) => {
                    self.pos += 1;
                    wrote_any = true;
                }
                _ if is_sjis_lead(c) => {
                    self.pos += 1;
                    if self.pos < self.data.len() {
                        self.pos += 1;
                    }
                    wrote_any = true;
                }
                _ => break,
            }
        }

        Ok(start..self.pos)
    }

    fn skip_debug_separators(&mut self) -> Result<(), BytecodeError> {
        while let Some(b) = self.peek() {
            match b {
                b',' => self.pos += 1,
                b'\n' => {
                    self.pos += 1;
                    let _ = self.read_u16()?;
                }
                _ => break,
            }
        }
        Ok(())
    }

    fn starts_structural_tuple_arg(&self) -> bool {
        if self.peek() != Some(b'(') {
            return false;
        }
        let mut i = self.pos + 1;
        while i < self.data.len() {
            match self.data[i] {
                b',' => i += 1,
                b'\n' => i += 3,
                b => {
                    return b == b'"'
                        || b == b'#'
                        || b == b'a'
                        || is_ascii_string_start(b)
                        || is_sjis_lead(b);
                }
            }
        }
        false
    }

    fn scan_data_arg(
        &mut self,
        select_text_mode: bool,
    ) -> Result<Option<Range<usize>>, BytecodeError> {
        self.skip_debug_separators()?;
        let b = self.next()?;
        match b {
            b'a' => {
                let _idx = self.next()?;
                if self.peek() == Some(b'(') {
                    self.pos += 1;
                    while !self.at_end() {
                        if self.peek() == Some(b')') {
                            self.pos += 1;
                            break;
                        }
                        self.scan_data_arg(select_text_mode)?;
                    }
                } else {
                    self.scan_data_arg(select_text_mode)?;
                }
                Ok(None)
            }
            b'"' => {
                self.pos -= 1;
                let range = self.scan_string_unquot(false, false, select_text_mode)?;
                Ok(Some(range))
            }
            _ if is_ascii_string_start(b) || is_sjis_lead(b) => {
                self.pos -= 1;
                let range = self.scan_string_unquot(false, false, select_text_mode)?;
                Ok(Some(range))
            }
            b'#' if self.data.get(self.pos - 1..self.pos + 8) == Some(b"###PRINT(")
                || self.data.get(self.pos - 1..self.pos + 8) == Some(b"###PR\x01\x00T(") =>
            {
                self.pos -= 1;
                let range = self.scan_string_unquot(false, false, select_text_mode)?;
                Ok(Some(range))
            }
            _ => {
                self.pos -= 1;
                self.scan_expr()?;
                Ok(None)
            }
        }
    }

    fn scan_structural_tuple_arg(&mut self) -> Result<(), BytecodeError> {
        self.expect(b'(', "structural_tuple/open")?;
        let mut local_depth = 1usize;
        while !self.at_end() && local_depth > 0 {
            let Some(b) = self.peek() else {
                break;
            };
            match b {
                b')' => {
                    self.pos += 1;
                    local_depth -= 1;
                }
                b'(' => {
                    if local_depth == 1 {
                        self.scan_data_arg(false)?;
                    } else {
                        self.pos += 1;
                        local_depth += 1;
                    }
                }
                b',' => self.pos += 1,
                b'\n' => {
                    self.pos += 1;
                    let _ = self.read_u16()?;
                }
                _ => {
                    self.scan_data_arg(false)?;
                }
            }
        }
        Ok(())
    }

    fn scan_func_args(&mut self) -> Result<Vec<Option<Range<usize>>>, BytecodeError> {
        let mut arg_ranges = Vec::new();
        if self.peek() != Some(b'(') {
            return Ok(arg_ranges);
        }
        self.pos += 1;
        let complex_form = self.peek() == Some(b'(');

        while !self.at_end() {
            let Some(b) = self.peek() else {
                break;
            };
            match b {
                b')' => {
                    self.pos += 1;
                    return Ok(arg_ranges);
                }
                b'(' => {
                    if !complex_form && !self.starts_structural_tuple_arg() {
                        let range = self.scan_data_arg(false)?;
                        arg_ranges.push(range);
                    } else {
                        self.scan_structural_tuple_arg()?;
                        arg_ranges.push(None);
                    }
                }
                b',' => self.pos += 1,
                b'\n' => {
                    self.pos += 1;
                    let _ = self.read_u16()?;
                }
                _ => {
                    let range = self.scan_data_arg(false)?;
                    arg_ranges.push(range);
                }
            }
        }

        Ok(arg_ranges)
    }

    fn scan_select_cond(&mut self) -> Result<(), BytecodeError> {
        self.expect(b'(', "select_cond/open")?;
        loop {
            let b = self.peek().ok_or_else(|| {
                BytecodeError::new(format!("EOF inside select_cond at {:#X}", self.pos))
            })?;
            if b == b')' {
                self.pos += 1;
                return Ok(());
            }
            if b == b'(' {
                self.pos += 1;
                self.scan_expr()?;
                self.expect(b')', "select_cond/expr-close")?;
            }
            let effect = self.next()?;
            let wants_arg = match effect {
                b'0' | b'1' | b'4' => true,
                b'2' | b'3' => false,
                _ => {
                    return Err(BytecodeError::new(format!(
                        "Unknown select effect byte {effect:#04X} at {:#X}",
                        self.pos - 1
                    )));
                }
            };
            if wants_arg {
                if let Some(p) = self.peek() {
                    if p != b')' && !(b'0'..=b'9').contains(&p) {
                        self.scan_expr()?;
                    }
                }
            }
        }
    }

    fn match_seen_end(&mut self) -> bool {
        if !self.look_ahead_bytes(SEEN_END_PREFIX) {
            return false;
        }
        self.pos += SEEN_END_PREFIX.len();
        while self.peek() == Some(0xFF) {
            self.pos += 1;
        }
        true
    }
}

#[derive(Debug, Clone, Copy)]
enum MergeState {
    None,
    LatestSlot(usize),
    StandaloneFontSize(usize),
}

enum TextoutOutcome {
    SeenEnd,
    RawControl,
    StubOrControlOnly,
    ResourceSpan(Range<usize>),
}

fn scan_textout_command(r: &mut ByteReader<'_>, start: usize) -> Result<TextoutOutcome, BytecodeError> {
    if r.match_seen_end() {
        return Ok(TextoutOutcome::SeenEnd);
    }

    let mut raw_buf: Vec<u8> = Vec::new();
    let mut rendered_for_stub = String::new();
    let mut in_quot = false;

    while let Some(c) = r.peek() {
        if !in_quot {
            match c {
                b'#' => {
                    if r.match_print_marker() {
                        let expr_start = r.pos;
                        r.scan_expr()?;
                        let _ = r.expect(b')', "textout/print");
                        raw_buf.extend_from_slice(&r.data[expr_start.saturating_sub(9)..r.pos]);
                        rendered_for_stub.push_str("\\s{x}");
                        continue;
                    }
                    break;
                }
                0x00 | b'$' | b'\n' | b'@' => break,
                b'"' => {
                    r.pos += 1;
                    in_quot = true;
                    continue;
                }
                b',' => {
                    r.pos += 1;
                    continue;
                }
                b'\\' => {
                    r.pos += 1;
                    raw_buf.push(b'\\');
                    rendered_for_stub.push_str("\\\\");
                    continue;
                }
                b'\'' => {
                    r.pos += 1;
                    raw_buf.push(b'\'');
                    rendered_for_stub.push('\'');
                    continue;
                }
                _ => {}
            }

            if c == b'<' {
                r.pos += 1;
                raw_buf.push(b'<');
                rendered_for_stub.push_str("\\<");
                continue;
            }
            if c == b'/' && r.peek_at(1) == Some(b'/') {
                r.pos += 2;
                raw_buf.extend_from_slice(b"//");
                rendered_for_stub.push_str("\\//");
                continue;
            }
            if c == b'{' && r.peek_at(1) == Some(b'-') {
                r.pos += 2;
                raw_buf.extend_from_slice(b"{-");
                rendered_for_stub.push_str("{\\-");
                continue;
            }

            if c == 0x81 {
                match r.peek_at(1) {
                    Some(0x79) => {
                        r.pos += 2;
                        raw_buf.extend_from_slice(&[0x81, 0x79]);
                        rendered_for_stub.push_str("\\{");
                        continue;
                    }
                    Some(0x7A) => {
                        r.pos += 2;
                        raw_buf.extend_from_slice(&[0x81, 0x7A]);
                        rendered_for_stub.push('}');
                        continue;
                    }
                    Some(0x93 | 0x96)
                        if r.peek_at(2) == Some(0x82)
                            && matches!(r.peek_at(3), Some(0x60..=0x79)) =>
                    {
                        let mut len = 4usize;
                        if r.peek_at(len) == Some(0x82)
                            && matches!(r.peek_at(len + 1), Some(0x60..=0x79))
                        {
                            len += 2;
                        }
                        if r.peek_at(len) == Some(0x82)
                            && matches!(r.peek_at(len + 1), Some(0x4F..=0x58))
                        {
                            len += 2;
                        }
                        raw_buf.extend_from_slice(&r.data[r.pos..r.pos + len]);
                        r.pos += len;
                        rendered_for_stub.push_str("\\m{A}");
                        continue;
                    }
                    _ => {}
                }
            }

            if is_sjis_lead(c) {
                r.pos += 1;
                raw_buf.push(c);
                if let Some(c2) = r.peek() {
                    r.pos += 1;
                    raw_buf.push(c2);
                    rendered_for_stub.push('字');
                } else {
                    break;
                }
                continue;
            }

            r.pos += 1;
            raw_buf.push(c);
            if (0x20..0x80).contains(&c) {
                rendered_for_stub.push(c as char);
            } else {
                rendered_for_stub.push_str(&format!("\\x{{{c:02x}}}"));
            }
        } else {
            r.pos += 1;
            match c {
                b'"' => in_quot = false,
                b'\\' => {
                    if r.peek() == Some(b'"') {
                        r.pos += 1;
                        raw_buf.push(b'"');
                        rendered_for_stub.push('"');
                    } else {
                        raw_buf.push(b'\\');
                        rendered_for_stub.push_str("\\\\");
                    }
                }
                b'\'' => {
                    raw_buf.push(b'\'');
                    rendered_for_stub.push('\'');
                }
                _ if is_sjis_lead(c) => {
                    raw_buf.push(c);
                    if let Some(c2) = r.peek() {
                        r.pos += 1;
                        raw_buf.push(c2);
                        rendered_for_stub.push('字');
                    } else {
                        break;
                    }
                }
                _ => {
                    raw_buf.push(c);
                    if c == 0x7F {
                        rendered_for_stub.push('\x7F');
                    } else if c == 0x00 {
                        rendered_for_stub.push('\0');
                    } else {
                        rendered_for_stub.push(c as char);
                    }
                }
            }
        }
    }

    if raw_buf.is_empty() {
        return Ok(TextoutOutcome::StubOrControlOnly);
    }

    if raw_buf == [0xFF, 0x01] || rendered_for_stub == "\\x{ff}\\x{01}" {
        return Ok(TextoutOutcome::RawControl);
    }

    if is_seen_end_bytes(&raw_buf) {
        return Ok(TextoutOutcome::SeenEnd);
    }

    if is_only_control_escapes(&rendered_for_stub) || is_likely_stub_textout(&rendered_for_stub) {
        return Ok(TextoutOutcome::StubOrControlOnly);
    }

    Ok(TextoutOutcome::ResourceSpan(start..r.pos))
}

fn is_seen_end_bytes(b: &[u8]) -> bool {
    b.len() >= SEEN_END_PREFIX.len()
        && &b[..SEEN_END_PREFIX.len()] == SEEN_END_PREFIX
        && b[SEEN_END_PREFIX.len()..].iter().all(|&x| x == 0xFF)
}

fn is_only_control_escapes(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let bytes = s.as_bytes();
    let mut has_escape = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if matches!(c, b' ' | b'\t' | b'\\') {
            i += 1;
            continue;
        }
        if i > 0 && bytes[i - 1] == b'\\' && c == b'x' && bytes.get(i + 1) == Some(&b'{') {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j] != b'}' {
                if !bytes[j].is_ascii_hexdigit() {
                    return false;
                }
                j += 1;
            }
            if j >= bytes.len() {
                return false;
            }
            i = j + 1;
            has_escape = true;
            continue;
        }
        return false;
    }
    has_escape
}

fn is_likely_stub_textout(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let mut has_stub = false;
    let mut readable = 0usize;
    let mut total = 0usize;
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c == b'\\' && bytes.get(i + 1) == Some(&b'x') && bytes.get(i + 2) == Some(&b'{') {
            if let Some(rel_end) = bytes[i + 3..].iter().position(|&b| b == b'}') {
                has_stub = true;
                total += 1;
                i = i + 3 + rel_end + 1;
                continue;
            }
        }
        if c == 0x7F || c == 0x00 {
            has_stub = true;
            total += 1;
            i += 1;
            continue;
        }
        if c == 0xEF && bytes.get(i + 1..i + 3) == Some(&[0xBF, 0xBD]) {
            has_stub = true;
            total += 1;
            i += 3;
            continue;
        }
        if matches!(c, b' ' | b'\t' | b'\\' | b'\n' | b'\r') {
            i += 1;
            continue;
        }
        readable += 1;
        total += 1;
        if c < 0x80 || c < 0xC0 {
            i += 1;
        } else if c < 0xE0 {
            i += 2;
        } else if c < 0xF0 {
            i += 3;
        } else {
            i += 4;
        }
    }
    if !has_stub {
        return false;
    }
    if readable < 3 {
        return true;
    }
    let stubs = total - readable;
    if (stubs > 0 && readable < stubs / 2) || (total > 0 && stubs * 10 >= total) {
        return true;
    }
    false
}

/// Scans an uncompressed RealLive V2 scene binary (header + uncompressed bytecode).
pub fn scan_scene(scene_bytes: &[u8]) -> Result<ScannedScene, BytecodeError> {
    if scene_bytes.len() < 0x1D0 {
        return Err(BytecodeError::new(format!(
            "Scene too small for RealLive V2 header ({} bytes)",
            scene_bytes.len()
        )));
    }

    let data_offset = u32::from_le_bytes(scene_bytes[0x20..0x24].try_into().unwrap()) as usize;
    let uncompressed_size = u32::from_le_bytes(scene_bytes[0x24..0x28].try_into().unwrap()) as usize;
    let kidoku_count = u32::from_le_bytes(scene_bytes[0x0C..0x10].try_into().unwrap()) as usize;

    if data_offset < 0x1D0 || data_offset > scene_bytes.len() {
        return Err(BytecodeError::new(format!(
            "Invalid data_offset {data_offset:#X} (scene len={})",
            scene_bytes.len()
        )));
    }

    let mut entry_points = [0i32; 100];
    for (i, slot) in entry_points.iter_mut().enumerate() {
        let off = 0x34 + i * 4;
        *slot = i32::from_le_bytes(scene_bytes[off..off + 4].try_into().unwrap());
    }

    let code = &scene_bytes[data_offset..];
    let mut r = ByteReader::new(code);
    let mut boundaries = Vec::with_capacity(code.len() / 8 + 16);
    let mut jump_sites = Vec::new();
    let mut slots: Vec<ResourceSlot> = Vec::new();
    let mut merge_state = MergeState::None;

    while !r.at_end() {
        let cmd_start = r.pos;
        boundaries.push(cmd_start);
        let b = r.next()?;

        match b {
            0x00 => {
                merge_state = MergeState::None;
            }
            b'\n' => {
                let _line = r.read_u16()?;
                // Debug lines are merge-transparent
            }
            b',' => {
                // Debug commas are merge-transparent
            }
            b'@' | b'!' => {
                let _idx = r.read_u16()?;
                merge_state = MergeState::None;
            }
            b'$' => {
                r.scan_expr_token()?;
                if r.match_backslash_op(0x14, 0x1E).is_none() {
                    let next = r.peek().unwrap_or(0);
                    return Err(BytecodeError::new(format!(
                        "Expected '\\' [0x14..=0x1E] in assignment, got {next:#04X} at {:#X}",
                        r.pos
                    )));
                }
                r.scan_expr()?;
                merge_state = MergeState::None;
            }
            b'#' => {
                r.pos -= 1;
                if r.look_ahead_print_marker() {
                    match scan_textout_command(&mut r, cmd_start)? {
                        TextoutOutcome::SeenEnd | TextoutOutcome::StubOrControlOnly => {
                            merge_state = MergeState::None;
                        }
                        TextoutOutcome::RawControl => {
                            merge_state = MergeState::None;
                        }
                        TextoutOutcome::ResourceSpan(span) => match merge_state {
                            MergeState::LatestSlot(idx) => {
                                slots[idx].byte_range.end = span.end;
                            }
                            MergeState::StandaloneFontSize(fs_start) => {
                                let res_idx = slots.len();
                                slots.push(ResourceSlot {
                                    res_idx,
                                    kind: ResourceSlotKind::TextoutSpan,
                                    byte_range: fs_start..span.end,
                                });
                                merge_state = MergeState::LatestSlot(res_idx);
                            }
                            MergeState::None => {
                                let res_idx = slots.len();
                                slots.push(ResourceSlot {
                                    res_idx,
                                    kind: ResourceSlotKind::TextoutSpan,
                                    byte_range: span,
                                });
                                merge_state = MergeState::LatestSlot(res_idx);
                            }
                        },
                    }
                    continue;
                }

                r.pos += 1; // '#'
                let op = Opcode {
                    op_type: r.next()?,
                    op_module: r.next()?,
                    func_num: r.read_u16()?,
                    argc: r.read_u16()?,
                    overload: r.next()?,
                };

                // Control-flow opcodes with 4-byte jump targets (Jmp=1, Os=5, Bra=6)
                if op.op_type == 0
                    && matches!(
                        (op.op_module, op.func_num),
                        (1, 0 | 5) | (5, 1 | 5) | (6, 1 | 5)
                    )
                {
                    jump_sites.push(r.read_i32_site()?);
                    merge_state = MergeState::None;
                } else if op.op_type == 0
                    && matches!(
                        (op.op_module, op.func_num),
                        (1, 1 | 2 | 6 | 7) | (5, 2 | 6 | 7) | (6, 0 | 2 | 6 | 7)
                    )
                {
                    r.expect(b'(', "cond_goto/open")?;
                    r.scan_expr()?;
                    r.expect(b')', "cond_goto/close")?;
                    jump_sites.push(r.read_i32_site()?);
                    merge_state = MergeState::None;
                } else if op.op_type == 0
                    && matches!((op.op_module, op.func_num), (1, 3 | 8) | (5, 3 | 8) | (6, 3 | 8))
                {
                    r.expect(b'(', "goto_on/open")?;
                    r.scan_expr()?;
                    r.expect(b')', "goto_on/close")?;
                    r.expect(b'{', "goto_on/brace-open")?;
                    for _ in 0..op.argc {
                        jump_sites.push(r.read_i32_site()?);
                    }
                    r.expect(b'}', "goto_on/brace-close")?;
                    merge_state = MergeState::None;
                } else if op.op_type == 0
                    && matches!((op.op_module, op.func_num), (1, 4 | 9) | (5, 9) | (6, 4 | 9))
                {
                    r.expect(b'(', "goto_case/open")?;
                    r.scan_expr()?;
                    r.expect(b')', "goto_case/close")?;
                    r.expect(b'{', "goto_case/brace-open")?;
                    for _ in 0..op.argc {
                        if r.peek() == Some(b'(') && r.peek_at(1) == Some(b')') {
                            r.pos += 2;
                        } else {
                            r.expect(b'(', "goto_case/case-open")?;
                            r.scan_expr()?;
                            r.expect(b')', "goto_case/case-close")?;
                        }
                        jump_sites.push(r.read_i32_site()?);
                    }
                    r.expect(b'}', "goto_case/brace-close")?;
                    merge_state = MergeState::None;
                } else if op.op_type == 0 && matches!((op.op_module, op.func_num), (1, 16) | (6, 16))
                {
                    let _ = r.scan_func_args()?;
                    jump_sites.push(r.read_i32_site()?);
                    merge_state = MergeState::None;
                } else if op.op_type == 0 && matches!((op.op_module, op.func_num), (1, 10) | (5, 10))
                {
                    merge_state = MergeState::None;
                } else if is_select_block_fn(op.op_type, op.op_module, op.func_num) {
                    if r.peek() == Some(b'(') {
                        r.pos += 1;
                        r.scan_expr()?;
                        r.expect(b')', "select/expr-close")?;
                    }
                    if r.peek() == Some(b'{') {
                        r.pos += 1;
                        for _ in 0..op.argc {
                            r.skip_debug_separators()?;
                            if r.peek() == Some(b'\n') {
                                continue;
                            }
                            if r.look_ahead_bytes(b"###PRINT(\"\")")
                                || r.look_ahead_bytes(b"###PR\x01\x00T(\"\")")
                            {
                                r.pos += 12;
                                continue;
                            }
                            if r.peek() == Some(b'(') {
                                r.scan_select_cond()?;
                            }
                            if matches!(r.peek(), None | Some(b'\n' | b',' | b'}')) {
                                continue;
                            }
                            if let Some(range) = r.scan_data_arg(true)? {
                                let res_idx = slots.len();
                                slots.push(ResourceSlot {
                                    res_idx,
                                    kind: ResourceSlotKind::SelectItem,
                                    byte_range: range,
                                });
                            }
                        }
                        r.skip_debug_separators()?;
                        r.expect(b'}', "select/brace-close")?;
                    }
                    merge_state = MergeState::None;
                } else {
                    let arg_ranges = r.scan_func_args()?;
                    if let Some(param_idx) = inline_res_param_index(op) {
                        if let Some(Some(range)) = arg_ranges.get(param_idx) {
                            let res_idx = slots.len();
                            slots.push(ResourceSlot {
                                res_idx,
                                kind: ResourceSlotKind::InlineArg,
                                byte_range: range.clone(),
                            });
                        }
                        merge_state = MergeState::None;
                    } else if let Some((is_textout_flag, is_fontsize)) = classify_ccode(op) {
                        match merge_state {
                            MergeState::LatestSlot(idx) => {
                                slots[idx].byte_range.end = r.pos;
                            }
                            MergeState::StandaloneFontSize(fs_start) => {
                                let res_idx = slots.len();
                                slots.push(ResourceSlot {
                                    res_idx,
                                    kind: ResourceSlotKind::TextoutSpan,
                                    byte_range: fs_start..r.pos,
                                });
                                merge_state = MergeState::LatestSlot(res_idx);
                            }
                            _ if is_textout_flag => {
                                let res_idx = slots.len();
                                slots.push(ResourceSlot {
                                    res_idx,
                                    kind: ResourceSlotKind::TextoutSpan,
                                    byte_range: cmd_start..r.pos,
                                });
                                merge_state = MergeState::LatestSlot(res_idx);
                            }
                            _ if is_fontsize => {
                                merge_state = MergeState::StandaloneFontSize(cmd_start);
                            }
                            _ => {
                                merge_state = MergeState::None;
                            }
                        }
                    } else {
                        merge_state = MergeState::None;
                    }
                }
            }
            _ => {
                r.pos -= 1;
                match scan_textout_command(&mut r, cmd_start)? {
                    TextoutOutcome::SeenEnd => {
                        merge_state = MergeState::None;
                    }
                    TextoutOutcome::StubOrControlOnly => {
                        // Dropped stub does not interrupt folding
                    }
                    TextoutOutcome::RawControl => {
                        merge_state = MergeState::None;
                    }
                    TextoutOutcome::ResourceSpan(span) => match merge_state {
                        MergeState::LatestSlot(idx) => {
                            slots[idx].byte_range.end = span.end;
                        }
                        MergeState::StandaloneFontSize(fs_start) => {
                            let res_idx = slots.len();
                            slots.push(ResourceSlot {
                                res_idx,
                                kind: ResourceSlotKind::TextoutSpan,
                                byte_range: fs_start..span.end,
                            });
                            merge_state = MergeState::LatestSlot(res_idx);
                        }
                        MergeState::None => {
                            let res_idx = slots.len();
                            slots.push(ResourceSlot {
                                res_idx,
                                kind: ResourceSlotKind::TextoutSpan,
                                byte_range: span,
                            });
                            merge_state = MergeState::LatestSlot(res_idx);
                        }
                    },
                }
            }
        }
    }

    Ok(ScannedScene {
        data_offset,
        uncompressed_size,
        entry_points,
        kidoku_count,
        boundaries,
        jump_sites,
        slots,
    })
}

/// Replaces selected `ResourceSlot` spans and relocates every jump target & header entrypoint.
pub fn relocate_scene(
    scene_bytes: &[u8],
    replacements: &BTreeMap<usize, Vec<u8>>,
) -> Result<Vec<u8>, BytecodeError> {
    let scanned = scan_scene(scene_bytes)?;
    let code = &scene_bytes[scanned.data_offset..];
    let boundary_set: HashSet<usize> = scanned.boundaries.iter().copied().collect();

    for (&res_idx, _) in replacements {
        if res_idx >= scanned.slots.len() {
            return Err(BytecodeError::new(format!(
                "Replacement resource index #{res_idx:04} exceeds scanned slot count {}",
                scanned.slots.len()
            )));
        }
    }

    // Build sorted non-overlapping spans for replaced slots
    let mut active_spans: Vec<(usize, usize, &[u8])> = Vec::with_capacity(replacements.len());
    for (&res_idx, new_bytes) in replacements {
        let range = &scanned.slots[res_idx].byte_range;
        active_spans.push((range.start, range.end, new_bytes.as_slice()));
    }
    active_spans.sort_by_key(|(s, _, _)| *s);
    for w in active_spans.windows(2) {
        if w[0].1 > w[1].0 {
            return Err(BytecodeError::new(format!(
                "Overlapping replacement spans [{}..{}] and [{}..{}]",
                w[0].0, w[0].1, w[1].0, w[1].1
            )));
        }
    }

    // Check that no jump site or active entrypoint points inside the interior of a replaced span
    for j in &scanned.jump_sites {
        let tgt = j.target as isize;
        if tgt < 0 || tgt as usize > code.len() {
            return Err(BytecodeError::new(format!(
                "Out-of-bounds jump target {} at code offset {:#X}",
                j.target, j.patch_offset
            )));
        }
        let u = tgt as usize;
        if u != code.len() && !boundary_set.contains(&u) {
            return Err(BytecodeError::new(format!(
                "Jump target {u:#X} at {:#X} is not on an instruction boundary",
                j.patch_offset
            )));
        }
    }

    let mut old_to_new: Vec<Option<usize>> = vec![None; code.len() + 1];
    let mut new_code = Vec::with_capacity(code.len() + 4096);
    let mut new_jump_offsets: Vec<(usize, i32)> = Vec::with_capacity(scanned.jump_sites.len());

    let mut cursor = 0usize;
    let mut jump_cursor = 0usize;

    for (span_start, span_end, repl_bytes) in &active_spans {
        while cursor < *span_start {
            // Advance jump pointers that sit before span_start
            while jump_cursor < scanned.jump_sites.len()
                && scanned.jump_sites[jump_cursor].patch_offset == cursor
            {
                new_jump_offsets.push((new_code.len(), scanned.jump_sites[jump_cursor].target));
                jump_cursor += 1;
            }
            old_to_new[cursor] = Some(new_code.len());
            new_code.push(code[cursor]);
            cursor += 1;
        }

        // Record offset for start of span
        old_to_new[*span_start] = Some(new_code.len());
        // Skip any jump sites whose target fell inside (cannot be interior of replaced span)
        for js in &scanned.jump_sites {
            let t = js.target as usize;
            if t > *span_start && t < *span_end {
                return Err(BytecodeError::new(format!(
                    "Jump from {:#X} targets interior offset {t:#X} inside replaced span [{span_start:#X}..{span_end:#X}]",
                    js.patch_offset
                )));
            }
        }
        for (slot_i, &ep) in scanned.entry_points.iter().enumerate() {
            let t = ep as usize;
            if ep >= 0 && t > *span_start && t < *span_end {
                return Err(BytecodeError::new(format!(
                    "Entrypoint {slot_i} targets interior offset {t:#X} inside replaced span [{span_start:#X}..{span_end:#X}]"
                )));
            }
        }

        new_code.extend_from_slice(repl_bytes);
        while jump_cursor < scanned.jump_sites.len()
            && scanned.jump_sites[jump_cursor].patch_offset < *span_end
        {
            jump_cursor += 1;
        }
        cursor = *span_end;
    }

    while cursor < code.len() {
        while jump_cursor < scanned.jump_sites.len()
            && scanned.jump_sites[jump_cursor].patch_offset == cursor
        {
            new_jump_offsets.push((new_code.len(), scanned.jump_sites[jump_cursor].target));
            jump_cursor += 1;
        }
        old_to_new[cursor] = Some(new_code.len());
        new_code.push(code[cursor]);
        cursor += 1;
    }
    old_to_new[code.len()] = Some(new_code.len());

    // Patch relocated jump targets
    for (new_patch_off, old_target) in new_jump_offsets {
        let old_u = old_target as usize;
        let new_target = old_to_new[old_u].ok_or_else(|| {
            BytecodeError::new(format!(
                "Failed to relocate jump target {old_u:#X} -> new offset missing"
            ))
        })?;
        new_code[new_patch_off..new_patch_off + 4]
            .copy_from_slice(&(new_target as i32).to_le_bytes());
    }

    let mut out = Vec::with_capacity(scanned.data_offset + new_code.len());
    out.extend_from_slice(&scene_bytes[..scanned.data_offset]);

    // Update header entry_points[0..100] at 0x34..0x1C4
    for (i, &old_ep) in scanned.entry_points.iter().enumerate() {
        if old_ep < 0 {
            continue;
        }
        let old_u = old_ep as usize;
        if old_u > code.len() {
            return Err(BytecodeError::new(format!(
                "Header entrypoint[{i}] = {old_u:#X} exceeds code len {:#X}",
                code.len()
            )));
        }
        let new_ep = old_to_new[old_u].ok_or_else(|| {
            BytecodeError::new(format!(
                "Failed to relocate header entrypoint[{i}] offset {old_u:#X}"
            ))
        })?;
        let hdr_off = 0x34 + i * 4;
        out[hdr_off..hdr_off + 4].copy_from_slice(&(new_ep as i32).to_le_bytes());
    }

    // Update uncompressed_size at 0x24..0x28
    out[0x24..0x28].copy_from_slice(&(new_code.len() as u32).to_le_bytes());
    out.extend_from_slice(&new_code);
    Ok(out)
}

/// Verifies a scene's bytecode integrity and confirms no-op relocation is byte-for-byte identical.
pub fn verify_scene_bytecode(scene_bytes: &[u8]) -> Result<SceneVerifyReport, BytecodeError> {
    let scanned = scan_scene(scene_bytes)?;
    let code_len = scene_bytes.len() - scanned.data_offset;
    let boundary_set: HashSet<usize> = scanned.boundaries.iter().copied().collect();

    for j in &scanned.jump_sites {
        if j.target < 0 || (j.target as usize) > code_len {
            return Err(BytecodeError::new(format!(
                "Jump target {} at {:#X} out of code bounds 0..={code_len:#X}",
                j.target, j.patch_offset
            )));
        }
        let t = j.target as usize;
        if t != code_len && !boundary_set.contains(&t) {
            return Err(BytecodeError::new(format!(
                "Dangling jump target {t:#X} at {:#X}",
                j.patch_offset
            )));
        }
    }

    let mut non_zero_eps = 0usize;
    for (i, &ep) in scanned.entry_points.iter().enumerate() {
        if ep < 0 || (ep as usize) > code_len {
            return Err(BytecodeError::new(format!(
                "Entrypoint[{i}] = {ep} out of code bounds 0..={code_len:#X}"
            )));
        }
        let u = ep as usize;
        if u > 0 {
            non_zero_eps += 1;
        }
        if u != 0 && u != code_len && !boundary_set.contains(&u) {
            return Err(BytecodeError::new(format!(
                "Dangling entrypoint[{i}] = {u:#X}"
            )));
        }
    }

    let relocated = relocate_scene(scene_bytes, &BTreeMap::new())?;
    let mut expected = scene_bytes.to_vec();
    expected[0x24..0x28].copy_from_slice(&(code_len as u32).to_le_bytes());
    let identical = relocated == expected;
    if !identical {
        return Err(BytecodeError::new(
            "No-op relocation did not produce byte-for-byte identical bytecode",
        ));
    }

    Ok(SceneVerifyReport {
        instruction_count: scanned.boundaries.len(),
        jump_count: scanned.jump_sites.len(),
        entrypoint_count: non_zero_eps,
        slot_count: scanned.slots.len(),
        noop_relocation_identical: identical,
    })
}
