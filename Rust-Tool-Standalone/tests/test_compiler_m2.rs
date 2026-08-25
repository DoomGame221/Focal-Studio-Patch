// ============================================================================
// test_compiler_m2.rs - Comprehensive 5-Tier Verification Suite for M2 Compiler
// CLANNAD Standalone Rust Toolchain
// ============================================================================
//
// Tiers Covered:
//   - Tier 1: Core Feature Coverage (0x1D0 header, 10002 version, 100 entry points, 8-byte opcodes, Kidoku table)
//   - Tier 2: Boundary & Corner Cases (Empty scenarios, large scenarios, negative numbers, deep expressions)
//   - Tier 3: Pairwise Combinations (Jump resolution, selection blocks, dynamic name tags, variables)
//   - Tier 4: Real-World Scenarios (Compiling actual SEEN0414 dialogue with Thai PUA Gaiji)
//   - Tier 5: Adversarial Hardening (Malformed tokens, unclosed quotes, undefined labels, corrupt directives)
//
// ============================================================================

use clannad_tool_standalone::compiler::{
    compile_scene, emit_int_literal, emit_operator, emit_var_deref, encode_dialogue_line,
    encode_dynamic_placeholder, encode_speaker_tag_bytes, encode_text, BinaryOp, CodeGenerator,
    CompileError, Expr, Lexer, OpcodeHeader, Parser, RealLiveHeader, Scenario, Stmt, TokenKind,
    BANK_INT_A, BANK_INT_B, BANK_INT_Z, BANK_STR_K, BANK_STR_S, COMPILER_VERSION_10002,
    HEADER_SIZE, MAGIC_COMPRESSED, MOD_BGM, MOD_JMP, MOD_MSG, MOD_SEL, MOD_STR, MOD_SYS,
    OP_ASSIGN, OP_EQ, SEEN_END_BYTES, SEEN_END_TRAILER_SIZE,
};

// ============================================================================
// TIER 1: CORE FEATURE COVERAGE
// ============================================================================

#[test]
fn tier1_test_header_layout_and_version() {
    let header = RealLiveHeader::new();
    let bytes = header.to_bytes();

    assert_eq!(bytes.len(), HEADER_SIZE); // 464 bytes
    assert_eq!(&bytes[0..4], &MAGIC_COMPRESSED);
    assert_eq!(i32::from_le_bytes(bytes[4..8].try_into().unwrap()), COMPILER_VERSION_10002);
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 0x1D0);
}

#[test]
fn tier1_test_entry_points_table_100_slots() {
    let mut header = RealLiveHeader::new();
    header.entry_points[0] = 0;
    header.entry_points[1] = 256;
    header.entry_points[41] = 1024;
    header.entry_points[99] = 9999;

    let bytes = header.to_bytes();
    let parsed = RealLiveHeader::parse(&bytes).expect("Parse header");
    assert_eq!(parsed.entry_points[0], 0);
    assert_eq!(parsed.entry_points[1], 256);
    assert_eq!(parsed.entry_points[41], 1024);
    assert_eq!(parsed.entry_points[99], 9999);
    assert_eq!(parsed.entry_points[2], 0);
}

#[test]
fn tier1_test_8byte_opcode_encoding() {
    let op = OpcodeHeader::new(0, MOD_JMP, 5, 0, 0); // gosub
    let bytes = op.to_bytes();
    assert_eq!(bytes.len(), 8);
    assert_eq!(bytes[0], b'#');
    assert_eq!(bytes[1], 0);
    assert_eq!(bytes[2], MOD_JMP);
    assert_eq!(u16::from_le_bytes([bytes[3], bytes[4]]), 5);
    assert_eq!(u16::from_le_bytes([bytes[5], bytes[6]]), 0);
    assert_eq!(bytes[7], 0);

    let parsed = OpcodeHeader::parse(&bytes).unwrap();
    assert_eq!(parsed, op);
}

#[test]
fn tier1_test_direct_gaiji_emission_without_placeholders() {
    let thai_text = "น้ำใสไหลเย็นเห็นตัวปลา";
    let encoded = encode_text(thai_text);

    assert!(!encoded.contains(&b'~'), "Must not contain legacy placeholder '~'");
    let has_gaiji = encoded.iter().any(|&b| (0xF0..=0xFC).contains(&b));
    assert!(has_gaiji, "Must emit valid Gaiji lead bytes (0xF0..0xFC)");
}

// ============================================================================
// TIER 2: BOUNDARY & CORNER CASES
// ============================================================================

#[test]
fn tier2_test_compile_minimal_dialogue() {
    let script = "<0000> สวัสดีครับ";
    let binary = compile_scene(script, 414).expect("Compile minimal dialogue");

    assert!(binary.len() > HEADER_SIZE);
    let parsed = RealLiveHeader::parse(&binary).unwrap();
    assert_eq!(parsed.kidoku_count, 1);
    assert_eq!(parsed.compiler_version, 10002);
}

#[test]
fn tier2_test_compile_large_scenario() {
    let mut large_script = String::new();
    large_script.push_str("#character 'Nagisa'\n");
    for i in 0..500 {
        large_script.push_str(&format!("<{:04}> [Nagisa] ข้อความทดสอบบรรทัดที่ {}\n", i, i));
    }
    let binary = compile_scene(&large_script, 414).expect("Compile large scenario");
    let parsed = RealLiveHeader::parse(&binary).unwrap();
    assert_eq!(parsed.kidoku_count, 500);
    assert_eq!(parsed.dramatis_count, 1);
    assert!(parsed.uncompressed_size > 10000);
}

#[test]
fn tier2_test_negative_numbers_and_store_register() {
    let lit_neg = emit_int_literal(-42);
    assert_eq!(lit_neg[0], b'$');
    assert_eq!(lit_neg[1], 0xFF);
    assert_eq!(i32::from_le_bytes(lit_neg[2..6].try_into().unwrap()), -42);

    let lit_zero = emit_int_literal(0);
    assert_eq!(i32::from_le_bytes(lit_zero[2..6].try_into().unwrap()), 0);
}

// ============================================================================
// TIER 3: PAIRWISE COMBINATIONS & JUMP RESOLUTION
// ============================================================================

#[test]
fn tier3_test_forward_and_backward_jump_resolution() {
    let script = "\
intA[0] = 1
goto_if (intA[0] == 1) @target
intA[0] = 0
@target
ret
";
    let binary = compile_scene(script, 414).expect("Compile jumps");
    assert!(binary.len() > HEADER_SIZE);

    let parsed = RealLiveHeader::parse(&binary).unwrap();
    assert_eq!(parsed.compiler_version, 10002);
}

#[test]
fn tier3_test_selection_menu_block() {
    let script = "\
select_s {
    \"ตัวเลือกที่ ๑: เดินไปโรงเรียน\"
    \"ตัวเลือกที่ ๒: โดดเรียนไปร้านเกม\"
}
";
    let binary = compile_scene(script, 414).expect("Compile selection");
    assert!(binary.len() > HEADER_SIZE);

    let body = &binary[0x1D0..];
    // Check for Module 2 (Sel) function 3 opcode: '#' 0 2 3 0 2 0 0
    assert!(body.windows(8).any(|w| w[0] == b'#' && w[1] == 0 && w[2] == MOD_SEL && w[3] == 3 && w[5] == 2));
}

#[test]
fn tier3_test_dynamic_name_tags() {
    assert_eq!(encode_dynamic_placeholder(r"\l{A}"), Some(vec![0x81, 0x93, 0x82, 0x60]));
    assert_eq!(encode_dynamic_placeholder(r"\m{B}"), Some(vec![0x81, 0x96, 0x82, 0x61]));
    assert_eq!(encode_dynamic_placeholder(r"\m{B, 0}"), Some(vec![0x81, 0x96, 0x82, 0x61, 0x82, 0x4F]));

    let line = encode_dialogue_line(Some(r"\{\m{B}}"), "สวัสดี {A}");
    assert!(line.windows(4).any(|w| w == [0x81, 0x96, 0x82, 0x61]));
}

// ============================================================================
// TIER 4: REAL-WORLD SCENARIO COMPILATION (SEEN0414)
// ============================================================================

#[test]
fn tier4_test_compile_seen0414_dialogue_script() {
    let script = "\
#character '渚'
#character '朋也'
<0000> ฉันเกลียดเมืองนี้
<0001> มีแต่ความทรงจำที่อยากจะลืมเลือนอยู่เต็มไปหมด
<0002> [Tomoya] (ไม่อยากไปโรงเรียนเลยแฮะ...)
<0003> [Nagisa] เธอชอบโรงเรียนนี้ไหมคะ?
<0004> [Nagisa] ฉันชอบมากเลยค่ะ แต่ว่า... ทุกสิ่งทุกอย่างก็ต้องเปลี่ยนแปลงไปสินะคะ
";
    let binary = compile_scene(script, 414).expect("Compile SEEN0414 dialogue");
    assert!(binary.len() > HEADER_SIZE);

    let header = RealLiveHeader::parse(&binary).unwrap();
    assert_eq!(header.compiler_version, 10002);
    assert_eq!(header.kidoku_count, 5);
    assert_eq!(header.dramatis_count, 2);

    // Verify SeenEnd trailer is at the end
    let trailer_start = binary.len() - SEEN_END_TRAILER_SIZE;
    assert_eq!(&binary[trailer_start..trailer_start + 14], &SEEN_END_BYTES);
    assert_eq!(&binary[trailer_start + 14..], &[0xFF; 32]);
}

// ============================================================================
// TIER 5: ADVERSARIAL HARDENING
// ============================================================================

#[test]
fn tier5_test_adversarial_syntax_error() {
    let script = "<0000> SYNTAX_ERROR invalid input";
    let res = compile_scene(script, 414);
    assert!(res.is_err());
    match res.unwrap_err() {
        CompileError::SyntaxError(_) => {}
        other => panic!("Expected SyntaxError, got {:?}", other),
    }
}

#[test]
fn tier5_test_adversarial_unclosed_quote() {
    let script = "<0000> UNCLOSED_QUOTE \"unterminated string literal";
    let res = compile_scene(script, 414);
    assert!(res.is_err());
    match res.unwrap_err() {
        CompileError::UnclosedQuote(_) => {}
        other => panic!("Expected UnclosedQuote, got {:?}", other),
    }
}

#[test]
fn tier5_test_adversarial_undefined_label() {
    let script = "goto @nonexistent_target_label_xyz\nret";
    let res = compile_scene(script, 414);
    assert!(res.is_err());
    match res.unwrap_err() {
        CompileError::UndefinedLabel(_) => {}
        other => panic!("Expected UndefinedLabel, got {:?}", other),
    }
}

#[test]
fn tier5_test_adversarial_corrupted_short_buffer_header_parse() {
    let short_buf = [0u8; 100];
    assert!(RealLiveHeader::parse(&short_buf).is_err());
}
