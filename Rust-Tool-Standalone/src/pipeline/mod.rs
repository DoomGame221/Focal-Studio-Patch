//! Batch Compilation Pipeline, System Subroutine Guard & Seen.txt Patching Engine.
//!
//! This module provides:
//! - Hard guard protection for critical RealLive system subroutines (`SEEN0001`, `SEEN9820`, etc.).
//! - Batch compiler for all 35 CLANNAD Thai translation scenes.
//! - In-memory and disk-based `Seen.txt` patching pipelines with zero disk thrashing and atomic persistence.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::archive::{
    format_scene_filename, parse_scene_id_from_filename, ArchiveError, SeenArchive,
};
use crate::compiler::{compile_scene, CompileError, HEADER_SIZE};
use crate::translation::import_translation_into_utf;

/// Manifest of all 35 compilable Thai translated scene IDs in CLANNAD.
pub const THAI_SCENE_IDS: [u32; 35] = [
    414, 415, 416, 417, 418, 420, 444, // Nagisa / School Route
    1001, 1002, 1008, 1417, 1422, 1508, 1512, // Fuko Route
    2415, 2416, 2417, 2507, // Fujibayashi Twins Route
    3415, 3416, 3417, 3504, // Kyou Route
    4417, 4427, 4800, 4999, // Kotomi Route
    5419, // Tomoyo Route
    6416, 6417, 6507, 6513, 6900, // Yukine & Common Route
    9071, 9074, 9801, // Minigame, Parody, Staff Roll
];

/// Manifest of protected system subroutines that must never be overwritten as regular dialogue.
pub const PROTECTED_SYSTEM_SCENE_IDS: [u32; 7] = [
    1,    // SEEN0001: Opening hill scene & Giant Swing animation loop
    9032, // System menu / config
    9033, // Save / Load menu
    9034, // CG / Music Gallery
    9075, // System minigame handler
    9820, // SEEN9820: Player name insertion & Dangopedia unlock flags
    9999, // Engine shutdown & return to title
];

/// Returns `true` if `scene_id` is a protected RealLive system subroutine.
///
/// Specifically guards:
/// - `scene_id == 1` (`SEEN0001`: Opening hill scene & Giant Swing animation loop)
/// - `scene_id == 9820` (`SEEN9820`: Player name insertion & Dangopedia unlock flags)
/// - Other engine system menus and minigame subroutines (9032, 9033, 9034, 9075, 9999).
#[inline]
pub fn is_protected_system_scene(scene_id: u32) -> bool {
    PROTECTED_SYSTEM_SCENE_IDS.contains(&scene_id)
}

/// Unified error type for pipeline and batch operations.
#[derive(Debug)]
pub enum PipelineError {
    Io(io::Error),
    Compile(CompileError),
    Archive(ArchiveError),
    Translation(String),
    ProtectedScene(u32),
    Custom(String),
}

impl std::fmt::Display for PipelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Compile(e) => write!(f, "Compilation error: {e}"),
            Self::Archive(e) => write!(f, "Archive error: {e}"),
            Self::Translation(msg) => write!(f, "Translation error: {msg}"),
            Self::ProtectedScene(id) => {
                write!(
                    f,
                    "Protected system scene violation: SEEN{id:04} is a system subroutine and cannot be recompiled as dialogue"
                )
            }
            Self::Custom(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for PipelineError {}

impl From<io::Error> for PipelineError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<CompileError> for PipelineError {
    fn from(e: CompileError) -> Self {
        Self::Compile(e)
    }
}

impl From<ArchiveError> for PipelineError {
    fn from(e: ArchiveError) -> Self {
        Self::Archive(e)
    }
}

impl From<String> for PipelineError {
    fn from(s: String) -> Self {
        Self::Custom(s)
    }
}

impl From<&str> for PipelineError {
    fn from(s: &str) -> Self {
        Self::Custom(s.to_string())
    }
}

/// Result of compiling a single scene in the pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledScene {
    pub scene_id: u32,
    pub uncompressed_binary: Vec<u8>,
    pub compressed_entry: Vec<u8>,
}

/// Compiles a single scenario source text to RealLive bytecode.
///
/// If `compress` is true, returns the compressed archive entry ready for `Seen.txt`.
/// If `compress` is false, returns the uncompressed binary (`0x1D0` header + tables + bytecode).
pub fn compile_scene_source(
    source: &str,
    scene_id: u32,
    is_cfv: bool,
    compress: bool,
) -> Result<Vec<u8>, PipelineError> {
    if is_protected_system_scene(scene_id) {
        return Err(PipelineError::ProtectedScene(scene_id));
    }

    let uncompressed = compile_scene(source, scene_id)?;

    if !compress {
        return Ok(uncompressed);
    }

    // Prepare compressed Seen archive entry format:
    // [Header (0x1D0 bytes with data_offset, uncompressed_size, compressed_size updated)][Compressed body]
    let header_len = if uncompressed.len() >= HEADER_SIZE {
        HEADER_SIZE
    } else {
        uncompressed.len().min(0x2C)
    };

    let header = &uncompressed[..header_len];
    let bytecode_body = &uncompressed[header_len..];

    let mut arc = SeenArchive::new();
    arc.put_scene(scene_id, header, bytecode_body, is_cfv)?;

    let entry = arc
        .get_scene(scene_id)
        .ok_or_else(|| PipelineError::Custom("Failed to build archive entry".to_string()))?
        .to_vec();

    Ok(entry)
}

/// Compiles a scenario by injecting dialogue from `translation_txt` (if provided) into `template_utf`.
pub fn compile_scenario_with_translation(
    template_utf: &str,
    translation_txt: Option<&str>,
    scene_id: u32,
    _is_cfv: bool,
) -> Result<Vec<u8>, PipelineError> {
    if is_protected_system_scene(scene_id) {
        return Err(PipelineError::ProtectedScene(scene_id));
    }

    let final_script = match translation_txt {
        Some(trans) => {
            let (injected, _count) = import_translation_into_utf(template_utf, trans)
                .map_err(PipelineError::Translation)?;
            injected
        }
        None => template_utf.to_string(),
    };

    let uncompressed = compile_scene(&final_script, scene_id)?;
    Ok(uncompressed)
}

/// Batch compiles a list of scenario sources into a vector of `(scene_id, uncompressed_bytecode)`.
///
/// Automatically guards and skips protected system scenes if present in the input list.
pub fn compile_scenes_batch(
    scenes: &[(u32, String)],
    _is_cfv: bool,
) -> Result<Vec<(u32, Vec<u8>)>, PipelineError> {
    let mut compiled = Vec::with_capacity(scenes.len());

    for (scene_id, script) in scenes {
        if is_protected_system_scene(*scene_id) {
            continue;
        }
        let binary = compile_scene(script, *scene_id)?;
        compiled.push((*scene_id, binary));
    }

    Ok(compiled)
}

/// Patches an in-memory `Seen.txt` archive with a collection of scenario scripts.
///
/// Guarantees:
/// 1. Protected system subroutines (`SEEN0001`, `SEEN9820`, etc.) are preserved intact without modification.
/// 2. Bytecode for each provided scene is compiled natively with direct Thai Gaiji encoding.
/// 3. Scene payloads are compressed via RealLive LZ77 and encrypted with RealLive static XOR mask (+ CFV if enabled).
/// 4. `Seen.txt` TOC (10,000 entries) and trailing data are assembled and returned in memory.
pub fn patch_seen_archive(
    seen_archive_data: &[u8],
    scene_scripts: &[(u32, &str)],
    is_cfv: bool,
) -> Result<Vec<u8>, PipelineError> {
    let mut archive = SeenArchive::open_memory(seen_archive_data)?;

    for &(scene_id, script) in scene_scripts {
        if is_protected_system_scene(scene_id) {
            // Strictly preserve system subroutine without modification
            continue;
        }

        let uncompressed = compile_scene(script, scene_id)?;
        let header_len = if uncompressed.len() >= HEADER_SIZE {
            HEADER_SIZE
        } else {
            uncompressed.len().min(0x2C)
        };

        let header = &uncompressed[..header_len];
        let bytecode_body = &uncompressed[header_len..];

        archive.put_scene(scene_id, header, bytecode_body, is_cfv)?;
    }

    let packed = archive.write_memory(true);
    Ok(packed)
}

/// Locates scenario template file for a given scene ID within a directory.
pub fn find_scene_template(dir: &Path, scene_id: u32) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }

    let id_4 = format!("{:04}", scene_id);
    let candidates = [
        format!("SEEN{id_4}.utf"),
        format!("SEEN{id_4}_TH.utf"),
        format!("SEEN{id_4}_org.utf"),
        format!("seen{id_4}.utf"),
        format!("SEEN{id_4}.TXT"),
        format!("SEEN{id_4}.txt"),
        format!("seen{id_4}.txt"),
        format!("{id_4}.utf"),
        format!("SEEN{id_4}"),
    ];

    for cand in &candidates {
        let p = dir.join(cand);
        if p.is_file() {
            return Some(p);
        }
    }

    // Try scanning directory entries
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                    if let Some(id) = parse_scene_id_from_filename(name) {
                        if id == scene_id {
                            return Some(path);
                        }
                    }
                }
            }
        }
    }

    None
}

/// Locates scenario translation file for a given scene ID within a directory.
pub fn find_scene_translation(dir: &Path, scene_id: u32) -> Option<PathBuf> {
    if !dir.is_dir() {
        return None;
    }

    let id_4 = format!("{:04}", scene_id);
    let candidates = [
        format!("SEEN{id_4}_trans.txt"),
        format!("SEEN{id_4}_TH.txt"),
        format!("SEEN{id_4}.txt"),
        format!("SEEN{id_4}_trans.utf"),
        format!("SEEN{id_4}_TH.utf"),
        format!("SEEN{id_4}.utf"),
        format!("seen{id_4}_trans.txt"),
        format!("{id_4}_trans.txt"),
    ];

    for cand in &candidates {
        let p = dir.join(cand);
        if p.is_file() {
            return Some(p);
        }
    }

    // Try scanning directory entries
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                    if let Some(id) = parse_scene_id_from_filename(name) {
                        if id == scene_id && (name.contains("trans") || name.contains("TH") || name.ends_with(".txt")) {
                            return Some(path);
                        }
                    }
                }
            }
        }
    }

    None
}

/// Batch compiles all 35 Thai scenes (or all matching scenes in directory) to individual `SEENxxxx.TXT` files.
pub fn compile_all_to_dir(
    template_dir: &Path,
    trans_dir: Option<&Path>,
    output_dir: &Path,
    is_cfv: bool,
    compress: bool,
) -> Result<usize, PipelineError> {
    fs::create_dir_all(output_dir)?;
    let mut count = 0;

    for &scene_id in &THAI_SCENE_IDS {
        if is_protected_system_scene(scene_id) {
            continue;
        }

        let template_path = find_scene_template(template_dir, scene_id);
        let trans_path = trans_dir.and_then(|td| find_scene_translation(td, scene_id));

        // If neither template nor translation is found, check if trans_dir itself contains templates
        let (template_content, trans_content) = match (template_path, trans_path) {
            (Some(tp), Some(trp)) => {
                let t_text = fs::read_to_string(&tp)?;
                let tr_text = fs::read_to_string(&trp)?;
                (t_text, Some(tr_text))
            }
            (Some(tp), None) => {
                let t_text = fs::read_to_string(&tp)?;
                (t_text, None)
            }
            (None, Some(trp)) => {
                let tr_text = fs::read_to_string(&trp)?;
                (tr_text, None)
            }
            (None, None) => {
                continue;
            }
        };

        let uncompressed = compile_scenario_with_translation(
            &template_content,
            trans_content.as_deref(),
            scene_id,
            is_cfv,
        )?;

        let out_filename = format_scene_filename(scene_id);
        let out_path = output_dir.join(out_filename);

        if compress {
            let header_len = if uncompressed.len() >= HEADER_SIZE {
                HEADER_SIZE
            } else {
                uncompressed.len().min(0x2C)
            };
            let header = &uncompressed[..header_len];
            let bytecode_body = &uncompressed[header_len..];

            let mut arc = SeenArchive::new();
            arc.put_scene(scene_id, header, bytecode_body, is_cfv)?;
            if let Some(entry) = arc.get_scene(scene_id) {
                fs::write(out_path, entry)?;
                count += 1;
            }
        } else {
            fs::write(out_path, uncompressed)?;
            count += 1;
        }
    }

    Ok(count)
}

/// Batch compiles all 35 Thai scenes into a packed `Seen.txt` archive file.
pub fn compile_all_to_archive(
    template_dir: &Path,
    trans_dir: Option<&Path>,
    base_archive_path: Option<&Path>,
    output_archive_path: &Path,
    is_cfv: bool,
) -> Result<usize, PipelineError> {
    let mut archive = match base_archive_path {
        Some(p) => SeenArchive::open_file(p)?,
        None => SeenArchive::new(),
    };

    let mut count = 0;

    for &scene_id in &THAI_SCENE_IDS {
        if is_protected_system_scene(scene_id) {
            continue;
        }

        let template_path = find_scene_template(template_dir, scene_id);
        let trans_path = trans_dir.and_then(|td| find_scene_translation(td, scene_id));

        let (template_content, trans_content) = match (template_path, trans_path) {
            (Some(tp), Some(trp)) => {
                let t_text = fs::read_to_string(&tp)?;
                let tr_text = fs::read_to_string(&trp)?;
                (t_text, Some(tr_text))
            }
            (Some(tp), None) => {
                let t_text = fs::read_to_string(&tp)?;
                (t_text, None)
            }
            (None, Some(trp)) => {
                let tr_text = fs::read_to_string(&trp)?;
                (tr_text, None)
            }
            (None, None) => {
                continue;
            }
        };

        let uncompressed = compile_scenario_with_translation(
            &template_content,
            trans_content.as_deref(),
            scene_id,
            is_cfv,
        )?;

        let header_len = if uncompressed.len() >= HEADER_SIZE {
            HEADER_SIZE
        } else {
            uncompressed.len().min(0x2C)
        };
        let header = &uncompressed[..header_len];
        let bytecode_body = &uncompressed[header_len..];

        archive.put_scene(scene_id, header, bytecode_body, is_cfv)?;
        count += 1;
    }

    if let Some(parent) = output_archive_path.parent() {
        fs::create_dir_all(parent)?;
    }

    // Atomic write to output archive
    let data = archive.write_memory(true);
    let tmp_path = output_archive_path.with_extension("tmp_seen");
    fs::write(&tmp_path, data)?;
    if output_archive_path.exists() {
        let _ = fs::remove_file(output_archive_path);
    }
    fs::rename(&tmp_path, output_archive_path)?;

    Ok(count)
}

/// Patches an existing `Seen.txt` file on disk with translations and atomically writes to `output_path`.
pub fn patch_seen_file(
    seen_input_path: &Path,
    output_path: &Path,
    template_dir: Option<&Path>,
    trans_dir: Option<&Path>,
    is_cfv: bool,
) -> Result<usize, PipelineError> {
    let t_dir = template_dir.unwrap_or(Path::new("."));
    compile_all_to_archive(t_dir, trans_dir, Some(seen_input_path), output_path, is_cfv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_system_guard() {
        assert!(is_protected_system_scene(1));
        assert!(is_protected_system_scene(9820));
        assert!(is_protected_system_scene(9032));
        assert!(is_protected_system_scene(9033));
        assert!(is_protected_system_scene(9034));
        assert!(is_protected_system_scene(9075));
        assert!(is_protected_system_scene(9999));

        assert!(!is_protected_system_scene(414));
        assert!(!is_protected_system_scene(415));
        assert!(!is_protected_system_scene(1001));
    }

    #[test]
    fn test_pipeline_protected_scene_rejection() {
        let dummy = "<0000> Test dialogue";
        let res = compile_scene_source(dummy, 1, false, false);
        assert!(matches!(res, Err(PipelineError::ProtectedScene(1))));

        let res9820 = compile_scene_source(dummy, 9820, false, false);
        assert!(matches!(res9820, Err(PipelineError::ProtectedScene(9820))));
    }

    #[test]
    fn test_pipeline_single_scene_compile_and_compress() {
        let script = "\
#character '渚'
<0000> วันที่ ๑๔ เมษายน (จันทร์)
<0001> ทางลาดของเนินเขานั้นยาวและลาดเอียงอย่างอ่อนโยน
";
        let unc = compile_scene_source(script, 414, false, false).expect("Compile uncompressed");
        assert!(unc.len() > HEADER_SIZE);

        let comp = compile_scene_source(script, 414, false, true).expect("Compile compressed");
        assert!(comp.len() >= 0x2C);
    }

    #[test]
    fn test_pipeline_in_memory_patch_seen_archive() {
        // Create mock base Seen.txt archive
        let mut base_arc = SeenArchive::new();
        let s1_header = vec![0u8; 0x1D0];
        base_arc.put_scene(1, &s1_header, b"SEEN0001 System Giant Swing Code", false).unwrap();
        base_arc.put_scene(9820, &s1_header, b"SEEN9820 System Name Code", false).unwrap();
        base_arc.put_scene(414, &s1_header, b"Old Japanese dialogue", false).unwrap();

        let base_bytes = base_arc.write_memory(false);

        // Scripts to patch
        let new_scripts = [
            (1, "<0000> Illegal system modification"),
            (414, "<0000> [Nagisa] สวัสดีค่ะคุณโทโมยะ"),
        ];

        let patched_bytes = patch_seen_archive(&base_bytes, &new_scripts, false).unwrap();
        let loaded = SeenArchive::open_memory(&patched_bytes).unwrap();

        // SEEN0001 must be preserved intact (NOT replaced with new script)
        let s1_extracted = loaded.extract_scene(1, false).unwrap();
        assert!(s1_extracted.windows(b"SEEN0001 System Giant Swing Code".len()).any(|w| w == b"SEEN0001 System Giant Swing Code"));

        // SEEN9820 must be preserved
        let s9820_extracted = loaded.extract_scene(9820, false).unwrap();
        assert!(s9820_extracted.windows(b"SEEN9820 System Name Code".len()).any(|w| w == b"SEEN9820 System Name Code"));

        // SEEN0414 must be updated with new compiled Thai dialogue
        let s414_extracted = loaded.extract_scene(414, false).unwrap();
        assert!(s414_extracted.len() > HEADER_SIZE);
    }

    #[test]
    fn test_pipeline_batch_compile_all_35_manifest() {
        assert_eq!(THAI_SCENE_IDS.len(), 35);
        let mut scenes = Vec::new();
        for &id in &THAI_SCENE_IDS {
            scenes.push((id, format!("<0000> บทสนทนาสำหรับฉาก SEEN{:04}", id)));
        }

        let compiled = compile_scenes_batch(&scenes, false).unwrap();
        assert_eq!(compiled.len(), 35);
        for (_id, binary) in compiled {
            assert!(binary.len() > HEADER_SIZE);
            assert_eq!(&binary[0..4], &[0xD0, 0x01, 0x00, 0x00]);
        }
    }
}
