//! Seen.txt In-Memory Container & TOC Management Engine.
//!
//! Manages the 80,000-byte Table of Contents (TOC) with 10,000 slots mapping
//! scene ID $i \in [0, 9999]$ directly to `SEEN{i:04d}.TXT`.
//!
//! Provides zero-disk-thrashing in-memory archive reading, modification, insertion,
//! removal, extraction, and packing without external tools or temporary files.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use super::crypto::{apply_cfv_subkey, apply_reallive_xor_mask};
use super::lz77::{
    compress_reallive_lz77, decompress_reallive_lz77, ArchiveError,
};

/// Total number of entry slots in the Seen.txt Table of Contents (TOC).
pub const TOC_ENTRY_COUNT: usize = 10000;

/// Byte size of each TOC entry (4 bytes offset + 4 bytes length).
pub const TOC_ENTRY_SIZE: usize = 8;

/// Total byte size of the 10,000-entry TOC (80,000 bytes = 0x13880).
pub const TOC_SIZE_BYTES: usize = TOC_ENTRY_COUNT * TOC_ENTRY_SIZE;

/// Legacy 23-byte magic header indicating an empty RealLive archive.
pub const EMPTY_ARCHIVE_MAGIC: &[u8] = b"\x00Empty RealLive archive";

/// A single Table of Contents (TOC) entry in Seen.txt.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SeenTocEntry {
    /// Byte offset from the start of Seen.txt where the scene payload begins.
    pub offset: u32,
    /// Byte length of the scene payload in the archive.
    pub length: u32,
}

/// In-Memory RealLive `Seen.txt` Archive Container.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SeenArchive {
    /// 10,000 slots mapping scene ID (0..9999) to raw scene entry bytes (header + payload).
    pub entries: BTreeMap<u32, Vec<u8>>,
    /// Preserved unreferenced trailing data from original template archive (if present).
    pub trailing_data: Vec<u8>,
}

impl SeenArchive {
    /// Creates a new, empty in-memory `SeenArchive`.
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
            trailing_data: Vec::new(),
        }
    }

    /// Parses a `Seen.txt` archive directly from an in-memory byte slice.
    pub fn open_memory(data: &[u8]) -> Result<Self, ArchiveError> {
        // Handle empty archive magic
        if data.len() == EMPTY_ARCHIVE_MAGIC.len() && data == EMPTY_ARCHIVE_MAGIC {
            return Ok(Self::new());
        }

        if data.len() < TOC_SIZE_BYTES {
            return Err(ArchiveError::TooSmall {
                expected: TOC_SIZE_BYTES,
                actual: data.len(),
            });
        }

        let mut entries = BTreeMap::new();
        let mut max_end = TOC_SIZE_BYTES;

        for i in 0..TOC_ENTRY_COUNT as u32 {
            let toc_pos = (i as usize) * TOC_ENTRY_SIZE;
            let off = u32::from_le_bytes(data[toc_pos..toc_pos + 4].try_into().unwrap()) as usize;
            let len = u32::from_le_bytes(data[toc_pos + 4..toc_pos + 8].try_into().unwrap()) as usize;

            if len > 0 {
                if off < TOC_SIZE_BYTES || off + len > data.len() {
                    return Err(ArchiveError::InvalidTocEntry {
                        scene_id: i,
                        offset: off as u32,
                        length: len as u32,
                        archive_len: data.len(),
                    });
                }
                entries.insert(i, data[off..off + len].to_vec());
                if off + len > max_end {
                    max_end = off + len;
                }
            }
        }

        let trailing_data = if max_end < data.len() {
            data[max_end..].to_vec()
        } else {
            Vec::new()
        };

        Ok(Self {
            entries,
            trailing_data,
        })
    }

    /// Opens and parses a `Seen.txt` archive from a file on disk into memory.
    pub fn open_file<P: AsRef<Path>>(path: P) -> Result<Self, ArchiveError> {
        let bytes = fs::read(path)?;
        Self::open_memory(&bytes)
    }

    /// Retrieves a reference to the raw scene payload bytes for `scene_id`.
    pub fn get_scene(&self, scene_id: u32) -> Option<&[u8]> {
        self.entries.get(&scene_id).map(|v| v.as_slice())
    }

    /// Retrieves a mutable reference to the raw scene payload bytes for `scene_id`.
    pub fn get_scene_mut(&mut self, scene_id: u32) -> Option<&mut Vec<u8>> {
        self.entries.get_mut(&scene_id)
    }

    /// Inserts or replaces a raw scene entry payload at `scene_id`.
    pub fn insert_scene(&mut self, scene_id: u32, payload: Vec<u8>) {
        self.entries.insert(scene_id, payload);
    }

    /// Removes a scene from the archive, returning its payload if it was present.
    pub fn remove_scene(&mut self, scene_id: u32) -> Option<Vec<u8>> {
        self.entries.remove(&scene_id)
    }

    /// Returns `true` if the archive contains a scene with `scene_id`.
    pub fn contains_scene(&self, scene_id: u32) -> bool {
        self.entries.contains_key(&scene_id)
    }

    /// Returns a list of all scene IDs present in the archive, in ascending numerical order.
    pub fn scene_ids(&self) -> Vec<u32> {
        self.entries.keys().copied().collect()
    }

    /// Returns the number of non-empty scenes in the archive.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the archive contains zero scenes.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Clears all scenes and trailing data from the archive.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.trailing_data.clear();
    }

    /// Assembles the complete, contiguous `Seen.txt` archive in RAM.
    ///
    /// The resulting buffer contains:
    /// 1. 80,000-byte Table of Contents (TOC)
    /// 2. Contiguous scene payloads
    /// 3. Optional preserved trailing unreferenced data
    pub fn write_memory(&self, preserve_trailer: bool) -> Vec<u8> {
        let mut toc = vec![0u8; TOC_SIZE_BYTES];
        let mut body = Vec::new();
        let mut current_offset = TOC_SIZE_BYTES as u32;

        for (scene_id, entry_data) in &self.entries {
            if *scene_id >= TOC_ENTRY_COUNT as u32 {
                continue;
            }

            let offset_bytes = current_offset.to_le_bytes();
            let length_bytes = (entry_data.len() as u32).to_le_bytes();

            let toc_pos = (*scene_id as usize) * TOC_ENTRY_SIZE;
            toc[toc_pos..toc_pos + 4].copy_from_slice(&offset_bytes);
            toc[toc_pos + 4..toc_pos + 8].copy_from_slice(&length_bytes);

            body.extend_from_slice(entry_data);
            current_offset += entry_data.len() as u32;
        }

        let mut archive = toc;
        archive.extend_from_slice(&body);
        if preserve_trailer && !self.trailing_data.is_empty() {
            archive.extend_from_slice(&self.trailing_data);
        }

        archive
    }

    /// Alias for `write_memory`.
    #[inline]
    pub fn pack_to_memory(&self, preserve_trailer: bool) -> Vec<u8> {
        self.write_memory(preserve_trailer)
    }

    /// Writes the packed archive to disk at `path`.
    pub fn write_file<P: AsRef<Path>>(&self, path: P, preserve_trailer: bool) -> Result<(), ArchiveError> {
        let data = self.write_memory(preserve_trailer);
        fs::write(path, data)?;
        Ok(())
    }

    /// Extracts and decompresses a specific scene into its raw uncompressed bytecode and header.
    ///
    /// Handles both compressed and uncompressed archive payloads, Static XOR mask unmasking,
    /// and optional CLANNAD Full Voice (`CFV`) subkey decryption.
    pub fn extract_scene(&self, scene_id: u32, is_cfv: bool) -> Result<Vec<u8>, ArchiveError> {
        let entry = self
            .entries
            .get(&scene_id)
            .ok_or(ArchiveError::SceneNotFound(scene_id))?;

        if entry.len() < 0x2C {
            return Err(ArchiveError::InvalidHeader(format!(
                "SEEN{scene_id:04} entry too small (< 0x2C bytes, got {})",
                entry.len()
            )));
        }

        let data_offset = u32::from_le_bytes(entry[0x20..0x24].try_into().unwrap()) as usize;
        let uncompressed_size = u32::from_le_bytes(entry[0x24..0x28].try_into().unwrap()) as usize;
        let compressed_size = u32::from_le_bytes(entry[0x28..0x2C].try_into().unwrap()) as usize;

        if data_offset > entry.len() {
            return Err(ArchiveError::InvalidHeader(format!(
                "SEEN{scene_id:04} data_offset {data_offset} exceeds entry size {}",
                entry.len()
            )));
        }

        if compressed_size == 0 {
            // Uncompressed scene payload
            let end = (data_offset + uncompressed_size).min(entry.len());
            let mut payload = entry[data_offset..end].to_vec();
            apply_reallive_xor_mask(&mut payload);
            if is_cfv {
                apply_cfv_subkey(&mut payload);
            }
            let mut result = entry[..data_offset].to_vec();
            result.extend_from_slice(&payload);
            return Ok(result);
        }

        // Compressed scene payload
        let end = (data_offset + compressed_size).min(entry.len());
        let mut masked_payload = entry[data_offset..end].to_vec();
        apply_reallive_xor_mask(&mut masked_payload);

        let mut decompressed_body = decompress_reallive_lz77(&masked_payload, uncompressed_size)?;
        if is_cfv {
            apply_cfv_subkey(&mut decompressed_body);
        }

        let mut result = entry[..data_offset].to_vec();
        result.extend_from_slice(&decompressed_body);
        Ok(result)
    }

    /// Compresses and adds/replaces a compiled scene in the archive.
    ///
    /// Takes the raw uncompressed bytecode, compresses it with RealLive LZ77,
    /// applies the static XOR mask (and CFV subkey if enabled), updates header fields
    /// (`data_offset`, `uncompressed_size`, `compressed_size`), and stores the entry.
    pub fn put_scene(
        &mut self,
        scene_id: u32,
        raw_header: &[u8],
        uncompressed_bytecode: &[u8],
        is_cfv: bool,
    ) -> Result<(), ArchiveError> {
        if scene_id >= TOC_ENTRY_COUNT as u32 {
            return Err(ArchiveError::InvalidSceneId(scene_id));
        }

        if raw_header.len() < 0x2C {
            return Err(ArchiveError::InvalidHeader(
                "Header size must be at least 0x2C bytes".to_string(),
            ));
        }

        let mut uncompressed_copy = uncompressed_bytecode.to_vec();
        if is_cfv {
            apply_cfv_subkey(&mut uncompressed_copy);
        }

        let comp_body = compress_reallive_lz77(&uncompressed_copy);
        let comp_size = comp_body.len() + 8;
        let unc_size = uncompressed_bytecode.len();

        let mut payload = Vec::with_capacity(comp_size);
        payload.extend_from_slice(&(comp_size as u32).to_le_bytes());
        payload.extend_from_slice(&(unc_size as u32).to_le_bytes());
        payload.extend_from_slice(&comp_body);

        // Apply RealLive static XOR mask to payload
        apply_reallive_xor_mask(&mut payload);

        // Update header fields
        let header_len = raw_header.len() as u32;
        let payload_len = payload.len() as u32;
        let mut header = raw_header.to_vec();
        header[0x20..0x24].copy_from_slice(&header_len.to_le_bytes()); // data_offset
        header[0x24..0x28].copy_from_slice(&(unc_size as u32).to_le_bytes()); // uncompressed_size
        header[0x28..0x2C].copy_from_slice(&payload_len.to_le_bytes()); // compressed_size

        let mut entry = header;
        entry.extend_from_slice(&payload);
        self.entries.insert(scene_id, entry);

        Ok(())
    }

    /// Unpacks all scenes in the archive to individual files in `out_dir`.
    ///
    /// If `decompress` is true, extracts and decompresses each scene into uncompressed bytecode.
    /// If `decompress` is false, writes raw archive entries.
    /// Returns the number of scenes written.
    pub fn unpack_all<P: AsRef<Path>>(
        &self,
        out_dir: P,
        is_cfv: bool,
        decompress: bool,
    ) -> Result<usize, ArchiveError> {
        let dir = out_dir.as_ref();
        fs::create_dir_all(dir)?;

        let mut count = 0;
        for (&scene_id, entry_data) in &self.entries {
            let filename = format_scene_filename(scene_id);
            let target_path = dir.join(filename);

            if decompress {
                let data = self.extract_scene(scene_id, is_cfv)?;
                fs::write(target_path, data)?;
            } else {
                fs::write(target_path, entry_data)?;
            }
            count += 1;
        }

        Ok(count)
    }

    /// Packs a directory of scene files into a `SeenArchive`.
    ///
    /// Optionally preserves base entries from `template_arc`.
    pub fn pack_from_dir<P: AsRef<Path>>(
        dir: P,
        template_arc: Option<&[u8]>,
        is_cfv: bool,
    ) -> Result<Self, ArchiveError> {
        let mut archive = match template_arc {
            Some(bytes) => Self::open_memory(bytes)?,
            None => Self::new(),
        };

        let dir_path = dir.as_ref();
        if !dir_path.exists() {
            return Err(ArchiveError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Directory {} does not exist", dir_path.display()),
            )));
        }

        for entry in fs::read_dir(dir_path)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                if let Some(file_name) = path.file_name().and_then(|s| s.to_str()) {
                    if let Some(scene_id) = parse_scene_id_from_filename(file_name) {
                        let file_bytes = fs::read(&path)?;
                        if file_bytes.len() >= 0x2C {
                            let data_offset = u32::from_le_bytes(
                                file_bytes[0x20..0x24].try_into().unwrap(),
                            ) as usize;
                            let compressed_size = u32::from_le_bytes(
                                file_bytes[0x28..0x2C].try_into().unwrap(),
                            ) as usize;

                            if compressed_size == 0 && data_offset <= file_bytes.len() {
                                // Raw uncompressed file: re-pack and compress it
                                let header = &file_bytes[..data_offset];
                                let bytecode = &file_bytes[data_offset..];
                                archive.put_scene(scene_id, header, bytecode, is_cfv)?;
                            } else {
                                // Already compressed or packaged entry
                                archive.insert_scene(scene_id, file_bytes);
                            }
                        } else {
                            archive.insert_scene(scene_id, file_bytes);
                        }
                    }
                }
            }
        }

        Ok(archive)
    }
}

/// Parses a scene numeric ID from a filename (e.g. `SEEN0414.TXT`, `seen0414.txt`, `SEEN0414`, `0414`).
pub fn parse_scene_id_from_filename(filename: &str) -> Option<u32> {
    let name = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);

    let trimmed = name
        .trim_end_matches(".TXT")
        .trim_end_matches(".txt")
        .trim_start_matches("SEEN")
        .trim_start_matches("seen");

    trimmed.parse::<u32>().ok().filter(|&id| id < TOC_ENTRY_COUNT as u32)
}

/// Formats a scene ID into canonical RealLive uppercase filename format `SEEN{id:04d}.TXT`.
pub fn format_scene_filename(scene_id: u32) -> String {
    format!("SEEN{:04}.TXT", scene_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_toc_constants() {
        assert_eq!(TOC_ENTRY_COUNT, 10000);
        assert_eq!(TOC_ENTRY_SIZE, 8);
        assert_eq!(TOC_SIZE_BYTES, 80000);
    }

    #[test]
    fn test_filename_parsing() {
        assert_eq!(parse_scene_id_from_filename("SEEN0414.TXT"), Some(414));
        assert_eq!(parse_scene_id_from_filename("seen0415.txt"), Some(415));
        assert_eq!(parse_scene_id_from_filename("SEEN0001"), Some(1));
        assert_eq!(parse_scene_id_from_filename("9999.txt"), Some(9999));
        assert_eq!(parse_scene_id_from_filename("SEEN10000.TXT"), None);
        assert_eq!(parse_scene_id_from_filename("invalid.txt"), None);
        assert_eq!(format_scene_filename(414), "SEEN0414.TXT");
        assert_eq!(format_scene_filename(1), "SEEN0001.TXT");
    }

    #[test]
    fn test_empty_archive() {
        let empty_toc = vec![0u8; TOC_SIZE_BYTES];
        let arc = SeenArchive::open_memory(&empty_toc).unwrap();
        assert_eq!(arc.len(), 0);
        assert!(arc.is_empty());
        assert_eq!(arc.get_scene(1), None);

        let written = arc.write_memory(false);
        assert_eq!(written.len(), TOC_SIZE_BYTES);
        assert_eq!(written, empty_toc);
    }

    #[test]
    fn test_insert_get_remove_scene() {
        let mut arc = SeenArchive::new();
        let scene_data = vec![0xAB; 128];
        arc.insert_scene(414, scene_data.clone());
        assert_eq!(arc.len(), 1);
        assert!(arc.contains_scene(414));
        assert_eq!(arc.get_scene(414), Some(scene_data.as_slice()));
        assert_eq!(arc.scene_ids(), vec![414]);

        let removed = arc.remove_scene(414);
        assert_eq!(removed, Some(scene_data));
        assert_eq!(arc.len(), 0);
        assert!(!arc.contains_scene(414));
    }

    #[test]
    fn test_archive_roundtrip_with_trailer() {
        let mut arc = SeenArchive::new();
        arc.trailing_data = vec![0xDE, 0xAD, 0xBE, 0xEF];

        let s1 = vec![0x11; 200];
        let s2 = vec![0x22; 400];
        arc.insert_scene(1, s1.clone());
        arc.insert_scene(9999, s2.clone());

        let packed = arc.write_memory(true);
        assert_eq!(packed.len(), 80000 + 200 + 400 + 4);

        let loaded = SeenArchive::open_memory(&packed).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.get_scene(1), Some(s1.as_slice()));
        assert_eq!(loaded.get_scene(9999), Some(s2.as_slice()));
        assert_eq!(loaded.trailing_data, vec![0xDE, 0xAD, 0xBE, 0xEF]);
    }

    #[test]
    fn test_put_and_extract_scene() {
        let mut arc = SeenArchive::new();

        // Create mock header of 0x1D0 bytes
        let mut header = vec![0u8; 0x1D0];
        header[0..4].copy_from_slice(&0x1D0u32.to_le_bytes()); // magic
        header[4..8].copy_from_slice(&10002u32.to_le_bytes()); // compiler version

        let bytecode = b"Test bytecode content for RealLive scene 0414!";
        arc.put_scene(414, &header, bytecode, false).unwrap();

        let extracted = arc.extract_scene(414, false).unwrap();
        assert!(extracted.len() >= 0x1D0 + bytecode.len());
        assert_eq!(&extracted[0x1D0..0x1D0 + bytecode.len()], bytecode);
    }

    #[test]
    fn test_put_and_extract_scene_cfv() {
        let mut arc = SeenArchive::new();
        let mut header = vec![0u8; 0x1D0];
        header[0..4].copy_from_slice(&0x1D0u32.to_le_bytes());
        header[4..8].copy_from_slice(&110002u32.to_le_bytes()); // CFV compiler version

        let mut bytecode = vec![0u8; 1000];
        for (i, b) in bytecode.iter_mut().enumerate() {
            *b = (i % 251) as u8;
        }

        arc.put_scene(415, &header, &bytecode, true).unwrap();
        let extracted = arc.extract_scene(415, true).unwrap();
        assert_eq!(&extracted[0x1D0..0x1D0 + bytecode.len()], &bytecode[..]);
    }

    #[test]
    fn test_invalid_toc_offset_rejected() {
        let mut corrupted_toc = vec![0u8; TOC_SIZE_BYTES + 100];
        // Set slot 0 offset to 5000 (< 80000) and length to 50
        corrupted_toc[0..4].copy_from_slice(&5000u32.to_le_bytes());
        corrupted_toc[4..8].copy_from_slice(&50u32.to_le_bytes());

        assert!(SeenArchive::open_memory(&corrupted_toc).is_err());
    }

    #[test]
    fn test_invalid_toc_length_out_of_bounds_rejected() {
        let mut corrupted_toc = vec![0u8; TOC_SIZE_BYTES + 100];
        // Set slot 1 offset to 80000 and length to 500 (> total size 80100)
        corrupted_toc[8..12].copy_from_slice(&80000u32.to_le_bytes());
        corrupted_toc[12..16].copy_from_slice(&500u32.to_le_bytes());

        assert!(SeenArchive::open_memory(&corrupted_toc).is_err());
    }

    #[test]
    fn test_legacy_empty_archive_magic() {
        let magic_arc = SeenArchive::open_memory(EMPTY_ARCHIVE_MAGIC).unwrap();
        assert_eq!(magic_arc.len(), 0);
        assert!(magic_arc.is_empty());
    }

    #[test]
    fn test_unpack_all_and_pack_from_dir_roundtrip() {
        let temp_dir = tempfile::tempdir().unwrap();
        let unpack_path = temp_dir.path().join("unpacked");

        let mut arc = SeenArchive::new();
        let mut header = vec![0u8; 0x1D0];
        header[0..4].copy_from_slice(&0x1D0u32.to_le_bytes());
        header[4..8].copy_from_slice(&10002u32.to_le_bytes());

        arc.put_scene(1, &header, b"Scene 1 body", false).unwrap();
        arc.put_scene(414, &header, b"Scene 414 body", false).unwrap();
        arc.put_scene(9999, &header, b"Scene 9999 body", false).unwrap();

        // Unpack raw entries
        let count = arc.unpack_all(&unpack_path, false, false).unwrap();
        assert_eq!(count, 3);

        // Repack from directory
        let repacked = SeenArchive::pack_from_dir(&unpack_path, None, false).unwrap();
        assert_eq!(repacked.len(), 3);
        assert!(repacked.contains_scene(1));
        assert!(repacked.contains_scene(414));
        assert!(repacked.contains_scene(9999));
    }

    #[test]
    fn test_large_50_scenes_in_memory_packing() {
        let mut arc = SeenArchive::new();
        for i in 0..50u32 {
            let mut payload = vec![0u8; 100 + (i as usize) * 10];
            payload[0] = (i & 0xFF) as u8;
            arc.insert_scene(i * 100 + 1, payload);
        }

        assert_eq!(arc.len(), 50);
        let packed = arc.write_memory(false);
        let loaded = SeenArchive::open_memory(&packed).unwrap();
        assert_eq!(loaded.len(), 50);
        for i in 0..50u32 {
            let scene_id = i * 100 + 1;
            assert!(loaded.contains_scene(scene_id));
            let data = loaded.get_scene(scene_id).unwrap();
            assert_eq!(data.len(), 100 + (i as usize) * 10);
            assert_eq!(data[0], (i & 0xFF) as u8);
        }
    }
}
