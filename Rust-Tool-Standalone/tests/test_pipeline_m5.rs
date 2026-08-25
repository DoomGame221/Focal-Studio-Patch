// ============================================================================
// test_pipeline_m5.rs - Comprehensive 5-Tier Verification Suite for Milestone 5
// CLANNAD Standalone Rust Toolchain: Unified CLI & 35-Scene Pipeline
// ============================================================================

use clannad_tool_standalone::archive::{
    format_scene_filename, parse_scene_id_from_filename, SeenArchive, TOC_ENTRY_COUNT,
};
use clannad_tool_standalone::compiler::{RealLiveHeader, COMPILER_VERSION_10002, HEADER_SIZE};
use clannad_tool_standalone::pipeline::{
    compile_all_to_archive, compile_all_to_dir, compile_scenario_with_translation,
    compile_scene_source, compile_scenes_batch, find_scene_template, find_scene_translation,
    is_protected_system_scene, patch_seen_archive, patch_seen_file, PipelineError,
    PROTECTED_SYSTEM_SCENE_IDS, THAI_SCENE_IDS,
};
use clannad_tool_standalone::pua::{decode_gaiji_to_text, encode_text_to_gaiji};
use clannad_tool_standalone::translation::{
    export_translation_file, import_translation_into_utf, parse_translation_file,
};

use std::fs;

// ============================================================================
// TIER 1: CORE FEATURE COVERAGE
// ============================================================================

#[test]
fn tier1_test_system_subroutine_hard_guard() {
    // Both SEEN0001 (Giant Swing) and SEEN9820 (Name insertion) must be protected
    assert!(is_protected_system_scene(1), "SEEN0001 must be protected");
    assert!(is_protected_system_scene(9820), "SEEN9820 must be protected");

    // All other system subroutines in manifest must be protected
    for &sys_id in &PROTECTED_SYSTEM_SCENE_IDS {
        assert!(
            is_protected_system_scene(sys_id),
            "System scene SEEN{:04} must be protected",
            sys_id
        );
    }

    // Regular Thai dialogue scenes must never be flagged as protected
    for &thai_id in &THAI_SCENE_IDS {
        assert!(
            !is_protected_system_scene(thai_id),
            "Dialogue scene SEEN{:04} must not be protected",
            thai_id
        );
    }
}

#[test]
fn tier1_test_thai_scene_manifest_complete() {
    assert_eq!(THAI_SCENE_IDS.len(), 35, "Must define exactly 35 Thai translated scenes");
    let mut set = std::collections::HashSet::new();
    for &id in &THAI_SCENE_IDS {
        assert!(id < TOC_ENTRY_COUNT as u32, "Scene ID {id} out of bounds");
        assert!(set.insert(id), "Duplicate scene ID in manifest: {id}");
    }
}

#[test]
fn tier1_test_compile_single_scene_pipeline() {
    let script = "\
#character '渚'
<0000> วันที่ ๑๔ เมษายน (จันทร์)
<0001> ทางลาดของเนินเขานั้นยาวและลาดเอียงอย่างอ่อนโยน
<0002> [Tomoya] (ไม่อยากไปโรงเรียนเลยแฮะ...)
<0003> [Nagisa] เธอชอบโรงเรียนนี้ไหมคะ?
";
    let binary = compile_scene_source(script, 414, false, false).expect("Compile SEEN0414 uncompressed");
    assert!(binary.len() > HEADER_SIZE);

    let header = RealLiveHeader::parse(&binary).expect("Parse header");
    assert_eq!(header.compiler_version, COMPILER_VERSION_10002);
    assert_eq!(header.kidoku_count, 4);

    // Compressed archive entry
    let entry = compile_scene_source(script, 414, false, true).expect("Compile SEEN0414 compressed");
    assert!(entry.len() >= 0x2C);
}

#[test]
fn tier1_test_compile_with_translation_injection() {
    let template = "\
#character '渚'
<0000> วันที่ ๑๔ เมษายน (จันทร์)
<0001> ทางลาดของเนินเขานั้นยาวและลาดเอียงอย่างอ่อนโยน
<0002> [Tomoya] (ไม่อยากไปโรงเรียนเลยแฮะ...)
<0003> [Nagisa] Original line
";

    let translation = "\
# SEEN0414 Translation
<0000> วันที่ ๑๔ เมษายน (จันทร์)
<0001> ทางลาดของเนินเขานั้นยาวและลาดเอียงอย่างอ่อนโยน
<0002> [Tomoya] (ไม่อยากไปโรงเรียนเลยแฮะ...)
<0003> [Nagisa] คุณชอบโรงเรียนนี้ไหมคะ?
";

    let binary = compile_scenario_with_translation(template, Some(translation), 414, false)
        .expect("Compile with translation");
    assert!(binary.len() > HEADER_SIZE);

    // Verify Gaiji contains translated text
    let body = &binary[HEADER_SIZE..];
    let encoded_sample = encode_text_to_gaiji("คุณชอบโรงเรียนนี้ไหมคะ?");
    assert!(body.windows(encoded_sample.len()).any(|w| w == encoded_sample.as_slice()));
}

// ============================================================================
// TIER 2: BOUNDARY & CORNER CASES
// ============================================================================

#[test]
fn tier2_test_system_scene_rejection_in_compiler() {
    let dummy = "<0000> Attempting to overwrite SEEN0001";
    let res1 = compile_scene_source(dummy, 1, false, false);
    assert!(matches!(res1, Err(PipelineError::ProtectedScene(1))));

    let res9820 = compile_scene_source(dummy, 9820, false, false);
    assert!(matches!(res9820, Err(PipelineError::ProtectedScene(9820))));

    let res9032 = compile_scenario_with_translation(dummy, None, 9032, false);
    assert!(matches!(res9032, Err(PipelineError::ProtectedScene(9032))));
}

#[test]
fn tier2_test_compile_minimal_and_large_scenes() {
    // Minimal single line
    let min_script = "<0000> สวัสดี";
    let min_bin = compile_scene_source(min_script, 414, false, false).unwrap();
    assert!(min_bin.len() > HEADER_SIZE);

    // Large 200 lines
    let mut large_script = String::new();
    for i in 0..200 {
        large_script.push_str(&format!("<{:04}> [Nagisa] ข้อความทดสอบที่ {}\n", i, i));
    }
    let large_bin = compile_scene_source(&large_script, 414, false, false).unwrap();
    let header = RealLiveHeader::parse(&large_bin).unwrap();
    assert_eq!(header.kidoku_count, 200);
}

// ============================================================================
// TIER 3: PAIRWISE COMBINATIONS
// ============================================================================

#[test]
fn tier3_test_compile_compress_and_extract_roundtrip() {
    let script = "\
#character '朋也'
#character '渚'
<0000> [Tomoya] วันนี้เป็นวันที่ดีมาก
<0001> [Nagisa] ใช่ค่ะ มีความสุขจังเลย
";

    // Standard mode
    let comp_entry = compile_scene_source(script, 415, false, true).unwrap();
    let mut arc = SeenArchive::new();
    arc.insert_scene(415, comp_entry);
    let extracted = arc.extract_scene(415, false).expect("Extract standard");
    assert!(extracted.len() > HEADER_SIZE);

    // CFV mode
    let comp_entry_cfv = compile_scene_source(script, 415, true, true).unwrap();
    let mut arc_cfv = SeenArchive::new();
    arc_cfv.insert_scene(415, comp_entry_cfv);
    let extracted_cfv = arc_cfv.extract_scene(415, true).expect("Extract CFV");
    assert_eq!(extracted_cfv, extracted);
}

// ============================================================================
// TIER 4: REAL-WORLD APPLICATION SCENARIOS
// ============================================================================

#[test]
fn tier4_test_in_memory_full_patch_seen_archive_preserves_system_scenes() {
    // 1. Construct base Seen.txt archive with original scenes:
    //    - SEEN0001 (Giant Swing - System)
    //    - SEEN9820 (Player name - System)
    //    - SEEN0414 (Old Nagisa intro)
    //    - SEEN0415 (Old dialogue)
    let mut base_arc = SeenArchive::new();

    let mut header = vec![0u8; 0x1D0];
    header[0..4].copy_from_slice(&0x1D0u32.to_le_bytes());
    header[4..8].copy_from_slice(&10002u32.to_le_bytes());

    let s1_bytecode = b"ORIGINAL_SEEN0001_GIANT_SWING_SYSTEM_BYTECODE_DO_NOT_TOUCH";
    let s9820_bytecode = b"ORIGINAL_SEEN9820_NAME_INSERTION_SYSTEM_BYTECODE_DO_NOT_TOUCH";
    let s414_bytecode = b"OLD_JAPANESE_SEEN0414_SCENARIO";

    base_arc.put_scene(1, &header, s1_bytecode, false).unwrap();
    base_arc.put_scene(9820, &header, s9820_bytecode, false).unwrap();
    base_arc.put_scene(414, &header, s414_bytecode, false).unwrap();

    let original_archive_bytes = base_arc.write_memory(true);

    // 2. Prepare patch batch including illegal attempt on 1 & 9820, plus real Thai 414 & 415
    let patch_scripts = [
        (1, "<0000> Illegal overwrite of SEEN0001"),
        (9820, "<0000> Illegal overwrite of SEEN9820"),
        (414, "<0000> วันที่ ๑๔ เมษายน (จันทร์)\n<0001> [Nagisa] สวัสดีค่ะ"),
        (415, "<0000> [Tomoya] บทสนทนาฉาก 415"),
    ];

    // 3. Run in-memory patching pipeline
    let patched_archive_bytes = patch_seen_archive(&original_archive_bytes, &patch_scripts, false)
        .expect("Run patch_seen_archive");

    // 4. Verify resulting archive
    let loaded = SeenArchive::open_memory(&patched_archive_bytes).expect("Open patched archive");

    // System scenes must be 100% preserved
    let s1_ext = loaded.extract_scene(1, false).unwrap();
    assert!(s1_ext.windows(s1_bytecode.len()).any(|w| w == s1_bytecode));

    let s9820_ext = loaded.extract_scene(9820, false).unwrap();
    assert!(s9820_ext.windows(s9820_bytecode.len()).any(|w| w == s9820_bytecode));

    // Dialogue scenes must be compiled
    let s414_ext = loaded.extract_scene(414, false).unwrap();
    assert_ne!(&s414_ext[HEADER_SIZE..], s414_bytecode);
    let s414_header = RealLiveHeader::parse(&s414_ext).unwrap();
    assert_eq!(s414_header.kidoku_count, 2);

    let s415_ext = loaded.extract_scene(415, false).unwrap();
    let s415_header = RealLiveHeader::parse(&s415_ext).unwrap();
    assert_eq!(s415_header.kidoku_count, 1);
}

#[test]
fn tier4_test_batch_compile_all_35_scenes_end_to_end() {
    let mut scene_inputs = Vec::with_capacity(35);
    for &id in &THAI_SCENE_IDS {
        scene_inputs.push((
            id,
            format!(
                "<0000> วันที่ ๑๔ เมษายน สำหรับฉาก SEEN{:04}\n<0001> [Nagisa] ยินดีต้อนรับสู่ CLANNAD ภาษาไทย",
                id
            ),
        ));
    }

    let compiled_batch = compile_scenes_batch(&scene_inputs, false).expect("Batch compile 35 scenes");
    assert_eq!(compiled_batch.len(), 35);

    let mut arc = SeenArchive::new();
    for (id, binary) in &compiled_batch {
        assert!(binary.len() > HEADER_SIZE);
        let header = RealLiveHeader::parse(binary).unwrap();
        assert_eq!(header.kidoku_count, 2);

        let h_bytes = &binary[..HEADER_SIZE];
        let body = &binary[HEADER_SIZE..];
        arc.put_scene(*id, h_bytes, body, false).unwrap();
    }

    assert_eq!(arc.len(), 35);
    let packed = arc.write_memory(true);
    let loaded = SeenArchive::open_memory(&packed).unwrap();
    assert_eq!(loaded.len(), 35);

    for &id in &THAI_SCENE_IDS {
        assert!(loaded.contains_scene(id));
        let extracted = loaded.extract_scene(id, false).unwrap();
        assert!(extracted.len() > HEADER_SIZE);
    }
}

#[test]
fn tier4_test_compile_all_to_dir_and_archive_filesystem() {
    let temp_dir = tempfile::tempdir().unwrap();
    let template_dir = temp_dir.path().join("templates");
    let trans_dir = temp_dir.path().join("trans");
    let output_dir = temp_dir.path().join("out_scenes");
    let output_arc_path = temp_dir.path().join("Seen_Patched.txt");

    fs::create_dir_all(&template_dir).unwrap();
    fs::create_dir_all(&trans_dir).unwrap();

    // Create 3 sample template and translation files (414, 415, 1001)
    for &id in &[414, 415, 1001] {
        let tpl_path = template_dir.join(format!("SEEN{:04}.utf", id));
        fs::write(
            &tpl_path,
            format!("<0000> Old line 0 for {}\n<0001> Old line 1 for {}\n", id, id),
        )
        .unwrap();

        let trans_path = trans_dir.join(format!("SEEN{:04}_trans.txt", id));
        fs::write(
            &trans_path,
            format!(
                "<0000> ข้อความแปลที่ 0 สำหรับฉาก {}\n<0001> ข้อความแปลที่ 1 สำหรับฉาก {}\n",
                id, id
            ),
        )
        .unwrap();
    }

    // 1. Test compile_all_to_dir
    let count_dir = compile_all_to_dir(&template_dir, Some(&trans_dir), &output_dir, false, true)
        .expect("compile_all_to_dir");
    assert_eq!(count_dir, 3);
    assert!(output_dir.join("SEEN0414.TXT").is_file());
    assert!(output_dir.join("SEEN0415.TXT").is_file());
    assert!(output_dir.join("SEEN1001.TXT").is_file());

    // 2. Test compile_all_to_archive
    let count_arc = compile_all_to_archive(
        &template_dir,
        Some(&trans_dir),
        None,
        &output_arc_path,
        false,
    )
    .expect("compile_all_to_archive");
    assert_eq!(count_arc, 3);
    assert!(output_arc_path.is_file());

    let arc = SeenArchive::open_file(&output_arc_path).unwrap();
    assert_eq!(arc.len(), 3);
    assert!(arc.contains_scene(414));
    assert!(arc.contains_scene(415));
    assert!(arc.contains_scene(1001));
}

// ============================================================================
// TIER 5: ADVERSARIAL COVERAGE HARDENING
// ============================================================================

#[test]
fn tier5_test_adversarial_error_propagation_in_pipeline() {
    let syntax_err_script = "<0000> SYNTAX_ERROR invalid tokens";
    assert!(compile_scene_source(syntax_err_script, 414, false, false).is_err());

    let unclosed_quote_script = "<0000> UNCLOSED_QUOTE \"unterminated";
    assert!(compile_scene_source(unclosed_quote_script, 414, false, false).is_err());

    let undef_label_script = "<0000> UNDEFINED_LABEL goto @missing";
    assert!(compile_scene_source(undef_label_script, 414, false, false).is_err());
}

#[test]
fn tier5_test_adversarial_50_rapid_in_memory_patch_cycles() {
    let mut arc = SeenArchive::new();
    let header = vec![0u8; 0x1D0];
    arc.put_scene(1, &header, b"SEEN0001 protected", false).unwrap();
    arc.put_scene(414, &header, b"initial 414", false).unwrap();

    let mut current_bytes = arc.write_memory(true);

    for cycle in 0..50 {
        let script = format!("<0000> [Nagisa] ข้อความรอบที่ {}\n", cycle);
        let patch = [(414, script.as_str())];
        current_bytes = patch_seen_archive(&current_bytes, &patch, false)
            .unwrap_or_else(|e| panic!("Cycle {cycle} failed: {e}"));

        let loaded = SeenArchive::open_memory(&current_bytes).unwrap();
        assert!(loaded.contains_scene(1));
        assert!(loaded.contains_scene(414));
    }
}
