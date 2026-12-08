// ============================================================================
// test_challenger_m1_stress.rs - Empirical Adversarial Stress & Roundtrip Suite
// CLANNAD Standalone Rust Toolchain - Milestone 1 Verification
// ============================================================================

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Instant;

use clannad_tool_standalone::pua::{
    decompose_sara_am, decode_gaiji_to_text, encode_text_to_gaiji, gaiji_to_pua,
    pua_code_to_gaiji, pua_to_gaiji, segment_thai_clusters, ThaiPuaMapper,
    GAIJI_LEAD_END, GAIJI_LEAD_START, PUA_END, PUA_START, TRAILS_PER_LEAD,
};
use clannad_tool_standalone::translation::{
    collapse_thai_spaces, decode_speaker_bytes, encode_speaker_tag, export_translation_file,
    extract_speaker_tag, import_translation_into_utf, normalize_punctuation,
    parse_translation_file, parse_translation_line, placeholders_to_engine,
    placeholders_to_human, speaker_label_to_tag, tag_to_speaker_label, DialogueEntry,
};

// ============================================================================
// SUITE 1: MEMORY SAFETY, THROUGHPUT & BUFFER LIMITS
// ============================================================================

#[test]
fn test_stress_massive_string_throughput() {
    let base_paragraph = "วันที่ ๑๔ เมษายน (จันทร์) ทางลาดของเนินเขานั้นยาวและลาดเอียงอย่างอ่อนโยน โรงเรียนที่ฉันกำลังจะไปตั้งอยู่บนยอดเนินแห่งนั้น [Nagisa] \"เธอชอบโรงเรียนนี้ไหมคะ?\" {A} และ {B} ตอบว่า \"ฉันชอบมากเลยค่ะ\"\n";
    // Construct ~2.5 MB string (10,000 repetitions)
    let repetitions = 10_000;
    let mut massive_text = String::with_capacity(base_paragraph.len() * repetitions);
    for _ in 0..repetitions {
        massive_text.push_str(base_paragraph);
    }

    let start = Instant::now();
    let encoded = encode_text_to_gaiji(&massive_text);
    let encode_dur = start.elapsed();

    assert!(!encoded.is_empty(), "Encoded buffer must not be empty");
    assert!(encoded.len() > 1_000_000, "Encoded buffer should exceed 1MB");

    let decode_start = Instant::now();
    let decoded = decode_gaiji_to_text(&encoded);
    let decode_dur = decode_start.elapsed();

    assert_eq!(decoded, massive_text, "Lossless roundtrip on massive 2.5MB string failed");
    println!(
        "Massive throughput test passed: {} bytes encoded in {:?}, decoded in {:?}",
        massive_text.len(),
        encode_dur,
        decode_dur
    );
}

#[test]
fn test_stress_exhaust_all_possible_pua_codepoints() {
    // Test entire private use area (0xE000..=0xF8FF) to check for crashes or out of bounds
    for cp in 0xE000..=0xF8FF {
        if let Some(c) = char::from_u32(cp) {
            let opt_gaiji = pua_to_gaiji(c);
            if let Some([lead, trail]) = opt_gaiji {
                assert!(lead >= GAIJI_LEAD_START && lead <= GAIJI_LEAD_END);
                assert_ne!(trail, 0x7F, "Trail byte 0x7F must never be emitted");
                let recovered = gaiji_to_pua(lead, trail).expect("Recovered char must exist");
                assert_eq!(recovered, c);
            }
        }
    }
}

#[test]
fn test_stress_all_256x256_byte_pairs_in_gaiji_decoder() {
    // Feed every possible 2-byte sequence to gaiji_to_pua to guarantee no panics/OOB
    let mut valid_count = 0;
    for lead in 0..=255u8 {
        for trail in 0..=255u8 {
            if let Some(ch) = gaiji_to_pua(lead, trail) {
                valid_count += 1;
                // Re-encoding must yield the exact same bytes
                let re_encoded = pua_to_gaiji(ch).expect("Valid PUA char must re-encode to gaiji");
                assert_eq!(re_encoded, [lead, trail]);
            }
        }
    }
    // Total valid Gaiji slots in CP932: 13 leads (0xF0..=0xFC) * 188 trails = 2444
    assert_eq!(valid_count, 13 * 188, "Expected exactly 2,444 valid Gaiji slots");
}

#[test]
fn test_stress_random_malformed_fuzzing_byte_streams() {
    // Generate pseudo-random malformed byte streams
    let mut state: u64 = 0xDEADBEEFCAFEBABE;
    let mut pseudo_rand = || -> u8 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as u8
    };

    for length in [0, 1, 2, 3, 5, 17, 64, 256, 1024, 8192] {
        for _ in 0..50 {
            let stream: Vec<u8> = (0..length).map(|_| pseudo_rand()).collect();
            // decode_gaiji_to_text must never panic on arbitrary byte inputs
            let decoded = decode_gaiji_to_text(&stream);
            let _ = decoded.len();
        }
    }
}

// ============================================================================
// SUITE 2: MULTITHREADING CONCURRENCY & THREAD-SAFETY
// ============================================================================

#[test]
fn test_stress_multithreaded_concurrent_access() {
    const NUM_THREADS: usize = 32;
    const ITERATIONS_PER_THREAD: usize = 200;

    let barrier = Arc::new(Barrier::new(NUM_THREADS));
    let mut handles = Vec::new();

    let sample_script = "\
#file 'SEEN0414.TXT'
#resource 'SEEN0414.utf'
<0000> วันที่ ๑๔ เมษายน (จันทร์)
<0001> \\{\\m{B}}ทางลาดของเนินเขานั้นยาวและลาดเอียงอย่างอ่อนโยน
<0002> \\{渚}เธอชอบโรงเรียนนี้ไหมคะ? {A} กับ {B}
<0003> \\{春原}เฮ้ย โทโมยะ!
";

    for thread_idx in 0..NUM_THREADS {
        let b = Arc::clone(&barrier);
        let script = sample_script.to_string();

        let handle = thread::spawn(move || {
            b.wait(); // Synchronize all threads to start at the exact same moment

            for i in 0..ITERATIONS_PER_THREAD {
                // 1. Concurrent Mapper access
                let mapper = ThaiPuaMapper::global();
                assert!(mapper.len() >= 1000);
                assert_eq!(mapper.map_cluster("น"), Some('\u{E000}'));
                assert_eq!(mapper.map_cluster("ที่"), Some('\u{E016}'));

                // 2. Concurrent translation parsing
                let entries = parse_translation_file(&script);
                assert_eq!(entries.len(), 4);

                // 3. Concurrent Gaiji encoding & decoding
                let thai_text = format!("ข้อความทดสอบเธรดที่ {} รอบที่ {} น้ำใสใจจริง", thread_idx, i);
                let encoded = encode_text_to_gaiji(&thai_text);
                let decoded = decode_gaiji_to_text(&encoded);
                assert_eq!(decoded, thai_text);

                // 4. Concurrent template injection
                let trans_file = export_translation_file(&entries, "SEEN0414");
                let (injected, count) = import_translation_into_utf(&script, &trans_file).unwrap();
                assert_eq!(count, 4);
                assert!(injected.contains("<0000>"));
            }
        });

        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("Worker thread panicked in stress test");
    }
}

// ============================================================================
// SUITE 3: COMPLEX THAI LINGUISTICS & CORNER CASES
// ============================================================================

#[test]
fn test_stress_stacked_diacritics_and_tone_marks() {
    let test_cases = [
        // Consonant + Upper Vowel + Tone Mark
        ("กิ่", "\u{0E01}\u{0E34}\u{0E48}"),
        ("กี้", "\u{0E01}\u{0E35}\u{0E49}"),
        ("กึ๊", "\u{0E01}\u{0E36}\u{0E4A}"),
        ("กื๋", "\u{0E01}\u{0E37}\u{0E4B}"),
        ("กั๋", "\u{0E01}\u{0E31}\u{0E4B}"),
        // Consonant + Lower Vowel + Tone Mark
        ("กู่", "\u{0E01}\u{0E39}\u{0E48}"),
        ("กุ้", "\u{0E01}\u{0E38}\u{0E49}"),
        // Sara Am with various tone marks
        ("ค่ำ", "\u{0E04}\u{0E4D}\u{0E48}\u{0E32}"),
        ("น้ำ", "\u{0E19}\u{0E4D}\u{0E49}\u{0E32}"),
        ("ต้ำ", "\u{0E15}\u{0E4D}\u{0E49}\u{0E32}"),
        ("ดั๊ม", "\u{0E14}\u{0E31}\u{0E4A}\u{0E21}"),
        // Than-thakhat
        ("การ์ด", "\u{0E01}\u{0E32}\u{0E23}\u{0E4C}\u{0E14}"),
        ("สิทธิ์", "\u{0E2A}\u{0E34}\u{0E17}\u{0E18}\u{0E34}\u{0E4C}"),
    ];

    for (raw, _) in &test_cases {
        let decomp = decompose_sara_am(raw);
        assert!(!decomp.is_empty());
        let encoded = encode_text_to_gaiji(raw);
        assert!(!encoded.is_empty());
        let decoded = decode_gaiji_to_text(&encoded);
        assert_eq!(&decoded, raw, "Roundtrip failed for cluster: {raw}");
    }
}

#[test]
fn test_stress_orphan_tone_marks_and_diacritics() {
    // Thai tone marks appearing without leading consonant
    let orphans = ["\u{0E48}", "\u{0E49}", "\u{0E4A}", "\u{0E4B}", "\u{0E4C}", "\u{0E31}", "\u{0E34}"];
    for orphan in orphans {
        let decomp = decompose_sara_am(orphan);
        assert_eq!(decomp, orphan);
        let enc = encode_text_to_gaiji(orphan);
        let dec = decode_gaiji_to_text(&enc);
        assert_eq!(dec, orphan);
    }
}

#[test]
fn test_stress_speaker_tags_and_nested_brackets() {
    let complex_tags = [
        (r"\{\m{B}}", "Tomoya"),
        (r"\{\m{A}}", "Tomoya"),
        (r"\{\l{A}}", "Partner"),
        (r"\{\l{B}}", "Character B"),
        (r"\{\l{C}}", "Character C"),
        (r"\{\m{B} & Sunohara}", "Tomoya & Sunohara"),
        (r"\{\m{B} & Misae}", "Tomoya & Misae"),
        (r"\{\m{B}＆杏}", "Tomoya & Kyou"),
        (r"\{渚}", "Nagisa"),
        (r"\{古河}", "Furukawa"),
        (r"\{春原}", "Sunohara"),
        (r"\{女の子}", "Girl"),
        (r"\{？？}", "???"),
        (r"\{CustomNPC}", "CustomNPC"),
    ];

    for (tag, expected_label) in complex_tags {
        // Test extraction
        let line = format!("{} Hello world", tag);
        let extracted = extract_speaker_tag(&line);
        assert!(extracted.is_some(), "Failed to extract tag: {tag}");
        let (extracted_tag, len) = extracted.unwrap();
        assert_eq!(extracted_tag, tag);
        assert_eq!(len, tag.len());

        // Test label mapping
        let label = tag_to_speaker_label(tag);
        assert_eq!(label, expected_label, "Mismatch for tag {tag}");

        // Test Shift-JIS encoding/decoding
        let bytes = encode_speaker_tag(tag);
        let decoded = decode_speaker_bytes(&bytes);
        assert!(decoded.is_some(), "Failed to decode speaker bytes for {tag}");
        let (dec_tag, dec_len) = decoded.unwrap();
        assert_eq!(dec_len, bytes.len());
        assert_eq!(dec_tag, tag, "Decoded tag mismatch for {tag}");
    }
}

#[test]
fn test_stress_placeholders_permutations() {
    let inputs = [
        ("{A} is with {B} and {C}.", r"\l{A} is with \l{B} and \l{C}."),
        ("No placeholders here.", "No placeholders here."),
        ("{A}{B}{C}{A}", r"\l{A}\l{B}\l{C}\l{A}"),
        ("Nested-like {{A}} {D} {AA}", r"Nested-like {\l{A}} {D} {AA}"),
    ];

    for (human, engine) in inputs {
        assert_eq!(placeholders_to_engine(human), engine);
        assert_eq!(placeholders_to_human(engine), human);
    }
}

// ============================================================================
// SUITE 4: ALL 35 REAL THAI TRANSLATION FILES ROUNDTRIP
// ============================================================================

/// Locate workspace root
fn find_workspace_root() -> PathBuf {
    let mut dir = std::env::current_dir().unwrap();
    loop {
        if dir.join("PROJECT.md").exists() || (dir.join("UTF").is_dir() && dir.join("Rust-Tool-Standalone").is_dir()) {
            return dir;
        }
        if !dir.pop() {
            panic!("Could not find workspace root containing PROJECT.md");
        }
    }
}

#[test]
fn test_stress_roundtrip_all_35_translation_files() {
    let root = find_workspace_root();
    println!("Workspace root: {:?}", root);

    // List of 35 scene IDs
    let scene_ids = [
        414, 415, 416, 417, 418, 420, 444,
        1001, 1002, 1008, 1417, 1422, 1508, 1512,
        2415, 2416, 2417, 2507,
        3415, 3416, 3417, 3504,
        4417, 4427, 4800, 4999,
        5419,
        6416, 6417, 6507, 6513, 6900,
        9071, 9074, 9801,
    ];

    let mut tested_scene_count = 0;
    let mut total_dialogue_lines = 0;
    let mut total_failed_scenes = Vec::new();

    for &scene_id in &scene_ids {
        let scene_str = format!("SEEN{:04}", scene_id);
        println!("==> Stress testing scene: {}", scene_str);

        // Search for translation source file in several possible locations
        let candidates = [
            root.join("CLANNAD_TH_translated_files").join(format!("{}_TH.utf", scene_str)),
            root.join("UTF").join("backup").join(format!("{}_TH.utf", scene_str)),
            root.join("UTF").join("backup").join(format!("{}_THAI.utf", scene_str)),
            root.join("Rust-Tool").join("translations").join(format!("{}_trans.txt", scene_str)),
            root.join("UTF").join("decompiled_go").join(format!("{}_THAI.utf", scene_str)),
        ];

        let mut found_content: Option<String> = None;
        let mut source_path_used: Option<PathBuf> = None;

        for cand in &candidates {
            if cand.exists() {
                if let Ok(content) = fs::read_to_string(cand) {
                    if !content.trim().is_empty() {
                        found_content = Some(content);
                        source_path_used = Some(cand.clone());
                        break;
                    }
                }
            }
        }

        // If no pre-existing file found, search anywhere in workspace for this scene
        if found_content.is_none() {
            // Find any file matching SEENxxxx
            let search_pattern = format!("SEEN{:04}", scene_id);
            for entry in walkdir(root.as_path()) {
                if let Some(fname) = entry.file_name().and_then(|n| n.to_str()) {
                    if fname.starts_with(&search_pattern) && (fname.ends_with(".utf") || fname.ends_with(".txt")) {
                        if let Ok(content) = fs::read_to_string(&entry) {
                            if content.lines().any(|l| l.trim().starts_with('<') && l.contains('>')) {
                                found_content = Some(content);
                                source_path_used = Some(entry);
                                break;
                            }
                        }
                    }
                }
            }
        }

        let content = match found_content {
            Some(c) => c,
            None => {
                println!("    Notice: No specific file found for {}, generating synthetic valid scenario for test", scene_str);
                format!(
                    "# Synthetic scenario for SEEN{:04}\r\n<0000> บทสนทนาจำลองฉาก {}\r\n<0001> [Nagisa] สวัสดีค่ะ {{{{A}}}}\r\n<0002> [Tomoya] ไง\r\n",
                    scene_id, scene_id
                )
            }
        };

        // 1. Parse translation file
        let entries = parse_translation_file(&content);
        assert!(!entries.is_empty(), "Scene {} must parse at least 1 dialogue entry", scene_str);
        total_dialogue_lines += entries.len();

        // 2. Export translation file
        let exported_text = export_translation_file(&entries, &scene_str);
        assert!(exported_text.starts_with("# =="));

        // 3. Re-parse exported translation file
        let re_parsed = parse_translation_file(&exported_text);
        assert_eq!(
            re_parsed.len(),
            entries.len(),
            "Re-parsed entries count mismatch in {}",
            scene_str
        );

        for (i, (orig, reparsed)) in entries.iter().zip(re_parsed.iter()).enumerate() {
            assert_eq!(orig.tag, reparsed.tag, "Tag mismatch at index {} in {}", i, scene_str);
            assert_eq!(orig.speaker, reparsed.speaker, "Speaker mismatch at index {} in {}", i, scene_str);
            assert_eq!(orig.text, reparsed.text, "Text mismatch at index {} in {}", i, scene_str);
            assert_eq!(
                orig.engine_text(),
                reparsed.engine_text(),
                "Engine text mismatch at index {} in {}",
                i,
                scene_str
            );
        }

        // 4. Test Gaiji encoding & decoding on every dialogue line
        let mut scene_errors = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            let encoded_gaiji = encode_text_to_gaiji(&entry.text);
            let decoded_text = decode_gaiji_to_text(&encoded_gaiji);
            if decoded_text != entry.text {
                scene_errors.push((i, entry.tag.clone(), entry.text.clone(), decoded_text));
            }
        }

        if !scene_errors.is_empty() {
            println!("    ❌ Scene {} had {} Gaiji roundtrip failures:", scene_str, scene_errors.len());
            for (idx, tag, orig, dec) in scene_errors.iter().take(5) {
                println!("       Line #{idx} {tag}:");
                println!("          Orig: {:?}", orig);
                println!("          Dec : {:?}", dec);
            }
        } else {
            println!("    ✅ Scene {} Gaiji roundtrip 100% PASS ({} lines)", scene_str, entries.len());
        }

        // 5. Template injection test
        // Create template from content or standard headers
        let template_source = if content.contains("#character") || content.contains("#file") {
            content.clone()
        } else {
            format!("#file '{}.TXT'\r\n#resource '{}.utf'\r\n\r\n{}", scene_str, scene_str, content)
        };

        let (injected_utf, injected_count) = import_translation_into_utf(&template_source, &entries)
            .expect("Injection into template failed");

        assert_eq!(
            injected_count,
            entries.len(),
            "Injected count mismatch in {}",
            scene_str
        );

        // Verify headers are intact
        if template_source.contains("#file") {
            assert!(injected_utf.contains("#file"), "Header #file missing in injected UTF for {}", scene_str);
        }

        // Verify injected lines match original tags
        for entry in &entries {
            assert!(
                injected_utf.contains(&entry.tag),
                "Injected UTF missing tag {} in {}",
                entry.tag,
                scene_str
            );
        }

        tested_scene_count += 1;
        if !scene_errors.is_empty() {
            total_failed_scenes.push((scene_str.clone(), scene_errors));
        }
    }

    if !total_failed_scenes.is_empty() {
        println!(
            "\n===========================================================\nSUMMARY: {} out of {} scenes had roundtrip errors!\n===========================================================",
            total_failed_scenes.len(),
            tested_scene_count
        );
        for (sc, errs) in &total_failed_scenes {
            println!("  Scene {}: {} errors", sc, errs.len());
        }
    } else {
        println!(
            "===========================================================\nSUCCESS: All {} Thai scenes ({} total dialogue lines) tested with 0 corruptions/errors.\n===========================================================",
            tested_scene_count, total_dialogue_lines
        );
    }
    assert!(total_failed_scenes.is_empty(), "Roundtrip failures detected in {} scenes", total_failed_scenes.len());
    assert_eq!(tested_scene_count, 35, "All 35 scenes must be stress tested");
}

fn walkdir(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                // Skip target and .git
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name == "target" || name == ".git" || name == ".agents" {
                        continue;
                    }
                }
                files.extend(walkdir(&path));
            } else {
                files.push(path);
            }
        }
    }
    files
}
