//! Verification suite for Pure Rust RealLive 10002 Bytecode Scanner, Jump Relocator & Textout Encoder.

use std::collections::BTreeMap;
use std::path::Path;

use clannad_tool_standalone::archive::SeenArchive;
use clannad_tool_standalone::bytecode::{
    encode_expr, encode_utf_slot, parse_utf_resources, patch_seen_archive_bytecode, relocate_scene,
    scan_scene, verify_scene_bytecode, verify_seen_archive, ResourceSlotKind, WordWrapContext,
};
use clannad_tool_standalone::pua::ThaiPuaMapper;

#[test]
fn test_parse_utf_preserves_trailing_spaces() {
    let raw = "// comment\n#character 'B'\n\n<0000> ฉันเกลียดเมืองนี้\n<0001> \\{\\m{B}} \n";
    let map = parse_utf_resources(raw).expect("parse utf");
    assert_eq!(map.len(), 2);
    assert_eq!(map[&0], "ฉันเกลียดเมืองนี้");
    assert_eq!(map[&1], "\\{\\m{B}} ");
}

#[test]
fn test_encode_expr_and_utf_slot_tags() {
    let mapper = ThaiPuaMapper::global();

    let expr1 = encode_expr("strS[1011]").unwrap();
    assert_eq!(
        expr1,
        vec![b'$', 0x12, b'[', b'$', 0xFF, 0xF3, 0x03, 0x00, 0x00, b']']
    );

    let expr2 = encode_expr("strS[1200 + 2]").unwrap();
    assert!(expr2.contains(&0x5C));

    let wrap = WordWrapContext::embedded();
    let line = "\\{\\m{B}}ตึงงง\\size{}\\shake{4}\\nข้อความ\\wait{600}";
    let bytes = encode_utf_slot(line, ResourceSlotKind::TextoutSpan, mapper, Some(&wrap)).unwrap();
    assert!(bytes.starts_with(&[0x81, 0x79, 0x81, 0x96, 0x82, 0x61, 0x81, 0x7A]));
    assert!(bytes.windows(8).any(|w| w == [b'#', 0, 3, 101, 0, 0, 0, 1])); // FontSize()
    assert!(bytes.windows(8).any(|w| w == [b'#', 1, 33, 32, 0, 1, 0, 0])); // shake(4)
    assert!(bytes.windows(8).any(|w| w == [b'#', 0, 3, 201, 0, 0, 0, 0])); // br (\n)
    assert!(bytes.windows(8).any(|w| w == [b'#', 1, 4, 100, 0, 1, 0, 0])); // wait(600)

    let sel = encode_utf_slot("\\s{strS[1011]} (เลือกอันนี้)", ResourceSlotKind::SelectItem, mapper, Some(&wrap)).unwrap();
    assert!(sel.starts_with(b"###PRINT("));
    // Must not inject br (#0:3:201) inside SelectItem
    assert!(!sel.windows(8).any(|w| w == [b'#', 0, 3, 201, 0, 0, 0, 0]));
}

#[test]
fn test_synthetic_bytecode_relocate_shifts_jumps_and_entrypoints() {
    let mut header = vec![0u8; 0x1D0];
    header[0x00..0x04].copy_from_slice(&0x1D0u32.to_le_bytes());
    header[0x04..0x08].copy_from_slice(&10002u32.to_le_bytes());
    header[0x20..0x24].copy_from_slice(&0x1D0u32.to_le_bytes());

    // Build synthetic code:
    // @0: #0:1:0 goto -> target after slot 0
    // @9: textout slot 0: "\"ABC\"" (5 bytes)
    // @14: halt (0x00) -> target of goto & entrypoint[1]
    let mut code = Vec::new();
    code.extend_from_slice(&[b'#', 0, 1, 0, 0, 0, 0, 0]);
    let jmp_patch_off = code.len();
    code.extend_from_slice(&0i32.to_le_bytes()); // placeholder
    let slot0_off = code.len();
    assert_eq!(slot0_off, 12);
    code.extend_from_slice(b"\"ABC\"");
    let halt_off = code.len();
    assert_eq!(halt_off, 17);
    code.push(0x00);

    code[jmp_patch_off..jmp_patch_off + 4].copy_from_slice(&(halt_off as i32).to_le_bytes());
    header[0x24..0x28].copy_from_slice(&(code.len() as u32).to_le_bytes());
    header[0x38..0x3C].copy_from_slice(&(halt_off as i32).to_le_bytes()); // entrypoint[1]

    let mut scene = header;
    scene.extend_from_slice(&code);

    let rep = verify_scene_bytecode(&scene).expect("verify synthetic");
    assert_eq!(rep.slot_count, 1);
    assert_eq!(rep.jump_count, 1);
    assert!(rep.noop_relocation_identical);

    let mut repl = BTreeMap::new();
    repl.insert(0, b"\"LONGER_THAI_GAIJI_TEXT\"".to_vec());
    let relocated = relocate_scene(&scene, &repl).expect("relocate");
    verify_scene_bytecode(&relocated).expect("re-verify relocated");

    let rescanned = scan_scene(&relocated).unwrap();
    let new_halt = 12 + b"\"LONGER_THAI_GAIJI_TEXT\"".len();
    assert_eq!(rescanned.jump_sites[0].target as usize, new_halt);
    assert_eq!(rescanned.entry_points[1] as usize, new_halt);
}

#[test]
fn test_real_steam_seen_txt_full_verification() {
    let steam_seen = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\Seen.txt");
    if !steam_seen.is_file() {
        return;
    }

    let archive = SeenArchive::open_file(steam_seen).expect("open steam Seen.txt");
    let rep = verify_seen_archive(&archive, false, None).expect("verify all 235 scenes");
    assert_eq!(rep.total_scenes, 235);
    assert_eq!(
        rep.passed_scenes, 235,
        "failed scenes: {:?}",
        rep.failed_scenes
    );
    assert_eq!(rep.noop_identical_count, 235);
}

#[test]
fn test_real_steam_seen_txt_patch_all_197_utf_scenes() {
    let steam_seen = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\Seen.txt");
    let utf_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("UTF")
        .join("decompiled_go");
    if !steam_seen.is_file() || !utf_dir.is_dir() {
        return;
    }

    let mut archive = SeenArchive::open_file(steam_seen).expect("open steam Seen.txt");
    let protected_ids = [1u32, 9032, 9033, 9034, 9075, 9820, 9999];
    let protected_snapshots: Vec<(u32, Vec<u8>)> = protected_ids
        .iter()
        .map(|&id| (id, archive.get_scene(id).expect("protected scene").to_vec()))
        .collect();

    let wrap = WordWrapContext::embedded();
    let rep = patch_seen_archive_bytecode(&mut archive, &utf_dir, false, Some(&wrap), None)
        .expect("patch all 197 translated scenes");
    assert_eq!(rep.patched_scenes, 197);
    assert_eq!(rep.protected_skipped, 7);
    assert!(rep.replaced_slots > 100_000);

    for (id, orig_bytes) in protected_snapshots {
        assert_eq!(
            archive.get_scene(id).unwrap(),
            orig_bytes.as_slice(),
            "protected system scene SEEN{id:04} was modified!"
        );
    }

    let vrep = verify_seen_archive(&archive, false, None).expect("verify patched archive");
    assert_eq!(vrep.total_scenes, 235);
    assert_eq!(
        vrep.passed_scenes, 235,
        "failed post-patch scenes: {:?}",
        vrep.failed_scenes
    );
    assert_eq!(vrep.noop_identical_count, 235);
}
