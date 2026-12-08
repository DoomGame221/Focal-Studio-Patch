//! In-memory Pure Rust RealLive `Seen.txt` Patcher & Verifier using binary bytecode relocation.

use std::collections::BTreeMap;
use std::path::Path;

use crate::archive::{parse_scene_id_from_filename, SeenArchive};
use crate::pipeline::is_protected_system_scene;
use crate::pua::ThaiPuaMapper;

use super::stream::{relocate_scene, scan_scene, verify_scene_bytecode, BytecodeError};
use super::textout::{encode_utf_slot, parse_utf_resources};
use super::wordwrap::WordWrapContext;

/// Summary returned after verifying an entire `Seen.txt` archive.
#[derive(Debug, Clone)]
pub struct ArchiveVerifyReport {
    pub total_scenes: usize,
    pub passed_scenes: usize,
    pub failed_scenes: Vec<(u32, String)>,
    pub total_instructions: usize,
    pub total_jumps: usize,
    pub total_entrypoints: usize,
    pub total_slots: usize,
    pub noop_identical_count: usize,
}

/// Summary returned after patching a `Seen.txt` archive from `.utf` resource files.
#[derive(Debug, Clone)]
pub struct PatchSeenReport {
    pub patched_scenes: usize,
    pub protected_skipped: usize,
    pub missing_utf_skipped: usize,
    pub replaced_slots: usize,
}

/// Verifies every scene (or one `single_scene` if specified) in `SeenArchive`.
pub fn verify_seen_archive(
    archive: &SeenArchive,
    is_cfv: bool,
    single_scene: Option<u32>,
) -> Result<ArchiveVerifyReport, BytecodeError> {
    let scene_ids = match single_scene {
        Some(id) => {
            if !archive.contains_scene(id) {
                return Err(BytecodeError::new(format!(
                    "Scene SEEN{id:04} not found in archive"
                )));
            }
            vec![id]
        }
        None => archive.scene_ids(),
    };

    let mut report = ArchiveVerifyReport {
        total_scenes: scene_ids.len(),
        passed_scenes: 0,
        failed_scenes: Vec::new(),
        total_instructions: 0,
        total_jumps: 0,
        total_entrypoints: 0,
        total_slots: 0,
        noop_identical_count: 0,
    };

    for id in scene_ids {
        let raw = archive
            .extract_scene(id, is_cfv)
            .map_err(|e| BytecodeError::new(format!("SEEN{id:04} extract failed: {e}")))?;
        match verify_scene_bytecode(&raw) {
            Ok(sr) => {
                report.passed_scenes += 1;
                report.total_instructions += sr.instruction_count;
                report.total_jumps += sr.jump_count;
                report.total_entrypoints += sr.entrypoint_count;
                report.total_slots += sr.slot_count;
                if sr.noop_relocation_identical {
                    report.noop_identical_count += 1;
                }
            }
            Err(e) => {
                report.failed_scenes.push((id, e.to_string()));
            }
        }
    }

    Ok(report)
}

/// Patches all non-protected scenes in `SeenArchive` that have matching `SEEN*.utf` files in `utf_dir`.
///
/// Strictly skips the 7 protected system scenes (`[1, 9032, 9033, 9034, 9075, 9820, 9999]`),
/// encodes `.utf` slots to Thai Gaiji + CP932 + control opcodes, relocates all jumps & entrypoints,
/// verifies every patched scene via `verify_scene_bytecode`, and re-packs into memory.
pub fn patch_seen_archive_bytecode(
    archive: &mut SeenArchive,
    utf_dir: &Path,
    is_cfv: bool,
    wrap_ctx: Option<&WordWrapContext>,
    mapping_path: Option<&Path>,
) -> Result<PatchSeenReport, BytecodeError> {
    if !utf_dir.is_dir() {
        return Err(BytecodeError::new(format!(
            "UTF resource directory not found: {}",
            utf_dir.display()
        )));
    }

    let mapper_storage: Option<ThaiPuaMapper> = if let Some(mp) = mapping_path {
        let json_str = std::fs::read_to_string(mp)
            .map_err(|e| BytecodeError::new(format!("Failed to read mapping file {}: {e}", mp.display())))?;
        Some(
            ThaiPuaMapper::from_json_str(&json_str)
                .map_err(|e| BytecodeError::new(format!("Invalid mapping JSON {}: {e}", mp.display())))?,
        )
    } else {
        None
    };
    let mapper: &ThaiPuaMapper = match &mapper_storage {
        Some(m) => m,
        None => ThaiPuaMapper::global(),
    };

    let mut utf_files: BTreeMap<u32, std::path::PathBuf> = BTreeMap::new();
    for entry in std::fs::read_dir(utf_dir)
        .map_err(|e| BytecodeError::new(format!("Failed to read {}: {e}", utf_dir.display())))?
    {
        let entry = entry.map_err(|e| BytecodeError::new(e.to_string()))?;
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("utf"))
        {
            if let Some(stem) = path.file_stem().and_then(|n| n.to_str()) {
                if let Some(sid) = parse_scene_id_from_filename(stem) {
                    utf_files.insert(sid, path);
                }
            }
        }
    }

    let mut report = PatchSeenReport {
        patched_scenes: 0,
        protected_skipped: 0,
        missing_utf_skipped: 0,
        replaced_slots: 0,
    };

    let all_ids = archive.scene_ids();
    for scene_id in all_ids {
        if is_protected_system_scene(scene_id) {
            report.protected_skipped += 1;
            continue;
        }
        let Some(utf_path) = utf_files.get(&scene_id) else {
            report.missing_utf_skipped += 1;
            continue;
        };

        let utf_content = std::fs::read_to_string(utf_path)
            .map_err(|e| BytecodeError::new(format!("Failed reading {}: {e}", utf_path.display())))?;
        let res_map = parse_utf_resources(&utf_content)?;
        if res_map.is_empty() {
            continue;
        }

        let scene_raw = archive
            .extract_scene(scene_id, is_cfv)
            .map_err(|e| BytecodeError::new(format!("SEEN{scene_id:04} extract failed: {e}")))?;
        let scanned = scan_scene(&scene_raw)?;

        if res_map.len() > scanned.slots.len() {
            return Err(BytecodeError::new(format!(
                "SEEN{scene_id:04}: .utf has {} resources but bytecode scanner found only {} slots",
                res_map.len(),
                scanned.slots.len()
            )));
        }

        let mut replacements: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
        for (&res_idx, text) in &res_map {
            let slot = scanned.slots.get(res_idx).ok_or_else(|| {
                BytecodeError::new(format!(
                    "SEEN{scene_id:04}: resource #{res_idx:04} missing in scanned slots (len={})",
                    scanned.slots.len()
                ))
            })?;
            let encoded = encode_utf_slot(text, slot.kind, mapper, wrap_ctx)?;
            replacements.insert(res_idx, encoded);
        }

        let patched_raw = relocate_scene(&scene_raw, &replacements).map_err(|e| {
            BytecodeError::new(format!("SEEN{scene_id:04} relocation failed: {e}"))
        })?;
        verify_scene_bytecode(&patched_raw).map_err(|e| {
            BytecodeError::new(format!(
                "SEEN{scene_id:04} post-patch verification failed: {e}"
            ))
        })?;

        let data_off = scanned.data_offset;
        archive
            .put_scene(
                scene_id,
                &patched_raw[..data_off],
                &patched_raw[data_off..],
                is_cfv,
            )
            .map_err(|e| BytecodeError::new(format!("SEEN{scene_id:04} put_scene failed: {e}")))?;

        report.patched_scenes += 1;
        report.replaced_slots += replacements.len();
    }

    Ok(report)
}

/// Patches a single non-protected scene inside `target_archive` from `utf_path`.
///
/// When `baseline_archive` is provided and contains `scene_id`, raw bytecode is extracted
/// from `baseline_archive` so repeated single-scene compiles remain 100% idempotent with
/// zero double-wrapping or drift.
pub fn patch_single_scene_bytecode(
    target_archive: &mut SeenArchive,
    baseline_archive: Option<&SeenArchive>,
    scene_id: u32,
    utf_path: &Path,
    is_cfv: bool,
    wrap_ctx: Option<&WordWrapContext>,
    mapper: &ThaiPuaMapper,
) -> Result<usize, BytecodeError> {
    if is_protected_system_scene(scene_id) {
        return Err(BytecodeError::new(format!(
            "SEEN{scene_id:04} is a protected system scene and cannot be patched"
        )));
    }

    let raw_bytes = std::fs::read(utf_path)
        .map_err(|e| BytecodeError::new(format!("Failed reading {}: {e}", utf_path.display())))?;
    let utf_content = String::from_utf8_lossy(&raw_bytes);
    let res_map = parse_utf_resources(&utf_content)?;
    if res_map.is_empty() {
        return Ok(0);
    }

    let source_archive = match baseline_archive {
        Some(base) if base.contains_scene(scene_id) => base,
        _ => target_archive,
    };
    let scene_raw = source_archive
        .extract_scene(scene_id, is_cfv)
        .map_err(|e| BytecodeError::new(format!("SEEN{scene_id:04} extract failed: {e}")))?;
    let scanned = scan_scene(&scene_raw)?;

    if res_map.len() > scanned.slots.len() {
        return Err(BytecodeError::new(format!(
            "SEEN{scene_id:04}: .utf has {} resources but bytecode scanner found only {} slots",
            res_map.len(),
            scanned.slots.len()
        )));
    }

    let mut replacements: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    for (&res_idx, text) in &res_map {
        let slot = scanned.slots.get(res_idx).ok_or_else(|| {
            BytecodeError::new(format!(
                "SEEN{scene_id:04}: resource #{res_idx:04} missing in scanned slots (len={})",
                scanned.slots.len()
            ))
        })?;
        let encoded = encode_utf_slot(text, slot.kind, mapper, wrap_ctx)?;
        replacements.insert(res_idx, encoded);
    }

    let patched_raw = relocate_scene(&scene_raw, &replacements)
        .map_err(|e| BytecodeError::new(format!("SEEN{scene_id:04} relocation failed: {e}")))?;
    verify_scene_bytecode(&patched_raw).map_err(|e| {
        BytecodeError::new(format!(
            "SEEN{scene_id:04} post-patch verification failed: {e}"
        ))
    })?;

    let data_off = scanned.data_offset;
    target_archive
        .put_scene(
            scene_id,
            &patched_raw[..data_off],
            &patched_raw[data_off..],
            is_cfv,
        )
        .map_err(|e| BytecodeError::new(format!("SEEN{scene_id:04} put_scene failed: {e}")))?;

    Ok(replacements.len())
}
