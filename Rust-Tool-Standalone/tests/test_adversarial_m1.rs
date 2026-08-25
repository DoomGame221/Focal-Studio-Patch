// ============================================================================
// test_adversarial_m1.rs - Adversarial Stress & Fuzzing Harness for Milestone 1
// CLANNAD Standalone Rust Toolchain
// ============================================================================
//
// Probing:
// 1. Full 21-bit Unicode & CP932 Gaiji space exhaustive & boundary fuzzing
// 2. Thai Sara Am complex consonant + vowel + tone permutations & stability
// 3. Translation parser edge cases, malformed tags, nested structures, placeholders
// 4. Randomized fuzzing across all parser, mapper, and codec functions
// ============================================================================

use clannad_tool_standalone::pua::{
    compose_sara_am, decode_gaiji_to_text, decompose_sara_am, encode_text_to_gaiji, gaiji_to_pua,
    pua_to_gaiji, segment_thai_clusters, ThaiPuaMapper, GAIJI_LEAD_END, GAIJI_LEAD_START,
    PUA_END, PUA_START, TRAILS_PER_LEAD,
};
use clannad_tool_standalone::translation::{
    collapse_thai_spaces, decode_speaker_bytes, encode_speaker_tag, extract_speaker_tag,
    import_translation_into_utf, normalize_punctuation, parse_translation_file,
    parse_translation_line, placeholders_to_engine, placeholders_to_human, speaker_label_to_tag,
    tag_to_speaker_label, LENTICULAR_CLOSE_BYTES, LENTICULAR_OPEN_BYTES,
};

// ============================================================================
// 1. PUA GAIJI EXHAUSTIVE PROPERTY-BASED & BOUNDARY CHECKS
// ============================================================================

#[test]
fn test_adversarial_pua_full_unicode_space_sweep() {
    // 1. Below PUA range 0x0000..0xDFFF: must always return None
    for cp in (0x0000..=0xD7FF).step_by(127) {
        if let Some(c) = char::from_u32(cp) {
            assert_eq!(pua_to_gaiji(c), None, "Codepoint {cp:#06X} below PUA returned Some");
        }
    }

    // 2. Exact PUA mapped range: 0xE000..=0xE98B (2,444 slots across 13 Gaiji leads 0xF0..0xFC)
    let max_gaiji_capacity = ((GAIJI_LEAD_END - GAIJI_LEAD_START + 1) as u32) * TRAILS_PER_LEAD;
    assert_eq!(max_gaiji_capacity, 2444);

    for idx in 0..max_gaiji_capacity {
        let cp = PUA_START + idx;
        let ch = char::from_u32(cp).expect("Valid Unicode PUA character");
        let gaiji = pua_to_gaiji(ch).unwrap_or_else(|| panic!("PUA slot {idx} ({cp:#06X}) failed"));
        
        let lead = gaiji[0];
        let trail = gaiji[1];

        // Lead bounds
        assert!((GAIJI_LEAD_START..=GAIJI_LEAD_END).contains(&lead));

        // Trail bounds & 0x7F skip
        assert_ne!(trail, 0x7F, "Trail byte was 0x7F DEL for cp {cp:#06X}");
        assert!(
            (0x40..=0x7E).contains(&trail) || (0x80..=0xFC).contains(&trail),
            "Invalid trail byte {trail:#04X} for cp {cp:#06X}"
        );

        // Bijective roundtrip
        let roundtrip_char = gaiji_to_pua(lead, trail)
            .unwrap_or_else(|| panic!("Failed reverse gaiji_to_pua for [{lead:#04X}, {trail:#04X}]"));
        assert_eq!(roundtrip_char, ch, "Bijective mismatch for cp {cp:#06X}");
    }

    // 3. PUA range exceeding Gaiji capacity: 0xE98C..=0xF8FF: must return None
    for cp in 0xE98C..=0xF8FF {
        if let Some(c) = char::from_u32(cp) {
            assert_eq!(
                pua_to_gaiji(c),
                None,
                "Codepoint {cp:#06X} exceeding Gaiji capacity returned Some"
            );
        }
    }

    // 4. Above BMP PUA range: 0xF900..=0x10FFFF: must return None
    for cp in (0xF900..=0x10FFFF).step_by(511) {
        if let Some(c) = char::from_u32(cp) {
            assert_eq!(pua_to_gaiji(c), None, "Codepoint {cp:#06X} returned Some");
        }
    }
}

#[test]
fn test_adversarial_gaiji_byte_matrix_sweep() {
    // Test all 65,536 (256 x 256) byte combinations
    let mut valid_count = 0;

    for lead in 0u8..=255 {
        for trail in 0u8..=255 {
            let res = gaiji_to_pua(lead, trail);

            let is_valid_lead = (GAIJI_LEAD_START..=GAIJI_LEAD_END).contains(&lead);
            let is_valid_trail = (0x40..=0x7E).contains(&trail) || (0x80..=0xFC).contains(&trail);

            if is_valid_lead && is_valid_trail {
                let ch = res.unwrap_or_else(|| {
                    panic!("Expected Some for valid Gaiji [{lead:#04X}, {trail:#04X}]")
                });
                let re_encoded = pua_to_gaiji(ch).unwrap();
                assert_eq!(re_encoded, [lead, trail]);
                valid_count += 1;
            } else {
                assert_eq!(
                    res, None,
                    "Expected None for invalid Gaiji [{lead:#04X}, {trail:#04X}]"
                );
            }
        }
    }

    // Exactly 13 * 188 = 2,444 valid Gaiji pairs in CP932 space
    assert_eq!(valid_count, 2444);
}

#[test]
fn test_adversarial_gaiji_critical_boundaries() {
    // Trail byte boundary checks around 0x3F, 0x40, 0x7E, 0x7F, 0x80, 0xFC, 0xFD
    let test_leads = [GAIJI_LEAD_START, 0xF5, GAIJI_LEAD_END];

    for lead in test_leads {
        // Below 0x40
        assert_eq!(gaiji_to_pua(lead, 0x3F), None);
        assert!(gaiji_to_pua(lead, 0x40).is_some());

        // Around 0x7F skip
        assert!(gaiji_to_pua(lead, 0x7E).is_some());
        assert_eq!(gaiji_to_pua(lead, 0x7F), None, "0x7F must NEVER be accepted");
        assert!(gaiji_to_pua(lead, 0x80).is_some());

        // Upper trail bounds
        assert!(gaiji_to_pua(lead, 0xFC).is_some());
        assert_eq!(gaiji_to_pua(lead, 0xFD), None);
        assert_eq!(gaiji_to_pua(lead, 0xFE), None);
        assert_eq!(gaiji_to_pua(lead, 0xFF), None);
    }

    // Lead byte boundary checks around 0xEF, 0xF0, 0xFC, 0xFD
    assert_eq!(gaiji_to_pua(0xEF, 0x40), None);
    assert!(gaiji_to_pua(0xF0, 0x40).is_some());
    assert!(gaiji_to_pua(0xFC, 0x40).is_some());
    assert_eq!(gaiji_to_pua(0xFD, 0x40), None);
}

// ============================================================================
// 2. THAI SARA AM & COMPLEX STACKING STRESS TESTS
// ============================================================================

#[test]
fn test_adversarial_sara_am_decomposition_idempotency() {
    let test_phrases = [
        "กำเนิดความทรงจำในค่ำคืนที่ฝนพรำ",
        "น้ำใสไหลเย็นเห็นตัวปลาว่ายวนไปมา",
        "ต้มยำกุ้งน้ำข้นชวนดื่มด่ำ",
        "จำนำทำกำไร",
        "ลำนำคำสาป",
    ];

    for phrase in &test_phrases {
        let decomp1 = decompose_sara_am(phrase);
        let decomp2 = decompose_sara_am(&decomp1);
        assert_eq!(decomp1, decomp2, "Decomposition must be idempotent");

        let recomp = compose_sara_am(&decomp1);
        assert_eq!(&recomp, phrase, "Recomposition must perfectly restore original");
    }
}

#[test]
fn test_adversarial_sara_am_extreme_stacks() {
    // 1. Consecutive Sara Ams
    let raw_consecutive = "ำำำำ";
    let decomp_consecutive = decompose_sara_am(raw_consecutive);
    assert_eq!(decomp_consecutive, "\u{0E4D}\u{0E32}\u{0E4D}\u{0E32}\u{0E4D}\u{0E32}\u{0E4D}\u{0E32}");
    let recomp_consecutive = compose_sara_am(&decomp_consecutive);
    assert_eq!(recomp_consecutive, raw_consecutive);

    // 2. Reverse order: Consonant + Sara Am + Tone mark (e.g. น + ำ + ้)
    let rev_nam = "\u{0E19}\u{0E33}\u{0E49}";
    let decomp_rev = decompose_sara_am(rev_nam);
    assert_eq!(decomp_rev, "\u{0E19}\u{0E4D}\u{0E49}\u{0E32}");
    let recomp_rev = compose_sara_am(&decomp_rev);
    // Standard normalized Thai has tone before Sara Am: น + ้ + ำ
    assert_eq!(recomp_rev, "\u{0E19}\u{0E49}\u{0E33}");

    // 3. Normal order: Consonant + Tone mark + Sara Am (e.g. น + ้ + ำ)
    let norm_nam = "\u{0E19}\u{0E49}\u{0E33}";
    let decomp_norm = decompose_sara_am(norm_nam);
    assert_eq!(decomp_norm, "\u{0E19}\u{0E4D}\u{0E49}\u{0E32}");
    assert_eq!(decomp_rev, decomp_norm, "Both orders must decompose to the exact same canonical sequence");

    // 4. Isolated Sara Am surrounded by punctuation and brackets
    let isolated = "[ำ] (ำ) <ำ> {ำ} \"ำ\" 'ำ' ำ";
    let decomp_iso = decompose_sara_am(isolated);
    let recomp_iso = compose_sara_am(&decomp_iso);
    assert_eq!(recomp_iso, isolated);

    // 5. Thai text mixed with English, Japanese, and control symbols
    let mixed = "Tomoya: \"น้ำใส\" 【古河渚】 100% (SEEN0414) {A}";
    let decomp_mixed = decompose_sara_am(mixed);
    let recomp_mixed = compose_sara_am(&decomp_mixed);
    assert_eq!(recomp_mixed, mixed);
}

#[test]
fn test_adversarial_thai_cluster_segmentation_edge_cases() {
    // 1. Consonant with upper vowel and tone
    let c1 = segment_thai_clusters("กิ่");
    assert_eq!(c1, vec!["กิ่"]);

    // 2. Consonant with lower vowel and tone
    let c2 = segment_thai_clusters("ปู่");
    assert_eq!(c2, vec!["ปู่"]);

    // 3. Consonant with than-thakhat (silencing mark)
    let c3 = segment_thai_clusters("การ์ด");
    assert_eq!(c3, vec!["ก", "า", "ร์", "ด"]);

    // 4. Standalone marks without base consonants (should not panic or lose characters)
    let marks = "\u{0E48}\u{0E49}\u{0E31}\u{0E34}";
    let c_marks = segment_thai_clusters(marks);
    assert_eq!(c_marks.len(), 4);

    // 5. Empty and ASCII strings
    assert_eq!(segment_thai_clusters(""), Vec::<String>::new());
    assert_eq!(segment_thai_clusters("ABC 123"), vec!["A", "B", "C", " ", "1", "2", "3"]);
}

#[test]
fn test_adversarial_pua_mapper_resilience() {
    let mapper = ThaiPuaMapper::global();
    assert!(mapper.len() >= 1062);

    // Test map_thai_to_pua and map_pua_to_thai roundtrip for standard Thai sentences
    let sentence = "โรงเรียนบนเนินเขาแห่งนี้มีความทรงจำมากมาย";
    let pua_mapped = mapper.map_thai_to_pua(sentence);
    // Should convert Thai graphemes into PUA chars
    assert!(pua_mapped.chars().any(|c| (PUA_START..=PUA_END).contains(&(c as u32))));

    let restored = mapper.map_pua_to_thai(&pua_mapped);
    assert_eq!(restored, sentence);

    // Test with invalid JSON string in from_json_str
    assert!(ThaiPuaMapper::from_json_str("invalid json").is_err());
    assert!(ThaiPuaMapper::from_json_str("{}").is_ok());
}

#[test]
fn test_adversarial_encode_decode_roundtrip_all_35_dialogues() {
    let test_samples = [
        "4月14日(月)",
        "坂道を登っていく。",
        "この学校は好きですか？",
        "わたしは、とってもとっても好きです。",
        "でも、なにもかも、変わらずにはいられないです。",
        "楽しいこととか、うれしいこととか、ぜんぶ。変わらずにはいられないです。",
        "それでも、この場所が好きでいられますか？",
        "見つければいいだろ。",
        "次の楽しいこととか、うれしいことを見つければいいだけだろ。",
        "ほら、行こう。",
        "私たちは登り始める。",
        "長い、長い坂道を。",
        "วันที่ ๑๔ เมษายน (จันทร์)",
        "ทางลาดของเนินเขานั้นยาวและลาดเอียงอย่างอ่อนโยน",
        "เธอชอบโรงเรียนนี้ไหมคะ?",
        "ฉันชอบมากเลยค่ะ แต่ว่า... ทุกสิ่งทุกอย่างย่อมเปลี่ยนแปลงไป",
        "ความสนุกสนาน เรื่องน่ายินดี ทุกสิ่งไม่อาจคงอยู่เหมือนเดิมได้ตลอดไป",
        "ถึงอย่างนั้น คุณจะยังคงรักสถานที่แห่งนี้อยู่ได้ไหมคะ?",
        "ก็แค่ตามหามันให้เจอสิ",
        "แค่ตามหาสิ่งที่ทำให้มีความสุข และเรื่องน่ายินดีครั้งใหม่ให้พบเท่านั้นเอง",
        "เอาล่ะ ไปกันเถอะ",
        "พวกเราเริ่มก้าวเดินขึ้นไป",
        "บนทางลาดอันยาวไกลแห่งนี้",
    ];

    for sample in &test_samples {
        let encoded = encode_text_to_gaiji(sample);
        let decoded = decode_gaiji_to_text(&encoded);
        assert_eq!(&decoded, sample, "Roundtrip mismatch for: {sample}");
    }
}

// ============================================================================
// 3. TRANSLATION PARSER & PLACEHOLDER STRESS TESTS
// ============================================================================

#[test]
fn test_adversarial_translation_parser_malformed_tags() {
    // 1. Unclosed tag: `<0001`
    assert_eq!(parse_translation_line("<0001"), None);

    // 2. No tag prefix: `0001> text`
    assert_eq!(parse_translation_line("0001> text"), None);

    // 3. Empty tag: `<>`
    let empty_tag_entry = parse_translation_line("<> text");
    assert!(empty_tag_entry.is_some());
    assert_eq!(empty_tag_entry.unwrap().tag, "<>");

    // 4. Tag with alphanumeric and underscores: `<SEEN0414_0012_A>`
    let alpha_tag = parse_translation_line("<SEEN0414_0012_A> [Tomoya] Hello!");
    assert!(alpha_tag.is_some());
    let entry = alpha_tag.unwrap();
    assert_eq!(entry.tag, "<SEEN0414_0012_A>");
    assert_eq!(entry.speaker.as_deref(), Some("Tomoya"));
    assert_eq!(entry.text, "Hello!");

    // 5. Lines starting with comment `#` or empty lines
    assert_eq!(parse_translation_line("# <0001> [Tomoya] Hello"), None);
    assert_eq!(parse_translation_line("   # comment"), None);
    assert_eq!(parse_translation_line(""), None);
    assert_eq!(parse_translation_line("   \t  \r\n"), None);
}

#[test]
fn test_adversarial_translation_parser_speaker_variations() {
    // 1. Empty speaker brackets `[]`
    let entry_empty_sp = parse_translation_line("<0001> [] Text without speaker").unwrap();
    assert_eq!(entry_empty_sp.tag, "<0001>");
    assert_eq!(entry_empty_sp.speaker.as_deref(), Some(""));
    assert_eq!(entry_empty_sp.text, "Text without speaker");

    // 2. Unclosed bracket `[Tomoya Text`
    let entry_unclosed_sp = parse_translation_line("<0001> [Tomoya Text").unwrap();
    assert_eq!(entry_unclosed_sp.speaker, None);
    assert_eq!(entry_unclosed_sp.text, "[Tomoya Text");

    // 3. Nested brackets inside speaker `[[Tomoya]]`
    let entry_nested_sp = parse_translation_line("<0001> [[Tomoya]] Text").unwrap();
    assert_eq!(entry_nested_sp.speaker.as_deref(), Some("[Tomoya"));
    assert_eq!(entry_nested_sp.text, "] Text");

    // 4. Multiple speaker brackets `<0001> [Tomoya] [Nagisa] Text`
    let entry_multi_sp = parse_translation_line("<0001> [Tomoya] [Nagisa] Text").unwrap();
    assert_eq!(entry_multi_sp.speaker.as_deref(), Some("Tomoya"));
    assert_eq!(entry_multi_sp.text, "[Nagisa] Text");

    // 5. Engine speaker tag with nested braces: `\{\m{B}}`, `\{\l{A}}`, `\{\m{B} & Sunohara}`
    let entry_eng_b = parse_translation_line(r"<0001> \{\m{B}} Hello!").unwrap();
    assert_eq!(entry_eng_b.speaker.as_deref(), Some("Tomoya"));
    assert_eq!(entry_eng_b.original_speaker_tag.as_deref(), Some(r"\{\m{B}}"));
    assert_eq!(entry_eng_b.text, "Hello!");

    let entry_eng_partner = parse_translation_line(r"<0002> \{\l{A}} Partner voice").unwrap();
    assert_eq!(entry_eng_partner.speaker.as_deref(), Some("Partner"));
    assert_eq!(entry_eng_partner.original_speaker_tag.as_deref(), Some(r"\{\l{A}}"));
    assert_eq!(entry_eng_partner.text, "Partner voice");

    let entry_eng_combo = parse_translation_line(r"<0003> \{\m{B} & Sunohara} Combined!").unwrap();
    assert_eq!(entry_eng_combo.speaker.as_deref(), Some("Tomoya & Sunohara"));
    assert_eq!(entry_eng_combo.original_speaker_tag.as_deref(), Some(r"\{\m{B} & Sunohara}"));
    assert_eq!(entry_eng_combo.text, "Combined!");

    // 7. Directly test extract_speaker_tag on invalid and deep tags
    assert_eq!(extract_speaker_tag("Not a tag"), None);
    assert_eq!(extract_speaker_tag(r"\{unclosed"), None);
    let (tag_extracted, len_extracted) = extract_speaker_tag(r"\{\m{B}} rest").unwrap();
    assert_eq!(tag_extracted, r"\{\m{B}}");
    assert_eq!(len_extracted, 8);

    // 8. Directly test parse_translation_file on multi-line text
    let multi_content = "\
# Comment header
<0001> [Tomoya] Line 1
<0002> [Nagisa] Line 2
";
    let entries = parse_translation_file(multi_content);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].tag, "<0001>");
    assert_eq!(entries[1].tag, "<0002>");
}

#[test]
fn test_adversarial_placeholders_and_braces() {
    // 1. Standard A, B, C placeholders
    let input = "Hello {A}, meet {B} and {C}.";
    let eng = placeholders_to_engine(input);
    assert_eq!(eng, r"Hello \l{A}, meet \l{B} and \l{C}.");
    assert_eq!(placeholders_to_human(&eng), input);

    // 2. Non-standard braces `{D}`, `{0}`, `{custom}`, `{{A}}`
    let complex_braces = "Option {1}: {D} and {{A}} and {custom_var}";
    let eng_complex = placeholders_to_engine(complex_braces);
    assert_eq!(eng_complex, r"Option {1}: {D} and {\l{A}} and {custom_var}");
    let human_restored = placeholders_to_human(&eng_complex);
    assert_eq!(human_restored, complex_braces);

    // 3. Repeated placeholders
    let repeated = "{A} {A} {A} {B} {B} {C}";
    let eng_rep = placeholders_to_engine(repeated);
    assert_eq!(eng_rep, r"\l{A} \l{A} \l{A} \l{B} \l{B} \l{C}");
    assert_eq!(placeholders_to_human(&eng_rep), repeated);
}

#[test]
fn test_adversarial_all_cast_speaker_labels() {
    let cast_mappings = [
        ("Tomoya", r"\{\m{B}}"),
        ("Partner", r"\{\l{A}}"),
        ("Character B", r"\{\l{B}}"),
        ("Character C", r"\{\l{C}}"),
        ("Nagisa", r"\{渚}"),
        ("Furukawa", r"\{古河}"),
        ("Akio", r"\{秋生}"),
        ("Sanae", r"\{早苗}"),
        ("Sunohara", r"\{春原}"),
        ("Mei", r"\{芽衣}"),
        ("Kyou", r"\{杏}"),
        ("Ryou", r"\{椋}"),
        ("Tomoyo", r"\{智代}"),
        ("Kotomi", r"\{ことみ}"),
        ("Fuko", r"\{風子}"),
        ("Ibuki", r"\{伊吹}"),
        ("Kouko", r"\{公子}"),
        ("Misae", r"\{美佐枝}"),
        ("Yoshino", r"\{芳野}"),
        ("Yukine", r"\{有紀寧}"),
        ("Kappei", r"\{勝平}"),
        ("Yukimura", r"\{幸村}"),
        ("Ushio", r"\{汐}"),
        ("Shima", r"\{志麻}"),
        ("Nishina", r"\{仁科}"),
        ("Sugisaka", r"\{杉坂}"),
        ("Mitsui", r"\{三井}"),
        ("Botan", r"\{ボタン}"),
        ("Girl", r"\{女の子}"),
        ("Boy", r"\{男の子}"),
        ("Child", r"\{子供}"),
        ("Teacher", r"\{先生}"),
        ("Voice", r"\{声}"),
        ("Male", r"\{男性}"),
        ("Female", r"\{女性}"),
        ("Student", r"\{生徒}"),
        ("???", r"\{？？}"),
    ];

    for (label, tag) in &cast_mappings {
        let generated_tag = speaker_label_to_tag(label);
        assert_eq!(&generated_tag, tag, "Label {label} generated tag mismatch");
        let decoded_label = tag_to_speaker_label(tag);
        assert_eq!(&decoded_label, label, "Tag {tag} decoded label mismatch");
    }
}

#[test]
fn test_adversarial_lenticular_bracket_codecs() {
    // 1. Truncated byte slices
    assert_eq!(decode_speaker_bytes(&[]), None);
    assert_eq!(decode_speaker_bytes(&[0x81]), None);
    assert_eq!(decode_speaker_bytes(&[0x81, 0x79]), None);
    assert_eq!(decode_speaker_bytes(&[0x81, 0x79, 0x82]), None);

    // 2. Unclosed lenticular brackets
    let unclosed = vec![0x81, 0x79, 0x82, 0x60, 0x82, 0x61]; // missing 0x81 0x7A
    assert_eq!(decode_speaker_bytes(&unclosed), None);

    // 3. Empty lenticular brackets 【】 -> `\{}`
    let empty_lenticular = vec![0x81, 0x79, 0x81, 0x7A];
    let (decoded_empty, len) = decode_speaker_bytes(&empty_lenticular).unwrap();
    assert_eq!(len, 4);
    assert_eq!(decoded_empty, r"\{}");

    // 4. All special engine tags
    let test_tags = [
        r"\{\m{B}}",
        r"\{\l{A}}",
        r"\{\l{B}}",
        r"\{\l{C}}",
        r"\{渚}",
        r"\{古河}",
        r"\{Tomoya}",
    ];

    for tag in &test_tags {
        let encoded = encode_speaker_tag(tag);
        assert_eq!(&encoded[0..2], &LENTICULAR_OPEN_BYTES);
        assert_eq!(&encoded[encoded.len() - 2..], &LENTICULAR_CLOSE_BYTES);
        let (decoded, consumed) = decode_speaker_bytes(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());
        assert_eq!(&decoded, tag);
    }
}

#[test]
fn test_adversarial_import_translation_into_utf_stress() {
    let template = "\
#file 'SEEN0414.TXT'\r\n\
#resource 'SEEN0414.utf'\r\n\
\r\n\
# This is a comment\r\n\
<0000> 4月14日(月)\r\n\
<0001> \\{\\m{B}}坂道を登っていく。\r\n\
<0002> \\{渚}この学校は好きですか？\r\n\
<0003> \\{古河}また明日。\r\n\
# End of file\r\n";

    // Translation with:
    // - Translated <0000>, <0001>, <0002>
    // - Missing <0003> (should keep original template line)
    // - Extra <9999> (should be safely ignored)
    // - Out of order entries
    let trans = "\
# Translation header\r\n\
<0002> [Nagisa] Do you like this school?\r\n\
<9999> [Extra] Unused line\r\n\
<0000> April 14 (Mon.)\r\n\
<0001> [Tomoya] Walking up the hill.\r\n";

    let (merged, count) = import_translation_into_utf(template, trans).unwrap();
    assert_eq!(count, 3, "Exactly 3 matching lines replaced");

    // Header preserved
    assert!(merged.starts_with("#file 'SEEN0414.TXT'"));
    assert!(merged.contains("# This is a comment"));
    assert!(merged.contains("# End of file"));

    // Translated lines injected correctly
    assert!(merged.contains("<0000> April 14 (Mon.)"));
    assert!(merged.contains(r"<0001> \{\m{B}}Walking up the hill."));
    assert!(merged.contains(r"<0002> \{渚}Do you like this school?"));

    // Untranslated line kept intact
    assert!(merged.contains(r"<0003> \{古河}また明日。"));

    // Extra line NOT injected
    assert!(!merged.contains("Unused line"));
}

#[test]
fn test_adversarial_normalize_punctuation_and_thai_spaces() {
    let mixed_punct = "Hello! Are you okay? Yes, I'm here: (test; 1-2).";
    let norm = normalize_punctuation(mixed_punct);
    assert_eq!(norm, "Hello！ Are you okay？ Yes， I'm here： （test； 1―2）．");

    // Thai single space collapse
    let thai_spaced = "ก า ร ท ด ส อ บ";
    let collapsed = collapse_thai_spaces(thai_spaced);
    assert_eq!(collapsed, "การทดสอบ");

    // Non-Thai spaces must NOT be collapsed
    let english_spaced = "T e s t S p a c e";
    assert_eq!(collapse_thai_spaces(english_spaced), english_spaced);
}

// ============================================================================
// 4. RANDOMIZED FUZZING & CORRUPTION HARNESS
// ============================================================================

/// Deterministic Linear Congruential Generator for reproducible fuzzing.
struct LcgRng {
    state: u64,
}

impl LcgRng {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.state >> 32) as u32
    }

    fn next_range(&mut self, min: u32, max: u32) -> u32 {
        min + (self.next_u32() % (max - min + 1))
    }
}

#[test]
fn test_fuzz_decode_gaiji_arbitrary_byte_streams() {
    let mut rng = LcgRng::new(0xDEADBEEFCAFE);

    for _ in 0..500 {
        let len = rng.next_range(1, 512) as usize;
        let mut bytes = Vec::with_capacity(len);
        for _ in 0..len {
            bytes.push(rng.next_range(0, 255) as u8);
        }

        // Must never panic or crash on arbitrary random byte streams
        let decoded = decode_gaiji_to_text(&bytes);
        let _ = decoded.len();
    }
}

#[test]
fn test_fuzz_decompose_thai_arbitrary_unicode_streams() {
    let thai_char_pool = [
        'ก', 'ข', 'ค', 'ง', 'จ', 'ฉ', 'ช', 'ซ', 'ญ', 'ด', 'ต', 'ถ', 'ท', 'น',
        'บ', 'ป', 'ผ', 'ฝ', 'พ', 'ฟ', 'ภ', 'ม', 'ย', 'ร', 'ล', 'ว', 'ศ', 'ษ', 'ส', 'ห', 'ฬ', 'อ', 'ฮ',
        '\u{0E30}', '\u{0E31}', '\u{0E32}', '\u{0E33}', '\u{0E34}', '\u{0E35}', '\u{0E36}', '\u{0E37}',
        '\u{0E38}', '\u{0E39}', '\u{0E3A}', '\u{0E40}', '\u{0E41}', '\u{0E42}', '\u{0E43}', '\u{0E44}',
        '\u{0E47}', '\u{0E48}', '\u{0E49}', '\u{0E4A}', '\u{0E4B}', '\u{0E4C}', '\u{0E4D}', '\u{0E4E}',
        ' ', '{', '}', '[', ']', '<', '>', '\\', '/', 'A', '1', '\n', '\r',
    ];

    let mut rng = LcgRng::new(0x1337C0DE);

    for _ in 0..500 {
        let len = rng.next_range(1, 200) as usize;
        let mut sample = String::with_capacity(len);
        for _ in 0..len {
            let idx = rng.next_range(0, thai_char_pool.len() as u32 - 1) as usize;
            sample.push(thai_char_pool[idx]);
        }

        // Must never panic or crash
        let decomp = decompose_sara_am(&sample);
        let recomp = compose_sara_am(&decomp);
        let _ = decomp.len();
        let _ = recomp.len();

        let clusters = segment_thai_clusters(&decomp);
        let _ = clusters.len();

        let encoded = encode_text_to_gaiji(&sample);
        let _ = encoded.len();
    }
}

#[test]
fn test_fuzz_translation_parser_arbitrary_lines() {
    let fragments = [
        "<0001>", "<>", "<invalid", "0002>", "<SEEN_9999>",
        "[Tomoya]", "[]", "[Nagisa", "[[Mei]]", "[Tomoya] [Nagisa]",
        r"\{\m{B}}", r"\{\l{A}}", r"\{渚}", r"\{custom}", r"\{\invalid",
        "Hello world!", "ภาษาไทย", "{A}", "{B}", "{C}", "{D}", "{{A}}",
        "\"Quoted text\"", "Line \r\n break", "   \t   ", "# comment",
    ];

    let mut rng = LcgRng::new(0xFEEDFACE);

    for _ in 0..1000 {
        let num_frags = rng.next_range(1, 6) as usize;
        let mut line = String::new();
        for _ in 0..num_frags {
            let idx = rng.next_range(0, fragments.len() as u32 - 1) as usize;
            line.push_str(fragments[idx]);
            line.push(' ');
        }

        // Parsing should never panic
        let res = parse_translation_line(&line);
        if let Some(entry) = res {
            let formatted = entry.to_line_string();
            let _ = formatted.len();
            let eng = entry.engine_text();
            let _ = eng.len();
        }
    }
}

#[test]
fn test_investigate_unmapped_cluster_and_em_dash() {
    // 1. Check EM DASH U+2014 behavior
    let em_dash_str = "ดึงสติกลับมาได้แล้ว—!";
    let encoded_em = encode_text_to_gaiji(em_dash_str);
    let decoded_em = decode_gaiji_to_text(&encoded_em);
    println!("EM DASH original: {:?}", em_dash_str);
    println!("EM DASH decoded : {:?}", decoded_em);

    // 2. Check unmapped cluster behavior: ดั๊ม
    let unmapped_cluster = "ดั๊ม";
    let encoded_unmapped = encode_text_to_gaiji(unmapped_cluster);
    let decoded_unmapped = decode_gaiji_to_text(&encoded_unmapped);
    println!("Unmapped cluster original: {:?}", unmapped_cluster);
    println!("Unmapped cluster decoded : {:?}", decoded_unmapped);
}

