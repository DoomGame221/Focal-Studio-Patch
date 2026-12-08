//! `.utf` resource file parser & RealLive `10002` textout/select/inline Gaiji bytecode encoder.

use std::collections::BTreeMap;

use crate::pua::ThaiPuaMapper;

use super::stream::{BytecodeError, ResourceSlotKind};
use super::wordwrap::WordWrapContext;

/// Parses a `SEEN*.utf` resource file into an ordered map `<res_idx -> raw text>`.
///
/// Preserves intentional trailing whitespace (e.g. `\{\m{B}} ` before name interpolation),
/// while skipping blank lines, `//` comments, and `#character` header declarations.
pub fn parse_utf_resources(content: &str) -> Result<BTreeMap<usize, String>, BytecodeError> {
    let mut map = BTreeMap::new();
    let clean = content.strip_prefix('\u{FEFF}').unwrap_or(content);

    for (line_no, raw_line) in clean.lines().enumerate() {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with("#character") {
            continue;
        }

        if let Some(after_lt) = trimmed.strip_prefix('<') {
            if let Some(gt_idx) = after_lt.find('>') {
                let idx_str = &after_lt[..gt_idx];
                let idx = idx_str.parse::<usize>().map_err(|_| {
                    BytecodeError::new(format!(
                        "Invalid resource index <{idx_str}> at line {}",
                        line_no + 1
                    ))
                })?;
                let rest = &after_lt[gt_idx + 1..];
                let body = rest.strip_prefix(' ').unwrap_or(rest);
                map.insert(idx, body.to_string());
                continue;
            }
        }
    }

    Ok(map)
}

#[inline]
fn is_unsafe_unquoted_byte(b: u8) -> bool {
    if b >= 0x80 {
        return false;
    }
    !matches!(b, b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'?')
}

/// Encodes plain Unicode text to RealLive Gaiji + CP932 bytes (never producing raw 0x5C/0x22 confusion).
fn encode_text_chunk(text: &str, mapper: &ThaiPuaMapper) -> Vec<u8> {
    let pua = mapper.map_thai_to_pua(text);
    let mut bytes = Vec::with_capacity(pua.len() * 2);

    for c in pua.chars() {
        let cp = c as u32;
        if (crate::pua::PUA_START..=crate::pua::PUA_MAX).contains(&cp) {
            if let Some([lead, trail]) = crate::pua::pua_to_gaiji(c) {
                bytes.push(lead);
                bytes.push(trail);
                continue;
            }
        }
        if c.is_ascii() {
            bytes.push(c as u8);
        } else {
            let norm = match c {
                '\u{2014}' | '\u{2013}' => '\u{2015}',
                '\u{301C}' => '\u{FF5E}',
                '\u{2212}' => '\u{FF0D}',
                other => other,
            };
            let mut tmp = [0u8; 4];
            let (cow, _, has_err) = encoding_rs::SHIFT_JIS.encode(norm.encode_utf8(&mut tmp));
            if !has_err {
                bytes.extend_from_slice(&cow);
            } else {
                bytes.push(b'?');
            }
        }
    }

    bytes
}

fn contains_gaiji_pair(bytes: &[u8]) -> bool {
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if (0xF0..=0xFC).contains(&b) && i + 1 < bytes.len() {
            return true;
        }
        if matches!(b, 0x81..=0x9F | 0xE0..=0xEF) && i + 1 < bytes.len() {
            i += 2;
        } else {
            i += 1;
        }
    }
    false
}

/// Encodes a literal byte chunk inside or outside quotes carefully.
fn push_quoted_or_unquoted_run(out: &mut Vec<u8>, chunk: &[u8], in_quot: &mut bool, force_quote: bool) {
    if chunk.is_empty() {
        return;
    }

    let has_unsafe = force_quote || contains_gaiji_pair(chunk) || {
        let mut i = 0usize;
        let mut unsafe_found = false;
        while i < chunk.len() {
            let b = chunk[i];
            if b >= 0x80 {
                if i + 1 < chunk.len() {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if is_unsafe_unquoted_byte(b) {
                unsafe_found = true;
                break;
            }
            i += 1;
        }
        unsafe_found
    };

    if has_unsafe && !*in_quot {
        out.push(b'"');
        *in_quot = true;
    }

    let mut i = 0usize;
    while i < chunk.len() {
        let b = chunk[i];
        if b >= 0x80 && i + 1 < chunk.len() {
            out.push(b);
            out.push(chunk[i + 1]);
            i += 2;
            continue;
        }
        if b == b'"' {
            if !*in_quot {
                out.push(b'"');
                *in_quot = true;
            }
            out.extend_from_slice(b"\\\"");
        } else {
            out.push(b);
        }
        i += 1;
    }
}

#[inline]
fn set_quotes(out: &mut Vec<u8>, in_quot: &mut bool, want: bool) {
    if *in_quot != want {
        out.push(b'"');
        *in_quot = want;
    }
}

/// Encodes a RealLive Kepago expression string (e.g., `strS[1011]`, `strS[1200 + 0]`, `intA[0]`, `123`).
pub fn encode_expr(expr_raw: &str) -> Result<Vec<u8>, BytecodeError> {
    let expr = expr_raw.trim();
    if expr.is_empty() {
        return Err(BytecodeError::new("Empty expression in .utf tag"));
    }
    let bytes = expr.as_bytes();
    let mut pos = 0usize;
    let mut out = Vec::new();
    encode_expr_bp(bytes, &mut pos, &mut out, 0)?;
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    if pos != bytes.len() {
        return Err(BytecodeError::new(format!(
            "Trailing tokens in expression {expr:?}: {:?}",
            &expr[pos..]
        )));
    }
    Ok(out)
}

fn var_bank_code(name: &str) -> Option<u8> {
    match name {
        "intA" => Some(0x00),
        "intB" => Some(0x01),
        "intC" => Some(0x02),
        "intD" => Some(0x03),
        "intE" => Some(0x04),
        "intF" => Some(0x05),
        "intG" => Some(0x06),
        "strK" => Some(0x0A),
        "intL" => Some(0x0B),
        "strM" => Some(0x0C),
        "strS" => Some(0x12),
        "intZ" => Some(0x19),
        "intAb" => Some(0x1A),
        "intBb" => Some(0x1B),
        "intCb" => Some(0x1C),
        "intDb" => Some(0x1D),
        "intEb" => Some(0x1E),
        "intFb" => Some(0x1F),
        "intGb" => Some(0x20),
        "intZb" => Some(0x33),
        "intA2b" => Some(0x34),
        "intB2b" => Some(0x35),
        "intC2b" => Some(0x36),
        "intD2b" => Some(0x37),
        "intE2b" => Some(0x38),
        "intF2b" => Some(0x39),
        "intG2b" => Some(0x3A),
        "intZ2b" => Some(0x4D),
        _ => None,
    }
}

fn encode_expr_bp(
    bytes: &[u8],
    pos: &mut usize,
    out: &mut Vec<u8>,
    min_prec: u8,
) -> Result<(), BytecodeError> {
    while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
    if *pos >= bytes.len() {
        return Err(BytecodeError::new("Unexpected end of expression"));
    }

    match bytes[*pos] {
        b'(' => {
            *pos += 1;
            out.push(b'(');
            encode_expr_bp(bytes, pos, out, 0)?;
            while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
                *pos += 1;
            }
            if bytes.get(*pos) != Some(&b')') {
                return Err(BytecodeError::new("Unclosed '(' in expression"));
            }
            *pos += 1;
            out.push(b')');
        }
        b'-' if bytes.get(*pos + 1).is_some_and(|c| c.is_ascii_digit()) => {
            *pos += 1;
            let start = *pos;
            while *pos < bytes.len() && bytes[*pos].is_ascii_digit() {
                *pos += 1;
            }
            let num: i32 = std::str::from_utf8(&bytes[start..*pos])
                .unwrap()
                .parse::<i32>()
                .map_err(|e| BytecodeError::new(format!("Invalid negative int literal: {e}")))?
                .wrapping_neg();
            out.push(b'$');
            out.push(0xFF);
            out.extend_from_slice(&num.to_le_bytes());
        }
        b'0'..=b'9' => {
            let start = *pos;
            while *pos < bytes.len() && bytes[*pos].is_ascii_digit() {
                *pos += 1;
            }
            let num: i32 = std::str::from_utf8(&bytes[start..*pos])
                .unwrap()
                .parse()
                .map_err(|e| BytecodeError::new(format!("Invalid int literal: {e}")))?;
            out.push(b'$');
            out.push(0xFF);
            out.extend_from_slice(&num.to_le_bytes());
        }
        b'a'..=b'z' | b'A'..=b'Z' => {
            let start = *pos;
            while *pos < bytes.len() && bytes[*pos].is_ascii_alphanumeric() {
                *pos += 1;
            }
            let ident = std::str::from_utf8(&bytes[start..*pos]).unwrap();
            if ident == "store" {
                out.push(b'$');
                out.push(0xC8);
            } else if let Some(bank) = var_bank_code(ident) {
                while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
                    *pos += 1;
                }
                if bytes.get(*pos) != Some(&b'[') {
                    return Err(BytecodeError::new(format!(
                        "Expected '[' after variable bank {ident}"
                    )));
                }
                *pos += 1;
                out.push(b'$');
                out.push(bank);
                out.push(b'[');
                encode_expr_bp(bytes, pos, out, 0)?;
                while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
                    *pos += 1;
                }
                if bytes.get(*pos) != Some(&b']') {
                    return Err(BytecodeError::new(format!(
                        "Unclosed ']' for variable {ident}"
                    )));
                }
                *pos += 1;
                out.push(b']');
            } else {
                return Err(BytecodeError::new(format!(
                    "Unknown identifier in expression: {ident:?}"
                )));
            }
        }
        other => {
            return Err(BytecodeError::new(format!(
                "Unexpected token '{}' in expression",
                other as char
            )));
        }
    }

    loop {
        while *pos < bytes.len() && bytes[*pos].is_ascii_whitespace() {
            *pos += 1;
        }
        if *pos >= bytes.len() {
            break;
        }

        let (op_code, op_len, prec) = match (bytes[*pos], bytes.get(*pos + 1).copied()) {
            (b'|', Some(b'|')) => (0x3D, 2, 1),
            (b'&', Some(b'&')) => (0x3C, 2, 2),
            (b'=', Some(b'=')) => (0x28, 2, 3),
            (b'!', Some(b'=')) => (0x29, 2, 3),
            (b'<', Some(b'=')) => (0x2A, 2, 3),
            (b'<', Some(b'<')) => (0x08, 2, 5),
            (b'<', _) => (0x2B, 1, 3),
            (b'>', Some(b'=')) => (0x2C, 2, 3),
            (b'>', Some(b'>')) => (0x09, 2, 5),
            (b'>', _) => (0x2D, 1, 3),
            (b'+', _) => (0x00, 1, 4),
            (b'-', _) => (0x01, 1, 4),
            (b'*', _) => (0x02, 1, 5),
            (b'/', _) => (0x03, 1, 5),
            (b'%', _) => (0x04, 1, 5),
            (b'&', _) => (0x05, 1, 5),
            (b'|', _) => (0x06, 1, 5),
            (b'^', _) => (0x07, 1, 5),
            _ => break,
        };

        if prec <= min_prec {
            break;
        }
        *pos += op_len;
        out.push(0x5C);
        out.push(op_code);
        encode_expr_bp(bytes, pos, out, prec)?;
    }

    Ok(())
}

fn emit_opcode_bytes(
    out: &mut Vec<u8>,
    op_type: u8,
    op_module: u8,
    func_num: u16,
    argc: u16,
    overload: u8,
    args: &[&str],
) -> Result<(), BytecodeError> {
    out.push(b'#');
    out.push(op_type);
    out.push(op_module);
    out.extend_from_slice(&func_num.to_le_bytes());
    out.extend_from_slice(&argc.to_le_bytes());
    out.push(overload);

    if !args.is_empty() {
        out.push(b'(');
        for arg in args {
            out.extend_from_slice(&encode_expr(arg)?);
        }
        out.push(b')');
    }
    Ok(())
}

fn parse_name_marker(inside: &str) -> Result<(Vec<u8>, Option<u8>), BytecodeError> {
    let mut parts = inside.split(',');
    let letters_raw = parts.next().unwrap_or("").trim();
    if letters_raw.is_empty() || !letters_raw.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(BytecodeError::new(format!(
            "Invalid name marker letters: {inside:?}"
        )));
    }
    let idx = if let Some(idx_raw) = parts.next() {
        let d = idx_raw.trim().parse::<u8>().map_err(|_| {
            BytecodeError::new(format!("Invalid name marker index: {inside:?}"))
        })?;
        if d > 9 {
            return Err(BytecodeError::new(format!(
                "Name marker index out of 0..=9: {inside:?}"
            )));
        }
        Some(d)
    } else {
        None
    };
    Ok((letters_raw.as_bytes().to_vec(), idx))
}

fn emit_name_marker(out: &mut Vec<u8>, is_global: bool, letters: &[u8], idx: Option<u8>) {
    out.push(0x81);
    out.push(if is_global { 0x96 } else { 0x93 });
    for &b in letters {
        out.push(0x82);
        out.push(0x60 + (b - b'A'));
    }
    if let Some(d) = idx {
        out.push(0x82);
        out.push(0x4F + d);
    }
}

/// Encodes a single `<NNNN>` `.utf` line into RealLive `10002` bytecode bytes matching its `ResourceSlotKind`.
pub fn encode_utf_slot(
    text: &str,
    kind: ResourceSlotKind,
    mapper: &ThaiPuaMapper,
    wrap_ctx: Option<&WordWrapContext>,
) -> Result<Vec<u8>, BytecodeError> {
    let prepared = match (kind, wrap_ctx) {
        (ResourceSlotKind::TextoutSpan, Some(ctx)) => ctx.wrap_thai_for_display(text, mapper),
        _ => text.to_string(),
    };

    if prepared.is_empty() {
        return Ok(Vec::from(b"\"\"".as_slice()));
    }

    let chars: Vec<char> = prepared.chars().collect();
    let mut out = Vec::with_capacity(prepared.len() * 2 + 8);
    let mut in_quot = false;
    let mut i = 0usize;

    let mut plain_start = 0usize;
    let flush_plain = |out: &mut Vec<u8>, in_quot: &mut bool, s_idx: usize, e_idx: usize| {
        if e_idx > s_idx {
            let sub: String = chars[s_idx..e_idx].iter().collect();
            let encoded = encode_text_chunk(&sub, mapper);
            push_quoted_or_unquoted_run(
                out,
                &encoded,
                in_quot,
                matches!(kind, ResourceSlotKind::SelectItem | ResourceSlotKind::InlineArg),
            );
        }
    };

    while i < chars.len() {
        let ch = chars[i];

        if ch == '\\' && i + 1 < chars.len() {
            let next = chars[i + 1];

            // Escaped literal characters inside text (including leading escaped spaces `\ `)
            if matches!(next, '\\' | '"' | '\'' | '<' | '/' | ' ' | '\t') {
                flush_plain(&mut out, &mut in_quot, plain_start, i);
                if next == '"' {
                    if !in_quot {
                        out.push(b'"');
                        in_quot = true;
                    }
                    out.extend_from_slice(b"\\\"");
                } else {
                    if !in_quot {
                        out.push(b'"');
                        in_quot = true;
                    }
                    let mut tmp = [0u8; 4];
                    out.extend_from_slice(next.encode_utf8(&mut tmp).as_bytes());
                }
                i += 2;
                plain_start = i;
                continue;
            }

            // Speaker block opener \{ ... }
            if next == '{' {
                flush_plain(&mut out, &mut in_quot, plain_start, i);
                set_quotes(&mut out, &mut in_quot, false);
                out.extend_from_slice(&[0x81, 0x79]); // 【

                // Scan speaker contents until matching outer '}'
                i += 2;
                let mut spk_plain_start = i;
                while i < chars.len() && chars[i] != '}' {
                    if chars[i] == '\\'
                        && i + 2 < chars.len()
                        && matches!(chars[i + 1], 'm' | 'l')
                        && chars[i + 2] == '{'
                    {
                        if i > spk_plain_start {
                            let s: String = chars[spk_plain_start..i].iter().collect();
                            out.extend_from_slice(&encode_text_chunk(&s, mapper));
                        }
                        if let Some(close) = chars[i + 3..].iter().position(|&c| c == '}') {
                            let inside: String = chars[i + 3..i + 3 + close].iter().collect();
                            let (letters, idx) = parse_name_marker(&inside)?;
                            emit_name_marker(&mut out, chars[i + 1] == 'm', &letters, idx);
                            i = i + 3 + close + 1;
                            spk_plain_start = i;
                            continue;
                        }
                    }
                    i += 1;
                }
                if i > spk_plain_start {
                    let s: String = chars[spk_plain_start..i].iter().collect();
                    out.extend_from_slice(&encode_text_chunk(&s, mapper));
                }
                out.extend_from_slice(&[0x81, 0x7A]); // 】
                if i < chars.len() && chars[i] == '}' {
                    i += 1;
                }
                plain_start = i;
                continue;
            }

            // Name marker \m{...} / \l{...} outside \{...}
            if matches!(next, 'm' | 'l') && chars.get(i + 2) == Some(&'{') {
                if let Some(close) = chars[i + 3..].iter().position(|&c| c == '}') {
                    flush_plain(&mut out, &mut in_quot, plain_start, i);
                    set_quotes(&mut out, &mut in_quot, false);
                    let inside: String = chars[i + 3..i + 3 + close].iter().collect();
                    let (letters, idx) = parse_name_marker(&inside)?;
                    emit_name_marker(&mut out, next == 'm', &letters, idx);
                    i = i + 3 + close + 1;
                    plain_start = i;
                    continue;
                }
            }

            // Dynamic print marker \s{expr} / \i{expr} -> ###PRINT(expr)
            if matches!(next, 's' | 'i') && chars.get(i + 2) == Some(&'{') {
                if let Some(close) = chars[i + 3..].iter().position(|&c| c == '}') {
                    flush_plain(&mut out, &mut in_quot, plain_start, i);
                    set_quotes(&mut out, &mut in_quot, false);
                    let inside: String = chars[i + 3..i + 3 + close].iter().collect();
                    out.extend_from_slice(b"###PRINT(");
                    out.extend_from_slice(&encode_expr(&inside)?);
                    out.push(b')');
                    i = i + 3 + close + 1;
                    plain_start = i;
                    continue;
                }
            }

            // Ccode / line / screen tags inside TextoutSpan
            if next.is_ascii_alphabetic() {
                let mut end_ident = i + 1;
                while end_ident < chars.len() && chars[end_ident].is_ascii_alphabetic() {
                    end_ident += 1;
                }
                let ident: String = chars[i + 1..end_ident].iter().collect();
                let (arg_str, after_tag) = if chars.get(end_ident) == Some(&'{') {
                    if let Some(close) = chars[end_ident + 1..].iter().position(|&c| c == '}') {
                        let s: String = chars[end_ident + 1..end_ident + 1 + close].iter().collect();
                        (Some(s), end_ident + 1 + close + 1)
                    } else {
                        (None, end_ident)
                    }
                } else {
                    (None, end_ident)
                };

                let handled = match ident.as_str() {
                    "r" => {
                        flush_plain(&mut out, &mut in_quot, plain_start, i);
                        set_quotes(&mut out, &mut in_quot, false);
                        emit_opcode_bytes(&mut out, 0, 3, 3, 0, 0, &[])?;
                        true
                    }
                    "n" => {
                        flush_plain(&mut out, &mut in_quot, plain_start, i);
                        set_quotes(&mut out, &mut in_quot, false);
                        emit_opcode_bytes(&mut out, 0, 3, 201, 0, 0, &[])?;
                        true
                    }
                    "p" => {
                        flush_plain(&mut out, &mut in_quot, plain_start, i);
                        set_quotes(&mut out, &mut in_quot, false);
                        emit_opcode_bytes(&mut out, 0, 3, 205, 0, 0, &[])?;
                        true
                    }
                    "size" => {
                        flush_plain(&mut out, &mut in_quot, plain_start, i);
                        set_quotes(&mut out, &mut in_quot, false);
                        let trimmed = arg_str.as_deref().unwrap_or("").trim();
                        if trimmed.is_empty() {
                            emit_opcode_bytes(&mut out, 0, 3, 101, 0, 1, &[])?;
                        } else {
                            emit_opcode_bytes(&mut out, 0, 3, 101, 1, 0, &[trimmed])?;
                        }
                        true
                    }
                    "shake" => {
                        flush_plain(&mut out, &mut in_quot, plain_start, i);
                        set_quotes(&mut out, &mut in_quot, false);
                        let arg = arg_str.as_deref().unwrap_or("1").trim();
                        emit_opcode_bytes(&mut out, 1, 33, 32, 1, 0, &[arg])?;
                        true
                    }
                    "wait" => {
                        flush_plain(&mut out, &mut in_quot, plain_start, i);
                        set_quotes(&mut out, &mut in_quot, false);
                        let arg = arg_str.as_deref().unwrap_or("0").trim();
                        emit_opcode_bytes(&mut out, 1, 4, 100, 1, 0, &[arg])?;
                        true
                    }
                    "c" => {
                        flush_plain(&mut out, &mut in_quot, plain_start, i);
                        set_quotes(&mut out, &mut in_quot, false);
                        let trimmed = arg_str.as_deref().unwrap_or("").trim();
                        if trimmed.is_empty() {
                            emit_opcode_bytes(&mut out, 0, 3, 105, 0, 2, &[])?;
                        } else {
                            let parts: Vec<&str> =
                                trimmed.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
                            match parts.len() {
                                1 => emit_opcode_bytes(&mut out, 0, 3, 105, 1, 1, &[parts[0]])?,
                                2 => emit_opcode_bytes(
                                    &mut out,
                                    0,
                                    3,
                                    105,
                                    2,
                                    0,
                                    &[parts[0], parts[1]],
                                )?,
                                _ => {
                                    return Err(BytecodeError::new(format!(
                                        "Invalid \\c{{...}} argument count: {trimmed:?}"
                                    )));
                                }
                            }
                        }
                        true
                    }
                    _ => false,
                };

                if handled {
                    i = after_tag;
                    plain_start = i;
                    continue;
                }
            }
        }

        i += 1;
    }

    flush_plain(&mut out, &mut in_quot, plain_start, chars.len());
    set_quotes(&mut out, &mut in_quot, false);

    if out.is_empty() {
        out.extend_from_slice(b"\"\"");
    }

    Ok(out)
}
