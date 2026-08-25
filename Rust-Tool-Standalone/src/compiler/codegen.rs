//! RealLive Bytecode Code Generator & Jump Resolver.
//!
//! Emits 8-byte instruction opcodes, variable dereferences, 0x5C operator sequences,
//! in-stream Kidoku checkpoints, selection menu blocks, and resolves label jump pointers.

use std::collections::HashMap;
use crate::compiler::ast::*;
use crate::compiler::gaiji_encoder::{encode_dialogue_line, encode_text};
use crate::compiler::header::{
    build_dramatis_table, build_kidoku_table, build_seen_end_trailer, RealLiveHeader, HEADER_SIZE,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError {
    UndefinedLabel(String, u32),
    InvalidEntryPoint(u32),
    BufferOverflow(String),
}

impl std::fmt::Display for CodegenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UndefinedLabel(label, line) => {
                write!(f, "Undefined jump target label '@{label}' at line {line}")
            }
            Self::InvalidEntryPoint(ep) => write!(f, "Invalid entrypoint index {ep} (must be 0..99)"),
            Self::BufferOverflow(msg) => write!(f, "Bytecode buffer overflow: {msg}"),
        }
    }
}

impl std::error::Error for CodegenError {}

/// Helper to emit integer literal: `$ \xFF <val: i32 LE>` (6 bytes).
pub fn emit_int_literal(val: i32) -> [u8; 6] {
    let mut out = [0u8; 6];
    out[0] = b'$'; // 0x24
    out[1] = 0xFF;
    out[2..6].copy_from_slice(&val.to_le_bytes());
    out
}

/// Helper to emit variable dereference: `$ <bank> [ <index_expr> ]`.
pub fn emit_var_deref(bank: u8, index: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(10);
    out.push(b'$'); // 0x24
    out.push(bank);
    out.push(b'['); // 0x5B
    out.extend_from_slice(&emit_int_literal(index));
    out.push(b']'); // 0x5D
    out
}

/// Helper to emit operator byte sequence: `\` (0x5C) + op_code.
pub fn emit_operator(op: u8) -> [u8; 2] {
    [0x5C, op]
}

/// Code generator context.
pub struct CodeGenerator {
    bytecode: Vec<u8>,
    kidoku_table: Vec<i32>,
    entry_points: [i32; 100],
    labels: HashMap<String, u32>,
    jump_fixups: Vec<(usize, String, u32)>, // (bytecode_offset_idx, label_name, line_no)
}

impl CodeGenerator {
    pub fn new() -> Self {
        Self {
            bytecode: Vec::new(),
            kidoku_table: Vec::new(),
            entry_points: [0i32; 100],
            labels: HashMap::new(),
            jump_fixups: Vec::new(),
        }
    }

    /// Compiles a Scenario AST into a complete, ready-to-run RealLive V2 bytecode binary.
    pub fn generate(mut self, scenario: &Scenario) -> Result<Vec<u8>, CodegenError> {
        // Pre-scan for labels in scenario statements
        for stmt in &scenario.statements {
            match stmt {
                Stmt::Entrypoint { name, .. } => {
                    if let Some(lbl) = name {
                        self.labels.insert(lbl.clone(), 0);
                    }
                }
                _ => {}
            }
        }

        // Ensure entrypoint 0 default offset is initialized
        self.entry_points[0] = 0;

        // Main bytecode generation loop
        for stmt in &scenario.statements {
            self.compile_statement(stmt)?;
        }

        // Emit 46-byte SeenEnd scenario trailer
        let trailer = build_seen_end_trailer();
        self.bytecode.extend_from_slice(&trailer);

        // Resolve all jump fixup targets
        for (fixup_idx, label_name, line_no) in self.jump_fixups {
            if let Some(&target_offset) = self.labels.get(&label_name) {
                let target_i32 = target_offset as i32;
                self.bytecode[fixup_idx..fixup_idx + 4]
                    .copy_from_slice(&target_i32.to_le_bytes());
            } else {
                return Err(CodegenError::UndefinedLabel(label_name, line_no));
            }
        }

        // Build metadata tables
        let kidoku_bytes_raw = build_kidoku_table(&self.kidoku_table);
        let dramatis_bytes_raw = build_dramatis_table(&scenario.characters);

        let kidoku_offset = HEADER_SIZE as u32;
        let kidoku_count = self.kidoku_table.len() as u32;
        let kidoku_bytes = kidoku_bytes_raw.len() as u32;

        let dramatis_offset = kidoku_offset + kidoku_bytes;
        let dramatis_count = scenario.characters.len() as u32;
        let dramatis_bytes = dramatis_bytes_raw.len() as u32;

        let bytecode_offset = dramatis_offset + dramatis_bytes;
        let total_uncompressed = bytecode_offset + self.bytecode.len() as u32;

        // Build 464-byte Header
        let mut header = RealLiveHeader::new();
        header.kidoku_offset = kidoku_offset;
        header.kidoku_count = kidoku_count;
        header.kidoku_bytes = kidoku_bytes;
        header.dramatis_offset = dramatis_offset;
        header.dramatis_count = dramatis_count;
        header.dramatis_bytes = dramatis_bytes;
        header.bytecode_offset = bytecode_offset;
        header.uncompressed_size = total_uncompressed;
        header.compressed_size = total_uncompressed;
        header.val_0x2c = scenario.val_0x2c;
        header.val_0x30 = scenario.val_0x30;
        header.entry_points = self.entry_points;

        let mut output = Vec::with_capacity(total_uncompressed as usize);
        output.extend_from_slice(&header.to_bytes());
        output.extend_from_slice(&kidoku_bytes_raw);
        output.extend_from_slice(&dramatis_bytes_raw);
        output.extend_from_slice(&self.bytecode);

        Ok(output)
    }

    fn compile_statement(&mut self, stmt: &Stmt) -> Result<(), CodegenError> {
        let current_offset = self.bytecode.len() as u32;

        match stmt {
            Stmt::Dialogue {
                tag,
                line_no,
                speaker,
                text,
            } => {
                // Extract line number from tag (e.g. `<0004>` -> 4) or fallback to line_no
                let dialogue_line_num = if let Some(num_str) = tag.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
                    num_str.parse::<i32>().unwrap_or(*line_no as i32)
                } else {
                    *line_no as i32
                };

                // Record Kidoku entry
                let kidoku_idx = self.kidoku_table.len() as u16;
                self.kidoku_table.push(dialogue_line_num);

                // In-stream Kidoku checkpoint `@` (0x40) + kidoku_idx (u16 LE)
                self.bytecode.push(b'@');
                self.bytecode.extend_from_slice(&kidoku_idx.to_le_bytes());

                // Emit dialogue text (speaker + body + 0x00 terminator)
                let text_bytes = encode_dialogue_line(speaker.as_deref(), text);
                self.bytecode.extend_from_slice(&text_bytes);
            }
            Stmt::Label { name, .. } => {
                self.labels.insert(name.clone(), current_offset);
            }
            Stmt::Entrypoint { index, name, .. } => {
                let ep_idx = *index as usize;
                if ep_idx >= 100 {
                    return Err(CodegenError::InvalidEntryPoint(*index));
                }

                self.entry_points[ep_idx] = current_offset as i32;
                if let Some(lbl) = name {
                    self.labels.insert(lbl.clone(), current_offset);
                }

                // In-stream entrypoint Kidoku marker: `!` (0x21) + kidoku_idx (u16 LE)
                let kidoku_idx = self.kidoku_table.len() as u16;
                self.kidoku_table.push(1_000_000 + *index as i32);
                self.bytecode.push(b'!');
                self.bytecode.extend_from_slice(&kidoku_idx.to_le_bytes());
            }
            Stmt::Goto { target, line_no } => {
                let op = OpcodeHeader::new(0, MOD_JMP, 0, 0, 0);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.emit_jump_target_fixup(target, *line_no);
            }
            Stmt::GotoIf {
                condition,
                target,
                line_no,
            } => {
                let op = OpcodeHeader::new(0, MOD_JMP, 1, 0, 0);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.bytecode.push(b'(');
                self.compile_expr(condition)?;
                self.bytecode.push(b')');
                self.emit_jump_target_fixup(target, *line_no);
            }
            Stmt::GotoUnless {
                condition,
                target,
                line_no,
            } => {
                let op = OpcodeHeader::new(0, MOD_JMP, 2, 0, 0);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.bytecode.push(b'(');
                self.compile_expr(condition)?;
                self.bytecode.push(b')');
                self.emit_jump_target_fixup(target, *line_no);
            }
            Stmt::Gosub { target, line_no } => {
                let op = OpcodeHeader::new(0, MOD_JMP, 5, 0, 0);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.emit_jump_target_fixup(target, *line_no);
            }
            Stmt::GosubIf {
                condition,
                target,
                line_no,
            } => {
                let op = OpcodeHeader::new(0, MOD_JMP, 6, 0, 0);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.bytecode.push(b'(');
                self.compile_expr(condition)?;
                self.bytecode.push(b')');
                self.emit_jump_target_fixup(target, *line_no);
            }
            Stmt::GosubUnless {
                condition,
                target,
                line_no,
            } => {
                let op = OpcodeHeader::new(0, MOD_JMP, 7, 0, 0);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.bytecode.push(b'(');
                self.compile_expr(condition)?;
                self.bytecode.push(b')');
                self.emit_jump_target_fixup(target, *line_no);
            }
            Stmt::Ret { .. } => {
                let op = OpcodeHeader::new(0, MOD_JMP, 10, 0, 0);
                self.bytecode.extend_from_slice(&op.to_bytes());
            }
            Stmt::Jump {
                scenario,
                entrypoint,
                ..
            } => {
                let argc = if entrypoint.is_some() { 2 } else { 1 };
                let op = OpcodeHeader::new(0, MOD_JMP, 11, argc, 1);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.bytecode.push(b'(');
                self.compile_expr(scenario)?;
                if let Some(ep) = entrypoint {
                    self.bytecode.push(b',');
                    self.compile_expr(ep)?;
                }
                self.bytecode.push(b')');
            }
            Stmt::Farcall {
                scenario,
                entrypoint,
                ..
            } => {
                let argc = if entrypoint.is_some() { 2 } else { 1 };
                let op = OpcodeHeader::new(0, MOD_JMP, 12, argc, 1);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.bytecode.push(b'(');
                self.compile_expr(scenario)?;
                if let Some(ep) = entrypoint {
                    self.bytecode.push(b',');
                    self.compile_expr(ep)?;
                }
                self.bytecode.push(b')');
            }
            Stmt::CallDLL { slot, args, .. } => {
                let argc = (args.len() + 1) as u16;
                let op = OpcodeHeader::new(2, MOD_JMP, 12, argc, 5);
                self.bytecode.extend_from_slice(&op.to_bytes());
                self.bytecode.push(b'(');
                self.compile_expr(slot)?;
                for arg in args {
                    self.bytecode.push(b',');
                    self.compile_expr(arg)?;
                }
                self.bytecode.push(b')');
            }
            Stmt::OpcodeCall { opcode, args, .. } => {
                self.bytecode.extend_from_slice(&opcode.to_bytes());
                if !args.is_empty() {
                    self.bytecode.push(b'(');
                    for (i, arg) in args.iter().enumerate() {
                        if i > 0 {
                            self.bytecode.push(b',');
                        }
                        self.compile_expr(arg)?;
                    }
                    self.bytecode.push(b')');
                }
            }
            Stmt::ExprStmt { expr, .. } => {
                self.compile_expr(expr)?;
            }
            Stmt::Select {
                opcode,
                window,
                choices,
                ..
            } => {
                self.bytecode.extend_from_slice(&opcode.to_bytes());
                if let Some(win) = window {
                    self.bytecode.push(b'(');
                    self.compile_expr(win)?;
                    self.bytecode.push(b')');
                }
                self.bytecode.push(b'{');
                for choice in choices {
                    self.bytecode.push(b'"');
                    let encoded_choice = encode_text(&choice.text);
                    self.bytecode.extend_from_slice(&encoded_choice);
                    self.bytecode.push(b'"');

                    // Line reference
                    self.bytecode.push(0x0A);
                    self.bytecode.extend_from_slice(&(choice.line_no as u16).to_le_bytes());
                }
                self.bytecode.push(b'}');
            }
            Stmt::Halt { .. } => {
                self.bytecode.push(0x00);
            }
            Stmt::RawBytes(bytes) => {
                self.bytecode.extend_from_slice(bytes);
            }
            Stmt::Directive(_) => {}
        }

        Ok(())
    }

    fn emit_jump_target_fixup(&mut self, target: &str, line_no: u32) {
        let fixup_pos = self.bytecode.len();
        self.bytecode.extend_from_slice(&[0u8; 4]); // 4-byte LE placeholder
        self.jump_fixups.push((fixup_pos, target.to_string(), line_no));
    }

    fn compile_expr(&mut self, expr: &Expr) -> Result<(), CodegenError> {
        match expr {
            Expr::IntLiteral(val) => {
                self.bytecode.extend_from_slice(&emit_int_literal(*val));
            }
            Expr::StringLiteral(s) => {
                self.bytecode.push(b'"');
                self.bytecode.extend_from_slice(&encode_text(s));
                self.bytecode.push(b'"');
            }
            Expr::VarDeref { bank, index } => {
                self.bytecode.push(b'$');
                self.bytecode.push(*bank);
                self.bytecode.push(b'[');
                self.compile_expr(index)?;
                self.bytecode.push(b']');
            }
            Expr::StoreRegister => {
                self.bytecode.push(b'$');
                self.bytecode.push(0xC8);
            }
            Expr::Binary { op, left, right } => {
                self.compile_expr(left)?;
                self.bytecode.extend_from_slice(&emit_operator(op.code()));
                self.compile_expr(right)?;
            }
            Expr::Unary { op, expr } => match op {
                UnaryOp::Not => {
                    self.bytecode.push(b'!');
                    self.compile_expr(expr)?;
                }
                UnaryOp::BitNot => {
                    self.bytecode.push(b'~');
                    self.compile_expr(expr)?;
                }
                UnaryOp::Neg => {
                    self.bytecode.push(b'-');
                    self.compile_expr(expr)?;
                }
            },
            Expr::Paren(inner) => {
                self.bytecode.push(b'(');
                self.compile_expr(inner)?;
                self.bytecode.push(b')');
            }
            Expr::Call { opcode, args } => {
                self.bytecode.extend_from_slice(&opcode.to_bytes());
                self.bytecode.push(b'(');
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        self.bytecode.push(b',');
                    }
                    self.compile_expr(arg)?;
                }
                self.bytecode.push(b')');
            }
            Expr::Omitted => {}
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_codegen_minimal_scenario() {
        let mut scenario = Scenario::new(414);
        scenario.statements.push(Stmt::Dialogue {
            tag: "<0000>".to_string(),
            line_no: 1,
            speaker: Some("Nagisa".to_string()),
            text: "สวัสดีครับ".to_string(),
        });

        let codegen = CodeGenerator::new();
        let binary = codegen.generate(&scenario).expect("Generate binary");

        assert!(binary.len() > HEADER_SIZE);
        assert_eq!(&binary[0..4], &[0xD0, 0x01, 0x00, 0x00]);
        let parsed_header = RealLiveHeader::parse(&binary).expect("Parse output header");
        assert_eq!(parsed_header.kidoku_count, 1);
        assert_eq!(parsed_header.compiler_version, 10002);
    }
}
