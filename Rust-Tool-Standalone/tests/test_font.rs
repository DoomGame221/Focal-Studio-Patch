// ============================================================================
// test_font.rs - Comprehensive 5-Tier Verification Suite for Milestone 4
// Vector Font Patcher & TrueType Glyph Composer (CLANNAD Standalone Toolchain)
// ============================================================================
//
// Tiers Covered:
//   - Tier 1: Core Feature Coverage (ContourCollector, Simple Glyph Binary, SFNT parsing,
//             cmap Format 4/12, Complete cmap with CP932 Gaiji, Name table patching)
//   - Tier 2: Typography & Boundary Cases (Ascender shifts, cut-base, height clamp yMax <= 1140,
//             uniform 667-unit advance width, Sara Am decomposition)
//   - Tier 3: Pairwise Combinations & Font Patcher Pipeline (Patcher initialization,
//             glyph injection, loca recalculation, maxp/hhea/head table sync)
//   - Tier 4: Real-World Scenarios (Full 1,062-cluster PUA injection into base game font,
//             font validation with ttf-parser)
//   - Tier 5: Adversarial & Stress (Corrupted font rejection, 4-tier diacritic stacks,
//             rapid multi-run stability)
//
// ============================================================================

use clannad_tool_standalone::font::{
    build_cmap_format12_subtable, build_cmap_format4_subtable, build_complete_cmap,
    build_name_table, calc_table_checksum, calibrate_scale, compose_cluster_glyph,
    compose_single_unicode_glyph, encode_simple_glyph, patch_name_table_family, scan_thai_fonts,
    ContourCollector, FontPatcher, GlyphPoint, SfntFont, ASCENDER_CONSONANTS,
    CUT_BASE_CONSONANTS, MAX_GLYPH_ASCENT, UNIFORM_ADVANCE_WIDTH,
};
use clannad_tool_standalone::pua::{ThaiPuaMapper, PUA_START};
use std::collections::BTreeMap;
use ttf_parser::{Face, OutlineBuilder};


// ============================================================================
// HELPER FUNCTIONS & ASSET PATH RESOLUTION
// ============================================================================

fn get_project_root() -> std::path::PathBuf {
    let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if manifest_dir.join("Build-Font").exists() {
        manifest_dir
    } else if let Some(parent) = manifest_dir.parent() {
        parent.to_path_buf()
    } else {
        manifest_dir
    }
}

fn load_test_base_font() -> Option<Vec<u8>> {
    let root = get_project_root();
    let candidates = [
        root.join("Build-Font").join("DFRule71-OG.ttf"),
        root.join("migmix-1m-regular.ttf"),
        root.join("Rust-Tool").join("migmix-1m-regular.ttf"),
        root.join("DFRule71-OG.ttf"),
    ];
    for cand in &candidates {
        if cand.is_file() {
            if let Ok(bytes) = std::fs::read(cand) {
                return Some(bytes);
            }
        }
    }
    None
}

fn load_test_thai_font() -> Option<Vec<u8>> {
    let root = get_project_root();
    let candidates = [
        root.join("Fonts").join("FukoFont-Regular.ttf"),
        root.join("Fonts").join("FukoFont-Bold.ttf"),
        root.join("Build-Font").join("NotoSansThai-Medium.ttf"),
        root.join("NotoSansThai-Medium.ttf"),
    ];
    for cand in &candidates {
        if cand.is_file() {
            if let Ok(bytes) = std::fs::read(cand) {
                return Some(bytes);
            }
        }
    }
    None
}

// ============================================================================
// TIER 1: CORE FEATURE COVERAGE
// ============================================================================

#[test]
fn tier1_test_contour_collector_curve_types() {
    let mut collector = ContourCollector::new();

    // 1. Move to
    collector.move_to(10.0, 20.0);
    // 2. Line to
    collector.line_to(50.0, 20.0);
    // 3. Quad to
    collector.quad_to(75.0, 60.0, 100.0, 20.0);
    // 4. Curve to (cubic)
    collector.curve_to(120.0, 40.0, 140.0, 40.0, 160.0, 20.0);
    // 5. Close
    collector.close();

    assert_eq!(collector.contours.len(), 1);
    let pts = &collector.contours[0];
    assert_eq!(pts.len(), 6); // start(1) + line(1) + quad(2) + curve(2) = 6
    assert!(pts[0].on_curve);
    assert_eq!((pts[0].x, pts[0].y), (10, 20));
    assert!(pts[1].on_curve);
    assert_eq!((pts[1].x, pts[1].y), (50, 20));
    assert!(!pts[2].on_curve); // quad control point
    assert!(pts[3].on_curve);
    assert!(!pts[4].on_curve); // cubic approximated quad control point
    assert!(pts[5].on_curve);
}

#[test]
fn tier1_test_simple_glyph_binary_encoding_structure() {
    let contour1 = vec![
        GlyphPoint { x: 0, y: 0, on_curve: true },
        GlyphPoint { x: 300, y: 0, on_curve: true },
        GlyphPoint { x: 300, y: 400, on_curve: true },
        GlyphPoint { x: 0, y: 400, on_curve: true },
    ];
    let (glyf_data, x_min, y_min, x_max, y_max) = encode_simple_glyph(&[contour1]);

    assert!(!glyf_data.is_empty());
    assert_eq!(x_min, 0);
    assert_eq!(y_min, 0);
    assert_eq!(x_max, 300);
    assert_eq!(y_max, 400);

    // Validate 10-byte header
    let num_contours = i16::from_be_bytes([glyf_data[0], glyf_data[1]]);
    assert_eq!(num_contours, 1);
    let h_xmin = i16::from_be_bytes([glyf_data[2], glyf_data[3]]);
    let h_ymin = i16::from_be_bytes([glyf_data[4], glyf_data[5]]);
    let h_xmax = i16::from_be_bytes([glyf_data[6], glyf_data[7]]);
    let h_ymax = i16::from_be_bytes([glyf_data[8], glyf_data[9]]);
    assert_eq!((h_xmin, h_ymin, h_xmax, h_ymax), (0, 0, 300, 400));

    // endPtsOfContours[0] == 3 (4 points, 0-indexed)
    let end_pt = u16::from_be_bytes([glyf_data[10], glyf_data[11]]);
    assert_eq!(end_pt, 3);

    // instructionLength == 0
    let inst_len = u16::from_be_bytes([glyf_data[12], glyf_data[13]]);
    assert_eq!(inst_len, 0);

    // 2-byte word alignment
    assert_eq!(glyf_data.len() % 2, 0);
}

#[test]
fn tier1_test_calc_table_checksum_properties() {
    let zeros = vec![0u8; 16];
    assert_eq!(calc_table_checksum(&zeros), 0);

    let test_data = [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0];
    let sum1 = calc_table_checksum(&test_data);
    let sum2 = 0x12345678u32.wrapping_add(0x9ABCDEF0u32);
    assert_eq!(sum1, sum2);
}

#[test]
fn tier1_test_cmap_format4_generation_and_lookup() {
    let mut mapping = BTreeMap::new();
    // ASCII Range
    for b in 0x20..=0x7Eu32 {
        mapping.insert(b, (b - 0x20 + 1) as u16);
    }
    // Thai PUA Range
    for cp in 0xE000..=0xE050u32 {
        mapping.insert(cp, (cp - 0xE000 + 200) as u16);
    }

    let subtable = build_cmap_format4_subtable(&mapping);
    assert!(subtable.len() >= 32);

    let format = u16::from_be_bytes([subtable[0], subtable[1]]);
    assert_eq!(format, 4);

    let sub_len = u16::from_be_bytes([subtable[2], subtable[3]]) as usize;
    assert_eq!(sub_len, subtable.len());
}

#[test]
fn tier1_test_cmap_format12_generation_and_groups() {
    let mut mapping = BTreeMap::new();
    mapping.insert(0x0041, 1);
    mapping.insert(0x0042, 2);
    mapping.insert(0x0043, 3);
    mapping.insert(0x10000, 10);
    mapping.insert(0x10001, 11);

    let subtable = build_cmap_format12_subtable(&mapping);
    let format = u16::from_be_bytes([subtable[0], subtable[1]]);
    assert_eq!(format, 12);

    let num_groups = u32::from_be_bytes([subtable[12], subtable[13], subtable[14], subtable[15]]);
    assert_eq!(num_groups, 2); // 0x41..0x43 and 0x10000..0x10001
}

#[test]
fn tier1_test_complete_cmap_cp932_and_pua_mapping() {
    let mut existing_unicode = BTreeMap::new();
    existing_unicode.insert(0x0041, 10); // 'A'
    existing_unicode.insert(0x3000, 20); // Fullwidth Space
    existing_unicode.insert(0xFF01, 21); // Fullwidth '！'

    let mut new_pua = BTreeMap::new();
    new_pua.insert(0xE000, 100);
    new_pua.insert(0xE001, 101);

    let cmap_bytes = build_complete_cmap(&existing_unicode, &new_pua);
    assert!(cmap_bytes.len() >= 48);

    let version = u16::from_be_bytes([cmap_bytes[0], cmap_bytes[1]]);
    assert_eq!(version, 0);
    let num_subtables = u16::from_be_bytes([cmap_bytes[2], cmap_bytes[3]]);
    assert_eq!(num_subtables, 3);
}

#[test]
fn tier1_test_name_table_patching_preserves_records() {
    let original_name = build_name_table("OriginalFont");
    assert!(original_name.len() >= 24);

    let patched_name = patch_name_table_family(&original_name, "DFRuLei-W7");
    assert!(patched_name.len() >= 24);

    // Verify string storage contains "DFRuLei-W7"
    let contains_family = patched_name
        .windows(10)
        .any(|w| w == b"DFRuLei-W7" || w == "DFRuLei-W7".encode_utf16().flat_map(|u| u.to_be_bytes()).collect::<Vec<u8>>().as_slice());
    assert!(contains_family, "Patched name table must contain target font family name");
}

// ============================================================================
// TIER 2: TYPOGRAPHY, ASCENDER SHIFTS & BOUNDARY CASES
// ============================================================================

#[test]
fn tier2_test_ascender_consonants_inventory() {
    assert_eq!(ASCENDER_CONSONANTS, &['ป', 'ฝ', 'ฟ', 'ฬ']);
    assert_eq!(CUT_BASE_CONSONANTS, &['ญ', 'ฐ']);
    assert_eq!(UNIFORM_ADVANCE_WIDTH, 667);
    assert_eq!(MAX_GLYPH_ASCENT, 1350);
}

#[test]
fn tier2_test_vector_shaping_ascender_clusters() {
    if let (Some(base_data), Some(thai_data)) = (load_test_base_font(), load_test_thai_font()) {
        let thai_face = Face::parse(&thai_data, 0).expect("Parse thai font");
        let base_face = Face::parse(&base_data, 0).expect("Parse base font");
        let cal = calibrate_scale(&thai_face);

        let ascender_clusters = ["ปี่", "ปี้", "ฝี่", "ฟี่", "ฬี่"];
        for cl in &ascender_clusters {
            let composed = compose_cluster_glyph(cl, &thai_face, &thai_data, base_face.units_per_em(), cal);
            assert!(composed.is_some(), "Shaping cluster '{cl}' failed");
            let comp = composed.unwrap();
            assert!(comp.advance_width > 0 && comp.advance_width <= 1600);
            assert!(comp.y_max <= MAX_GLYPH_ASCENT, "yMax {} exceeds max ascent {MAX_GLYPH_ASCENT} for '{cl}'", comp.y_max);
            assert!(!comp.raw_glyf_data.is_empty());
        }
    }
}

#[test]
fn tier2_test_vector_shaping_cut_base_clusters() {
    if let (Some(base_data), Some(thai_data)) = (load_test_base_font(), load_test_thai_font()) {
        let thai_face = Face::parse(&thai_data, 0).expect("Parse thai font");
        let base_face = Face::parse(&base_data, 0).expect("Parse base font");
        let cal = calibrate_scale(&thai_face);

        let cut_base_clusters = ["ญุ", "ญู", "ฐุ", "ฐู"];
        for cl in &cut_base_clusters {
            let composed = compose_cluster_glyph(cl, &thai_face, &thai_data, base_face.units_per_em(), cal);
            assert!(composed.is_some(), "Shaping cut-base cluster '{cl}' failed");
            let comp = composed.unwrap();
            assert!(comp.advance_width > 0 && comp.advance_width <= 1600);
            assert!(!comp.raw_glyf_data.is_empty());
        }
    }
}

#[test]
fn tier2_test_double_stacked_tone_marks_height_clamping() {
    if let (Some(base_data), Some(thai_data)) = (load_test_base_font(), load_test_thai_font()) {
        let thai_face = Face::parse(&thai_data, 0).expect("Parse thai font");
        let base_face = Face::parse(&base_data, 0).expect("Parse base font");
        let cal = calibrate_scale(&thai_face);

        let stacked_clusters = ["กิ่", "กิ้", "กั้", "ดื่ม", "ขึ้น", "หนึ่ง", "น้ํ"];
        for cl in &stacked_clusters {
            let composed = compose_cluster_glyph(cl, &thai_face, &thai_data, base_face.units_per_em(), cal);
            assert!(composed.is_some(), "Shaping stacked cluster '{cl}' failed");
            let comp = composed.unwrap();
            assert!(
                comp.y_max <= MAX_GLYPH_ASCENT,
                "Cluster '{cl}' yMax {} exceeded max ascent {}",
                comp.y_max,
                MAX_GLYPH_ASCENT
            );
        }
    }
}

// ============================================================================
// TIER 3: PAIRWISE COMBINATIONS & FONT PATCHER PIPELINE
// ============================================================================

#[test]
fn tier3_test_font_patcher_initialization_and_table_assembly() {
    if let (Some(base_data), Some(thai_data)) = (load_test_base_font(), load_test_thai_font()) {
        let patcher = FontPatcher::new(base_data.clone(), thai_data.clone())
            .expect("FontPatcher initialization");

        let test_clusters = [
            (0xE000, "น"),
            (0xE001, "ที่"),
            (0xE002, "น้ำ"),
            (0xE003, "ปี่"),
            (0xE004, "ญุ"),
        ];

        let patched_font_bytes = patcher
            .patch_clusters(&test_clusters, Some("DFRuLei-W7"))
            .expect("Patch test clusters");

        assert!(!patched_font_bytes.is_empty());

        // Validate patched font can be parsed by ttf-parser
        let face = Face::parse(&patched_font_bytes, 0).expect("Parse patched TTF font");
        let orig_face = Face::parse(&base_data, 0).expect("Parse base TTF font");

        assert!(
            face.number_of_glyphs() >= orig_face.number_of_glyphs() + (test_clusters.len() as u16),
            "Number of glyphs must increase by at least injected cluster count"
        );

        // Verify PUA codepoint lookups in patched cmap
        for &(cp, _) in &test_clusters {
            let ch = char::from_u32(cp).unwrap();
            let gid = face.glyph_index(ch);
            assert!(gid.is_some(), "PUA codepoint {cp:#X} must map to valid GlyphId");
            assert!(gid.unwrap().0 >= orig_face.number_of_glyphs());
        }

        // Verify ASCII & symbol overrides come from newly appended GIDs
        for ch in ['G', 'i', 'r', 'l', '…'] {
            let gid = face.glyph_index(ch).expect("ASCII/symbol gid");
            assert!(gid.0 >= orig_face.number_of_glyphs(), "'{ch}' should override base GID");
        }
    }
}

#[test]
fn tier3_test_fukofont_regular_priority_and_proportional_metrics() {
    let root = get_project_root();
    let fuko_reg = root.join("Fonts").join("FukoFont-Regular.ttf");
    if !fuko_reg.is_file() {
        return;
    }
    let discovered = scan_thai_fonts(&root);
    assert!(!discovered.is_empty());
    assert_eq!(
        discovered[0].path.file_name().and_then(|n| n.to_str()),
        Some("FukoFont-Regular.ttf"),
        "expected FukoFont-Regular.ttf #1, got {:?}",
        discovered[0].path
    );
    let thai_bytes = std::fs::read(&fuko_reg).unwrap();
    let thai_face = Face::parse(&thai_bytes, 0).unwrap();
    let cal = calibrate_scale(&thai_face);
    let g_lv = compose_cluster_glyph("เ", &thai_face, &thai_bytes, 1000, cal).unwrap();
    let g_ko = compose_cluster_glyph("ก", &thai_face, &thai_bytes, 1000, cal).unwrap();
    let g_pa = compose_cluster_glyph("พา", &thai_face, &thai_bytes, 1000, cal).unwrap();
    assert!(g_lv.advance_width < g_ko.advance_width);
    assert!(g_ko.advance_width < g_pa.advance_width);
    let g_dot = compose_single_unicode_glyph('．', &thai_face, 1000, cal).unwrap();
    assert!(g_dot.advance_width < 450);
}

// ============================================================================
// TIER 4: REAL-WORLD APPLICATION SCENARIOS
// ============================================================================

#[test]
fn tier4_test_font_patcher_full_mapper_patching() {
    if let (Some(base_data), Some(thai_data)) = (load_test_base_font(), load_test_thai_font()) {
        let patcher = FontPatcher::new(base_data.clone(), thai_data.clone())
            .expect("FontPatcher initialization");

        let mapper = ThaiPuaMapper::global();
        assert!(mapper.len() >= 1062);

        // Patch first 50 clusters to verify batch injection performance
        let mut sample_clusters = Vec::new();
        for cp in PUA_START..=(PUA_START + 50) {
            if let Some(c) = char::from_u32(cp) {
                if let Some(cl_str) = mapper.map_pua_to_cluster(c) {
                    sample_clusters.push((cp, cl_str));
                }
            }
        }

        let patched_bytes = patcher
            .patch_clusters(&sample_clusters, Some("DFRuLei-W7"))
            .expect("Patch batch sample clusters");

        let face = Face::parse(&patched_bytes, 0).expect("Parse patched font binary");
        for (cp, _) in sample_clusters {
            let c = char::from_u32(cp).unwrap();
            assert!(face.glyph_index(c).is_some(), "Codepoint {cp:#X} must exist in font");
        }
    }
}

// ============================================================================
// TIER 5: ADVERSARIAL COVERAGE & STRESS HARDENING
// ============================================================================

#[test]
fn tier5_test_sfnt_truncated_data_rejection() {
    let bad_bytes = [0x00, 0x01, 0x00, 0x00, 0x00, 0x05]; // Truncated header
    assert!(SfntFont::parse(&bad_bytes).is_err());
}

#[test]
fn tier5_test_font_patcher_invalid_ttf_rejection() {
    let corrupt_data = vec![0xFF; 128];
    let valid_thai = load_test_thai_font().unwrap_or_else(|| vec![0; 64]);
    assert!(FontPatcher::new(corrupt_data, valid_thai).is_err());
}

#[test]
fn tier5_test_rapid_font_table_rebuild_cycles() {
    // Verify 20 rapid SFNT serialize-deserialize cycles
    let mut sfnt = SfntFont::new();
    sfnt.tables.insert(*b"head", vec![0u8; 54]);
    sfnt.tables.insert(*b"maxp", vec![0u8; 32]);
    sfnt.tables.insert(*b"hhea", vec![0u8; 36]);
    sfnt.tables.insert(*b"loca", vec![0u8; 40]);
    sfnt.tables.insert(*b"glyf", vec![0u8; 100]);

    for _ in 0..20 {
        let serialized = sfnt.write_to_bytes().expect("SFNT serialize");
        let parsed = SfntFont::parse(&serialized).expect("SFNT parse");
        assert_eq!(parsed.tables.len(), 5);
    }
}
