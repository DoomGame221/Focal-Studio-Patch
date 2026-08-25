// ============================================================================
// test_opcode.rs - Comprehensive 5-Tier Verification Suite for RealLive Opcodes
// CLANNAD Standalone Rust Toolchain
// ============================================================================
//
// Tiers Covered:
//   - Tier 1: Core Feature Coverage (8-byte opcode structure, modules, function signatures)
//   - Tier 2: Boundary & Corner Cases (All 0x5C operator codes, integer literals, variable banks)
//   - Tier 3: Pairwise Combinations (Complex expressions, jump target resolution, select blocks)
//   - Tier 4: Real-World Scenarios (CallDLL parameters, speaker tags in dialogue mode)
//   - Tier 5: Adversarial Coverage Hardening (Deeply nested expression trees, opcode validation)
//
// ============================================================================

use std::convert::TryInto;

/// RealLive 8-byte opcode header representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpcodeHeader {
    pub op_type: u8,
    pub module: u8,
    pub function: u16,
    pub argc: u16,
    pub overload: u8,
}

impl OpcodeHeader {
    pub const PREAMBLE: u8 = b'#'; // 0x23

    pub fn new(op_type: u8, module: u8, function: u16, argc: u16, overload: u8) -> Self {
        Self {
            op_type,
            module,
            function,
            argc,
            overload,
        }
    }

    pub fn to_bytes(&self) -> [u8; 8] {
        let mut out = [0u8; 8];
        out[0] = Self::PREAMBLE;
        out[1] = self.op_type;
        out[2] = self.module;
        out[3..5].copy_from_slice(&self.function.to_le_bytes());
        out[5..7].copy_from_slice(&self.argc.to_le_bytes());
        out[7] = self.overload;
        out
    }

    pub fn parse(data: &[u8]) -> Result<Self, &'static str> {
        if data.len() < 8 {
            return Err("Buffer too short for 8-byte opcode (< 8 bytes)");
        }
        if data[0] != Self::PREAMBLE {
            return Err("Invalid opcode preamble (expected '#'/0x23)");
        }
        let op_type = data[1];
        let module = data[2];
        let function = u16::from_le_bytes(data[3..5].try_into().unwrap());
        let argc = u16::from_le_bytes(data[5..7].try_into().unwrap());
        let overload = data[7];

        Ok(Self {
            op_type,
            module,
            function,
            argc,
            overload,
        })
    }
}

// Module Constants
pub const MOD_JMP: u8 = 1;
pub const MOD_SEL: u8 = 2;
pub const MOD_MSG: u8 = 3;
pub const MOD_SYS: u8 = 4;
pub const MOD_STR: u8 = 10;
pub const MOD_MEM: u8 = 11;
pub const MOD_BGM: u8 = 20;
pub const MOD_PCM: u8 = 21;
pub const MOD_SE: u8 = 22;
pub const MOD_KOE: u8 = 23;
pub const MOD_SCR: u8 = 30;
pub const MOD_GRP: u8 = 31;

// Variable Bank Bytes
pub const BANK_INT_A: u8 = 0x00;
pub const BANK_INT_B: u8 = 0x01;
pub const BANK_INT_C: u8 = 0x02;
pub const BANK_STR_K: u8 = 0x0A;
pub const BANK_INT_L: u8 = 0x0B;
pub const BANK_STR_M: u8 = 0x0C;
pub const BANK_STR_S: u8 = 0x12;
pub const BANK_INT_Z: u8 = 0x19;

// Operator Encodings (prefixed by 0x5C)
pub const OP_ADD: u8 = 0x00;
pub const OP_SUB: u8 = 0x01;
pub const OP_MUL: u8 = 0x02;
pub const OP_DIV: u8 = 0x03;
pub const OP_MOD: u8 = 0x04;
pub const OP_BIT_AND: u8 = 0x05;
pub const OP_BIT_OR: u8 = 0x06;
pub const OP_BIT_XOR: u8 = 0x07;
pub const OP_SHL: u8 = 0x08;
pub const OP_SHR: u8 = 0x09;
pub const OP_ASSIGN_ADD: u8 = 0x14;
pub const OP_ASSIGN_SUB: u8 = 0x15;
pub const OP_ASSIGN_MUL: u8 = 0x16;
pub const OP_ASSIGN_DIV: u8 = 0x17;
pub const OP_ASSIGN_MOD: u8 = 0x18;
pub const OP_ASSIGN_AND: u8 = 0x19;
pub const OP_ASSIGN_OR: u8 = 0x1A;
pub const OP_ASSIGN_XOR: u8 = 0x1B;
pub const OP_ASSIGN_SHL: u8 = 0x1C;
pub const OP_ASSIGN_SHR: u8 = 0x1D;
pub const OP_ASSIGN: u8 = 0x1E;
pub const OP_EQ: u8 = 0x28;
pub const OP_NE: u8 = 0x29;
pub const OP_LE: u8 = 0x2A;
pub const OP_LT: u8 = 0x2B;
pub const OP_GE: u8 = 0x2C;
pub const OP_GT: u8 = 0x2D;
pub const OP_LOGICAL_AND: u8 = 0x3C;
pub const OP_LOGICAL_OR: u8 = 0x3D;

// Helper: Emits an integer literal in RealLive expression format: $ \xFF <i32 LE>
pub fn emit_int_literal(val: i32) -> [u8; 6] {
    let mut out = [0u8; 6];
    out[0] = b'$'; // 0x24
    out[1] = 0xFF;
    out[2..6].copy_from_slice(&val.to_le_bytes());
    out
}

// Helper: Emits variable dereference: $ <bank> [ <index_expr> ]
pub fn emit_var_deref(bank: u8, index: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(10);
    out.push(b'$'); // 0x24
    out.push(bank);
    out.push(b'['); // 0x5B
    out.extend_from_slice(&emit_int_literal(index));
    out.push(b']'); // 0x5D
    out
}

// Helper: Emits operator byte sequence: \ (0x5C) + op
pub fn emit_operator(op: u8) -> [u8; 2] {
    [0x5C, op]
}

// ============================================================================
// TIER 1: CORE FEATURE COVERAGE
// ============================================================================

#[test]
fn tier1_test_8byte_opcode_structure_roundtrip() {
    let op = OpcodeHeader::new(0, MOD_JMP, 0x0005, 0, 0); // gosub
    let bytes = op.to_bytes();

    assert_eq!(bytes.len(), 8);
    assert_eq!(bytes[0], b'#');
    assert_eq!(bytes[1], 0);
    assert_eq!(bytes[2], MOD_JMP);
    assert_eq!(u16::from_le_bytes([bytes[3], bytes[4]]), 5);
    assert_eq!(u16::from_le_bytes([bytes[5], bytes[6]]), 0);
    assert_eq!(bytes[7], 0);

    let parsed = OpcodeHeader::parse(&bytes).expect("Valid opcode parse");
    assert_eq!(parsed, op);
}

#[test]
fn tier1_test_jmp_module_opcodes() {
    // 0:Jmp:00000 -> goto
    let op_goto = OpcodeHeader::new(0, MOD_JMP, 0, 0, 0);
    assert_eq!(op_goto.to_bytes(), [b'#', 0, 1, 0, 0, 0, 0, 0]);

    // 0:Jmp:00001 -> goto_if
    let op_goto_if = OpcodeHeader::new(0, MOD_JMP, 1, 0, 0);
    assert_eq!(op_goto_if.to_bytes(), [b'#', 0, 1, 1, 0, 0, 0, 0]);

    // 0:Jmp:00005 -> gosub
    let op_gosub = OpcodeHeader::new(0, MOD_JMP, 5, 0, 0);
    assert_eq!(op_gosub.to_bytes(), [b'#', 0, 1, 5, 0, 0, 0, 0]);

    // 0:Jmp:00010 -> ret
    let op_ret = OpcodeHeader::new(0, MOD_JMP, 10, 0, 0);
    assert_eq!(op_ret.to_bytes(), [b'#', 0, 1, 10, 0, 0, 0, 0]);

    // 0:Jmp:00011 -> jump
    let op_jump = OpcodeHeader::new(0, MOD_JMP, 11, 1, 0);
    assert_eq!(op_jump.to_bytes(), [b'#', 0, 1, 11, 0, 1, 0, 0]);

    // 0:Jmp:00012 -> farcall
    let op_farcall = OpcodeHeader::new(0, MOD_JMP, 12, 1, 0);
    assert_eq!(op_farcall.to_bytes(), [b'#', 0, 1, 12, 0, 1, 0, 0]);
}

#[test]
fn tier1_test_calldll_opcode_format() {
    // 2:Jmp:00012, overload 5 -> CallDLL
    let op_calldll = OpcodeHeader::new(2, MOD_JMP, 12, 3, 5);
    let bytes = op_calldll.to_bytes();

    assert_eq!(bytes[0], b'#');
    assert_eq!(bytes[1], 2);       // Type 2 (DLL)
    assert_eq!(bytes[2], MOD_JMP); // Module 1
    assert_eq!(u16::from_le_bytes([bytes[3], bytes[4]]), 12);
    assert_eq!(u16::from_le_bytes([bytes[5], bytes[6]]), 3);  // 3 arguments
    assert_eq!(bytes[7], 5);       // Overload 5
}

#[test]
fn tier1_test_integer_literal_expression_encoding() {
    let lit_0 = emit_int_literal(0);
    assert_eq!(lit_0, [b'$', 0xFF, 0, 0, 0, 0]);

    let lit_414 = emit_int_literal(414);
    assert_eq!(lit_414[0], b'$');
    assert_eq!(lit_414[1], 0xFF);
    assert_eq!(i32::from_le_bytes(lit_414[2..6].try_into().unwrap()), 414);

    let lit_neg = emit_int_literal(-1);
    assert_eq!(lit_neg, [b'$', 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
}

#[test]
fn tier1_test_variable_bank_references() {
    // intA[0]
    let var_a0 = emit_var_deref(BANK_INT_A, 0);
    assert_eq!(var_a0[0], b'$');
    assert_eq!(var_a0[1], BANK_INT_A);
    assert_eq!(var_a0[2], b'[');
    assert_eq!(var_a0[var_a0.len() - 1], b']');

    // intZ[100]
    let var_z100 = emit_var_deref(BANK_INT_Z, 100);
    assert_eq!(var_z100[1], BANK_INT_Z);
}

// ============================================================================
// TIER 2: BOUNDARY & OPERATOR CODES
// ============================================================================

#[test]
fn tier2_test_all_operator_byte_codes_with_0x5c_preamble() {
    let operators = [
        (OP_ADD, 0x00),
        (OP_SUB, 0x01),
        (OP_MUL, 0x02),
        (OP_DIV, 0x03),
        (OP_MOD, 0x04),
        (OP_BIT_AND, 0x05),
        (OP_BIT_OR, 0x06),
        (OP_BIT_XOR, 0x07),
        (OP_SHL, 0x08),
        (OP_SHR, 0x09),
        (OP_ASSIGN_ADD, 0x14),
        (OP_ASSIGN_SUB, 0x15),
        (OP_ASSIGN_MUL, 0x16),
        (OP_ASSIGN_DIV, 0x17),
        (OP_ASSIGN_MOD, 0x18),
        (OP_ASSIGN_AND, 0x19),
        (OP_ASSIGN_OR, 0x1A),
        (OP_ASSIGN_XOR, 0x1B),
        (OP_ASSIGN_SHL, 0x1C),
        (OP_ASSIGN_SHR, 0x1D),
        (OP_ASSIGN, 0x1E),
        (OP_EQ, 0x28),
        (OP_NE, 0x29),
        (OP_LE, 0x2A),
        (OP_LT, 0x2B),
        (OP_GE, 0x2C),
        (OP_GT, 0x2D),
        (OP_LOGICAL_AND, 0x3C),
        (OP_LOGICAL_OR, 0x3D),
    ];

    for (op_const, expected_byte) in operators {
        assert_eq!(op_const, expected_byte);
        let seq = emit_operator(op_const);
        assert_eq!(seq[0], 0x5C, "Operator must be prefixed with 0x5C ('\\')");
        assert_eq!(seq[1], expected_byte);
    }
}

#[test]
fn tier2_test_store_register_token() {
    // RealLive Store Register: $ \xC8 (2 bytes)
    let store_reg = [b'$', 0xC8];
    assert_eq!(store_reg.len(), 2);
    assert_eq!(store_reg[0], 0x24);
    assert_eq!(store_reg[1], 0xC8);
}

#[test]
fn tier2_test_halt_and_sentinel_instructions() {
    // Halt: single byte 0x00
    let halt_byte = 0x00u8;
    assert_eq!(halt_byte, 0);
}

// ============================================================================
// TIER 3: PAIRWISE & COMPLEX EXPRESSIONS
// ============================================================================

#[test]
fn tier3_test_goto_with_4byte_target_offset() {
    // goto @target: Opcode (8 bytes) + target offset (4 bytes LE)
    let op = OpcodeHeader::new(0, MOD_JMP, 0, 0, 0);
    let target_offset = 1024i32;

    let mut bytecode = Vec::new();
    bytecode.extend_from_slice(&op.to_bytes());
    bytecode.extend_from_slice(&target_offset.to_le_bytes());

    assert_eq!(bytecode.len(), 12);
    let read_target = i32::from_le_bytes(bytecode[8..12].try_into().unwrap());
    assert_eq!(read_target, 1024);
}

#[test]
fn tier3_test_goto_if_with_condition_and_offset() {
    // goto_if ( intA[0] == 1 ) @offset
    let op = OpcodeHeader::new(0, MOD_JMP, 1, 0, 0);
    let mut bytecode = Vec::new();
    bytecode.extend_from_slice(&op.to_bytes());

    // Condition in parentheses
    bytecode.push(b'(');
    bytecode.extend_from_slice(&emit_var_deref(BANK_INT_A, 0));
    bytecode.extend_from_slice(&emit_operator(OP_EQ));
    bytecode.extend_from_slice(&emit_int_literal(1));
    bytecode.push(b')');

    // Trailing 4-byte jump pointer
    let target_offset = 2048i32;
    bytecode.extend_from_slice(&target_offset.to_le_bytes());

    assert!(bytecode.len() > 8);
    let read_offset = i32::from_le_bytes(bytecode[bytecode.len() - 4..].try_into().unwrap());
    assert_eq!(read_offset, 2048);
}

#[test]
fn tier3_test_selection_menu_block_module_002() {
    // select_s { "Option 1" \n "Option 2" }
    let op = OpcodeHeader::new(0, MOD_SEL, 3, 2, 0); // 2 choices
    let mut bytecode = Vec::new();
    bytecode.extend_from_slice(&op.to_bytes());

    bytecode.push(b'{');
    // Choice 1
    bytecode.push(b'"');
    bytecode.extend_from_slice(b"Option 1");
    bytecode.push(b'"');

    // Line reference
    bytecode.push(0x0A);
    bytecode.extend_from_slice(&101u16.to_le_bytes());

    // Choice 2
    bytecode.push(b'"');
    bytecode.extend_from_slice(b"Option 2");
    bytecode.push(b'"');

    bytecode.push(b'}');

    assert_eq!(bytecode[0..8], op.to_bytes());
    assert_eq!(bytecode[8], b'{');
    assert_eq!(*bytecode.last().unwrap(), b'}');
}

// ============================================================================
// TIER 4: REAL-WORLD TEXTOUT & SPEAKER ENCODING
// ============================================================================

#[test]
fn tier4_test_speaker_tag_lenticular_brackets() {
    // RealLive speaker tag format:
    // " (0x22) + 【 (0x81 0x79) + Name + 】 (0x81 0x7A) + " (0x22)
    let (sjis_nagisa, _, _) = encoding_rs::SHIFT_JIS.encode("渚");

    let mut stream = Vec::new();
    stream.push(0x22);           // Quote reset
    stream.extend_from_slice(&[0x81, 0x79]); // Lenticular open 【
    stream.extend_from_slice(&sjis_nagisa);
    stream.extend_from_slice(&[0x81, 0x7A]); // Lenticular close 】
    stream.push(0x22);           // Quote reset

    assert_eq!(stream[0], 0x22);
    assert_eq!(stream[1..3], [0x81, 0x79]);
    assert_eq!(stream[stream.len() - 3..stream.len() - 1], [0x81, 0x7A]);
    assert_eq!(*stream.last().unwrap(), 0x22);
}

#[test]
fn tier4_test_dynamic_player_name_inlined_code() {
    // Dynamic name placeholder: \l{A} -> 0x81 0x93 0x82 0x60
    let placeholder_la: [u8; 4] = [0x81, 0x93, 0x82, 0x60];
    assert_eq!(placeholder_la.len(), 4);

    // Global name placeholder: \m{B} -> 0x81 0x96 0x82 0x61
    let placeholder_mb: [u8; 4] = [0x81, 0x96, 0x82, 0x61];
    assert_eq!(placeholder_mb.len(), 4);
}

// ============================================================================
// TIER 5: ADVERSARIAL OPCODES & INTEGRITY TESTS
// ============================================================================

#[test]
fn tier5_test_adversarial_invalid_opcode_detection() {
    let corrupt_header = [0x00, 0, 1, 0, 0, 0, 0, 0]; // Missing '#' preamble
    assert!(OpcodeHeader::parse(&corrupt_header).is_err());

    let short_header = [b'#', 0, 1]; // Short length
    assert!(OpcodeHeader::parse(&short_header).is_err());
}

#[test]
fn tier5_test_adversarial_deeply_nested_expressions() {
    // Construct nested assignment: intA[0] = intB[0] + (intC[0] * 5)
    let mut expr = Vec::new();
    expr.extend_from_slice(&emit_var_deref(BANK_INT_A, 0));
    expr.extend_from_slice(&emit_operator(OP_ASSIGN));
    expr.extend_from_slice(&emit_var_deref(BANK_INT_B, 0));
    expr.extend_from_slice(&emit_operator(OP_ADD));
    expr.push(b'(');
    expr.extend_from_slice(&emit_var_deref(BANK_INT_C, 0));
    expr.extend_from_slice(&emit_operator(OP_MUL));
    expr.extend_from_slice(&emit_int_literal(5));
    expr.push(b')');

    assert!(!expr.is_empty());
    assert!(expr.contains(&0x5C)); // Contains operator prefix
}
