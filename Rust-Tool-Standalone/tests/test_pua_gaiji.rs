// ============================================================================
// test_pua_gaiji.rs - Comprehensive 5-Tier Verification Suite for Thai PUA & Gaiji
// CLANNAD Standalone Rust Toolchain
// ============================================================================
//
// Tiers Covered:
//   - Tier 1: Core Feature Coverage (Exhaustive PUA 0xE000..0xE430, Sara Am, Gaiji codecs)
//   - Tier 2: Boundary & Corner Cases (0x7F trail byte skips, lead byte transitions, out-of-range)
//   - Tier 3: Pairwise Combinations (Multilingual Japanese/Thai/ASCII, tone mark permutations)
//   - Tier 4: Real-World Scenarios (Actual dialogue lines from SEEN0414 & SEEN0415)
//   - Tier 5: Adversarial Coverage Hardening (Large buffers, fuzz-like malformed byte sequences)
//
// ============================================================================

use clannad_tool_standalone::pua::{
    decompose_sara_am, decode_gaiji_to_text, encode_text_to_gaiji, gaiji_to_pua,
    pua_code_to_gaiji, pua_to_gaiji, segment_thai_clusters, ThaiPuaMapper,
    GAIJI_LEAD_END, GAIJI_LEAD_START, PUA_END, PUA_START, TRAILS_PER_LEAD,
};

// ============================================================================
// TIER 1: CORE FEATURE COVERAGE
// ============================================================================

#[test]
fn tier1_test_pua_constants_and_ranges() {
    assert_eq!(PUA_START, 0xE000, "PUA_START must be exactly 0xE000");
    assert_eq!(PUA_END, 0xE430, "PUA_END must be exactly 0xE430");
    assert_eq!(GAIJI_LEAD_START, 0xF0, "Shift-JIS Gaiji lead start must be 0xF0");
    assert_eq!(GAIJI_LEAD_END, 0xFC, "Shift-JIS Gaiji lead end must be 0xFC");
    assert_eq!(TRAILS_PER_LEAD, 188, "Trail bytes per lead byte must be 188 (63 + 125)");
}

#[test]
fn tier1_test_pua_to_gaiji_exhaustive_range() {
    // Test all 1,073 canonical CLANNAD PUA codepoints from 0xE000 to 0xE430
    for cp in PUA_START..=PUA_END {
        let ch = char::from_u32(cp).expect("Valid Unicode codepoint");
        let gaiji = pua_to_gaiji(ch).unwrap_or_else(|| panic!("PUA codepoint {cp:#06X} failed to map"));

        let lead = gaiji[0];
        let trail = gaiji[1];

        // Verify lead byte is within Shift-JIS Gaiji range [0xF0..=0xFC]
        assert!(
            (GAIJI_LEAD_START..=GAIJI_LEAD_END).contains(&lead),
            "Lead byte {lead:#04X} out of range for PUA {cp:#06X}"
        );

        // Verify trail byte is NEVER 0x7F (DEL byte)
        assert_ne!(trail, 0x7F, "Trail byte was 0x7F (DEL) for PUA {cp:#06X}");

        // Verify trail byte is in valid Shift-JIS ranges [0x40..=0x7E] or [0x80..=0xFC]
        let valid_trail = (0x40..=0x7E).contains(&trail) || (0x80..=0xFC).contains(&trail);
        assert!(valid_trail, "Invalid trail byte {trail:#04X} for PUA {cp:#06X}");
    }
}

#[test]
fn tier1_test_gaiji_to_pua_roundtrip_exhaustive() {
    // Bijective roundtrip: PUA -> Gaiji -> PUA must be lossless for all slots
    for cp in PUA_START..=PUA_END {
        let original_char = char::from_u32(cp).unwrap();
        let [lead, trail] = pua_to_gaiji(original_char).unwrap();

        let decoded_char = gaiji_to_pua(lead, trail)
            .unwrap_or_else(|| panic!("Failed to decode Gaiji [{lead:#04X}, {trail:#04X}] for {cp:#06X}"));

        assert_eq!(
            decoded_char, original_char,
            "Bijective mismatch: Original {cp:#06X} != Decoded {:#06X}",
            decoded_char as u32
        );
    }
}

#[test]
fn tier1_test_sara_am_decomposition_simple() {
    // Consonant + Sara Am (ำ -> ํ + า)
    let input = "กำ";
    let expected = "\u{0E01}\u{0E4D}\u{0E32}";
    assert_eq!(decompose_sara_am(input), expected);

    let input2 = "ทำงาน";
    let expected2 = "\u{0E17}\u{0E4D}\u{0E32}\u{0E07}\u{0E32}\u{0E19}";
    assert_eq!(decompose_sara_am(input2), expected2);

    let input3 = "จำเป็น";
    let expected3 = "\u{0E08}\u{0E4D}\u{0E32}\u{0E40}\u{0E1B}\u{0E47}\u{0E19}";
    assert_eq!(decompose_sara_am(input3), expected3);
}

#[test]
fn tier1_test_sara_am_decomposition_with_tones() {
    // Consonant + Tone + Sara Am -> Consonant + Nikhahit + Tone + Sara Aa
    let input = "น้ำ";
    let expected = "\u{0E19}\u{0E4D}\u{0E49}\u{0E32}";
    assert_eq!(decompose_sara_am(input), expected);

    let input2 = "ต้ำ";
    let expected2 = "\u{0E15}\u{0E4D}\u{0E49}\u{0E32}";
    assert_eq!(decompose_sara_am(input2), expected2);

    let input3 = "ค่ำ";
    let expected3 = "\u{0E04}\u{0E4D}\u{0E48}\u{0E32}";
    assert_eq!(decompose_sara_am(input3), expected3);
}

#[test]
fn tier1_test_thai_pua_mapper_global_instance() {
    let mapper = ThaiPuaMapper::global();
    assert!(mapper.len() >= 1062, "Mapper must contain at least 1,062 standard Thai clusters, got {}", mapper.len());
    assert!(!mapper.is_empty());

    // Verify critical cluster mappings
    let pua_no_nu = mapper.map_cluster("น").expect("Mapping for 'น' must exist");
    assert_eq!(pua_no_nu, '\u{E000}');
    assert_eq!(mapper.map_pua_to_cluster(pua_no_nu), Some("น"));

    let pua_thi = mapper.map_cluster("ที่").expect("Mapping for 'ที่' must exist");
    assert_eq!(pua_thi, '\u{E016}');
    assert_eq!(mapper.map_pua_to_cluster(pua_thi), Some("ที่"));
}

// ============================================================================
// TIER 2: BOUNDARY & CORNER CASES
// ============================================================================

#[test]
fn tier2_test_boundary_lead_and_trail_transitions() {
    // Slot 0 (Index 0): 0xE000 -> Lead 0xF0, Trail 0x40
    let g0 = pua_to_gaiji('\u{E000}').unwrap();
    assert_eq!(g0, [0xF0, 0x40]);
    assert_eq!(gaiji_to_pua(0xF0, 0x40), Some('\u{E000}'));

    // Slot 62 (Index 62): 0xE03E -> Lead 0xF0, Trail 0x7E (last before 0x7F skip)
    let g62 = pua_to_gaiji('\u{E03E}').unwrap();
    assert_eq!(g62, [0xF0, 0x7E]);
    assert_eq!(gaiji_to_pua(0xF0, 0x7E), Some('\u{E03E}'));

    // Slot 63 (Index 63): 0xE03F -> Lead 0xF0, Trail 0x80 (first after 0x7F skip)
    let g63 = pua_to_gaiji('\u{E03F}').unwrap();
    assert_eq!(g63, [0xF0, 0x80]);
    assert_eq!(gaiji_to_pua(0xF0, 0x80), Some('\u{E03F}'));

    // Slot 187 (Index 187): 0xE0BB -> Lead 0xF0, Trail 0xFC (last trail in Lead 0xF0)
    let g187 = pua_to_gaiji('\u{E0BB}').unwrap();
    assert_eq!(g187, [0xF0, 0xFC]);
    assert_eq!(gaiji_to_pua(0xF0, 0xFC), Some('\u{E0BB}'));

    // Slot 188 (Index 188): 0xE0BC -> Lead 0xF1, Trail 0x40 (first in Lead 0xF1)
    let g188 = pua_to_gaiji('\u{E0BC}').unwrap();
    assert_eq!(g188, [0xF1, 0x40]);
    assert_eq!(gaiji_to_pua(0xF1, 0x40), Some('\u{E0BC}'));

    // Slot 375 (Index 375): 0xE177 -> Lead 0xF1, Trail 0xFC (last trail in Lead 0xF1)
    let g375 = pua_to_gaiji('\u{E177}').unwrap();
    assert_eq!(g375, [0xF1, 0xFC]);
    assert_eq!(gaiji_to_pua(0xF1, 0xFC), Some('\u{E177}'));

    // Slot 376 (Index 376): 0xE178 -> Lead 0xF2, Trail 0x40 (first in Lead 0xF2)
    let g376 = pua_to_gaiji('\u{E178}').unwrap();
    assert_eq!(g376, [0xF2, 0x40]);
    assert_eq!(gaiji_to_pua(0xF2, 0x40), Some('\u{E178}'));

    // Canonical PUA End: 0xE430 (Index 1072)
    let g_end = pua_code_to_gaiji(PUA_END).unwrap();
    assert_eq!(gaiji_to_pua(g_end[0], g_end[1]), Some('\u{E430}'));
}

#[test]
fn tier2_test_invalid_lead_and_trail_bytes() {
    // Leads below 0xF0 (e.g. 0xEF) or above 0xFC (e.g. 0xFD, 0xFF)
    assert_eq!(gaiji_to_pua(0x00, 0x40), None);
    assert_eq!(gaiji_to_pua(0x81, 0x40), None);
    assert_eq!(gaiji_to_pua(0xEF, 0x40), None);
    assert_eq!(gaiji_to_pua(0xFD, 0x40), None);
    assert_eq!(gaiji_to_pua(0xFF, 0x40), None);

    // Trail bytes out of valid Shift-JIS ranges
    assert_eq!(gaiji_to_pua(0xF0, 0x00), None);
    assert_eq!(gaiji_to_pua(0xF0, 0x3F), None);
    assert_eq!(gaiji_to_pua(0xF0, 0x7F), None, "0x7F DEL must be rejected as trail");
    assert_eq!(gaiji_to_pua(0xF0, 0xFD), None);
    assert_eq!(gaiji_to_pua(0xF0, 0xFE), None);
    assert_eq!(gaiji_to_pua(0xF0, 0xFF), None);
}

#[test]
fn tier2_test_out_of_range_pua_inputs() {
    // Below 0xE000
    assert_eq!(pua_code_to_gaiji(0xDFFF), None);
    assert_eq!(pua_to_gaiji('A'), None);
    assert_eq!(pua_to_gaiji('ก'), None);

    // Max Shift-JIS Gaiji capacity is 13 lead bytes (0xF0..=0xFC) * 188 = 2444 slots
    // 0xE000 + 2444 = 0xE98C
    assert!(pua_code_to_gaiji(0xE000 + 2443).is_some());
    assert_eq!(pua_code_to_gaiji(0xE000 + 2444), None);
}

#[test]
fn tier2_test_empty_and_whitespace_strings() {
    assert_eq!(decompose_sara_am(""), "");
    assert_eq!(encode_text_to_gaiji(""), Vec::<u8>::new());
    assert_eq!(decode_gaiji_to_text(&[]), "");

    let spaces = "   \t\n\r  ";
    assert_eq!(decompose_sara_am(spaces), spaces);
    assert_eq!(encode_text_to_gaiji(spaces), spaces.as_bytes());
    assert_eq!(decode_gaiji_to_text(spaces.as_bytes()), spaces);
}

#[test]
fn tier2_test_segment_thai_clusters_various_forms() {
    let clusters = segment_thai_clusters("สวัสดีครับ");
    assert_eq!(clusters, vec!["ส", "วั", "ส", "ดี", "ค", "รั", "บ"]);

    // Leading vowel cluster
    let clusters_lead = segment_thai_clusters("โรงเรียน");
    assert_eq!(clusters_lead, vec!["โ", "ร", "ง", "เ", "รี", "ย", "น"]);
}

// ============================================================================
// TIER 3: PAIRWISE & MULTILINGUAL COMBINATIONS
// ============================================================================

#[test]
fn tier3_test_mixed_japanese_thai_ascii_encoding() {
    let input = "[Tomoya] สวัสดีตอนเช้า 渚！ (April 14)";
    let encoded = encode_text_to_gaiji(input);

    // Verify ASCII characters are intact
    assert!(encoded.starts_with(b"[Tomoya] "));

    // Verify roundtrip decode
    let decoded = decode_gaiji_to_text(&encoded);
    assert_eq!(decoded, input);
}

#[test]
fn tier3_test_sara_am_in_all_word_positions() {
    // Leading position
    let text1 = "อำเภอ";
    assert_eq!(decompose_sara_am(text1), "\u{0E2D}\u{0E4D}\u{0E32}\u{0E40}\u{0E20}\u{0E2D}");

    // Middle position
    let text2 = "กระทำความผิด";
    assert_eq!(decompose_sara_am(text2), "กระ\u{0E17}\u{0E4D}\u{0E32}ความผิด");

    // Trailing position
    let text3 = "ต้มยำ";
    assert_eq!(decompose_sara_am(text3), "ต้ม\u{0E22}\u{0E4D}\u{0E32}");

    // Consecutive Sara Am words
    let text4 = "กำนำทำจำลำ";
    let decomp4 = decompose_sara_am(text4);
    assert_eq!(decomp4, "\u{0E01}\u{0E4D}\u{0E32}\u{0E19}\u{0E4D}\u{0E32}\u{0E17}\u{0E4D}\u{0E32}\u{0E08}\u{0E4D}\u{0E32}\u{0E25}\u{0E4D}\u{0E32}");
}

#[test]
fn tier3_test_sjis_control_bytes_safety() {
    // Strings containing control bytes: quote (0x22), backslash (0x5C), newline (0x0A)
    let input = "ทางลาด\"มี\\ความยาว\nและลาดเอียง";
    let encoded = encode_text_to_gaiji(input);
    let decoded = decode_gaiji_to_text(&encoded);
    assert_eq!(decoded, input);
}

// ============================================================================
// TIER 4: REAL-WORLD SCENARIO DIALOGUE LINES
// ============================================================================

#[test]
fn tier4_test_seen0414_dialogue_lines() {
    let lines = [
        "วันที่ ๑๔ เมษายน (จันทร์)",
        "ทางลาดของเนินเขานั้นยาวและลาดเอียงอย่างอ่อนโยน",
        "โรงเรียนที่ฉันกำลังจะไปตั้งอยู่บนยอดเนินแห่งนั้น",
        "และเมื่อผ่านพ้นไปอีกปีหนึ่ง สิ่งต่างๆ ก็จะเริ่มต้นใหม่อีกครั้ง",
        "เธอชอบโรงเรียนนี้ไหมคะ?",
        "ฉันชอบมากเลยค่ะ แต่ว่า... ทุกสิ่งทุกอย่างย่อมเปลี่ยนแปลงไป",
    ];

    for line in &lines {
        let encoded = encode_text_to_gaiji(line);
        assert!(!encoded.is_empty(), "Encoded bytes must not be empty for line: {line}");
        let decoded = decode_gaiji_to_text(&encoded);
        assert_eq!(&decoded, line, "Decoded text must match original for line: {line}");
    }
}

#[test]
fn tier4_test_seen0415_monologue_lines() {
    let monologue = "ถ้าหากมีสิ่งที่วิเศษรออยู่ล่ะก็... เราก็แค่ต้องตามหามันให้พบเท่านั้นเอง";
    let encoded = encode_text_to_gaiji(monologue);
    let decoded = decode_gaiji_to_text(&encoded);
    assert_eq!(decoded, monologue);
}

// ============================================================================
// TIER 5: ADVERSARIAL STRESS & INTEGRITY TESTS
// ============================================================================

#[test]
fn tier5_test_adversarial_large_buffer_roundtrip() {
    // Generate large repetitive multi-thousand character mixed script
    let base_pattern = "CLANNAD ภาษาไทย クラナド 渚「น้ำใสไหลเย็น」 [12345] ";
    let mut large_text = String::with_capacity(base_pattern.len() * 200);
    for _ in 0..200 {
        large_text.push_str(base_pattern);
    }

    let encoded = encode_text_to_gaiji(&large_text);
    assert!(encoded.len() > 10000);

    let decoded = decode_gaiji_to_text(&encoded);
    assert_eq!(decoded, large_text);
}

#[test]
fn tier5_test_adversarial_malformed_byte_sequences() {
    // Decoding malformed byte streams must not crash or panic
    let corrupt_sequences: &[&[u8]] = &[
        &[0xF0],             // Truncated Gaiji lead byte
        &[0xF0, 0x30],       // Invalid trail byte (0x30 < 0x40)
        &[0xF0, 0x7F],       // Disallowed DEL trail byte
        &[0xF0, 0xFF],       // Invalid trail byte (0xFF)
        &[0xFD, 0x40],       // Invalid lead byte (0xFD > 0xFC)
        &[0x81],             // Truncated Shift-JIS lead byte
        &[0xFF, 0xFF, 0xFF], // Pure garbage bytes
    ];

    for seq in corrupt_sequences {
        // Must execute cleanly without panic
        let decoded = decode_gaiji_to_text(seq);
        let _ = decoded.len();
    }
}

#[test]
fn tier5_test_adversarial_tone_mark_stacking_permutations() {
    // Test abnormal/adversarial Thai tone mark stacking
    let weird_combos = [
        "กิ่้๊๋",       // Multiple stacked tones
        "น\u{0E33}\u{0E48}\u{0E49}", // Sara Am + multiple tone marks
        "ปู๊์",        // Lower vowel + tone + than-thakhat
    ];

    for combo in &weird_combos {
        let decomp = decompose_sara_am(combo);
        assert!(!decomp.is_empty());
        let enc = encode_text_to_gaiji(combo);
        assert!(!enc.is_empty());
    }
}
