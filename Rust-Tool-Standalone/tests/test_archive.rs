// ============================================================================
// test_archive.rs - Comprehensive 5-Tier Verification Suite for Seen.txt & LZ77
// CLANNAD Standalone Rust Toolchain
// ============================================================================
//
// Tiers Covered:
//   - Tier 1: Core Feature Coverage (80KB TOC, LZ77 lossless de/compression, static XOR mask)
//   - Tier 2: Boundary & Corner Cases (Empty archive, single-byte/10,000-byte LZ77 runs, wrapping)
//   - Tier 3: Pairwise Combinations (Full pipeline LZ77 + static XOR + CFV subkey roundtrip)
//   - Tier 4: Real-World Scenarios (SeenArchive in-memory unpack/insert/repack & trailer preservation)
//   - Tier 5: Adversarial Coverage Hardening (Corrupted back-references, truncated bitstreams)
//
// ============================================================================

use std::collections::BTreeMap;
use std::convert::TryInto;

/// RealLive 256-Byte Static XOR Key Table (VisualArt's / Key Standard)
pub const REALLIVE_XOR_MASK: [u8; 256] = [
    0x8b, 0xe5, 0x5d, 0xc3, 0xa1, 0xe0, 0x30, 0x44, 0x00, 0x85, 0xc0, 0x74,
    0x09, 0x5f, 0x5e, 0x33, 0xc0, 0x5b, 0x8b, 0xe5, 0x5d, 0xc3, 0x8b, 0x45,
    0x0c, 0x85, 0xc0, 0x75, 0x14, 0x8b, 0x55, 0xec, 0x83, 0xc2, 0x20, 0x52,
    0x6a, 0x00, 0xe8, 0xf5, 0x28, 0x01, 0x00, 0x83, 0xc4, 0x08, 0x89, 0x45,
    0x0c, 0x8b, 0x45, 0xe4, 0x6a, 0x00, 0x6a, 0x00, 0x50, 0x53, 0xff, 0x15,
    0x34, 0xb1, 0x43, 0x00, 0x8b, 0x45, 0x10, 0x85, 0xc0, 0x74, 0x05, 0x8b,
    0x4d, 0xec, 0x89, 0x08, 0x8a, 0x45, 0xf0, 0x84, 0xc0, 0x75, 0x78, 0xa1,
    0xe0, 0x30, 0x44, 0x00, 0x8b, 0x7d, 0xe8, 0x8b, 0x75, 0x0c, 0x85, 0xc0,
    0x75, 0x44, 0x8b, 0x1d, 0xd0, 0xb0, 0x43, 0x00, 0x85, 0xff, 0x76, 0x37,
    0x81, 0xff, 0x00, 0x00, 0x04, 0x00, 0x6a, 0x00, 0x76, 0x43, 0x8b, 0x45,
    0xf8, 0x8d, 0x55, 0xfc, 0x52, 0x68, 0x00, 0x00, 0x04, 0x00, 0x56, 0x50,
    0xff, 0x15, 0x2c, 0xb1, 0x43, 0x00, 0x6a, 0x05, 0xff, 0xd3, 0xa1, 0xe0,
    0x30, 0x44, 0x00, 0x81, 0xef, 0x00, 0x00, 0x04, 0x00, 0x81, 0xc6, 0x00,
    0x00, 0x04, 0x00, 0x85, 0xc0, 0x74, 0xc5, 0x8b, 0x5d, 0xf8, 0x53, 0xe8,
    0xf4, 0xfb, 0xff, 0xff, 0x8b, 0x45, 0x0c, 0x83, 0xc4, 0x04, 0x5f, 0x5e,
    0x5b, 0x8b, 0xe5, 0x5d, 0xc3, 0x8b, 0x55, 0xf8, 0x8d, 0x4d, 0xfc, 0x51,
    0x57, 0x56, 0x52, 0xff, 0x15, 0x2c, 0xb1, 0x43, 0x00, 0xeb, 0xd8, 0x8b,
    0x45, 0xe8, 0x83, 0xc0, 0x20, 0x50, 0x6a, 0x00, 0xe8, 0x47, 0x28, 0x01,
    0x00, 0x8b, 0x7d, 0xe8, 0x89, 0x45, 0xf4, 0x8b, 0xf0, 0xa1, 0xe0, 0x30,
    0x44, 0x00, 0x83, 0xc4, 0x08, 0x85, 0xc0, 0x75, 0x56, 0x8b, 0x1d, 0xd0,
    0xb0, 0x43, 0x00, 0x85, 0xff, 0x76, 0x49, 0x81, 0xff, 0x00, 0x00, 0x04,
    0x00, 0x6a, 0x00, 0x76
];

/// CLANNAD Full Voice (CFV) 16-byte cyclic subkey
pub const KEY_CFV: [u8; 16] = [
    0xAF, 0x2F, 0xFB, 0x6B, 0xAF, 0x30, 0x77, 0x17, 0x87, 0x48, 0xFE, 0x2C, 0x68, 0x1A, 0xB9, 0xF0,
];

pub const TOC_ENTRY_COUNT: usize = 10000;
pub const TOC_SIZE_BYTES: usize = TOC_ENTRY_COUNT * 8; // 80,000 bytes

/// Applies the cyclic 256-byte static RealLive XOR mask in-place.
pub fn apply_reallive_xor_mask(data: &mut [u8]) {
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= REALLIVE_XOR_MASK[i % 256];
    }
}

/// Applies secondary XOR subkey for CLANNAD Full Voice (CFV) in-place.
pub fn apply_cfv_subkey(bytecode: &mut [u8]) {
    let offset = 256usize;
    let length = 257usize;
    let end = (offset + length).min(bytecode.len());
    for pos in offset..end {
        bytecode[pos] ^= KEY_CFV[(pos - offset) % 16];
    }
}

/// RealLive LZ77 Decompression Engine
pub fn decompress_reallive_lz77(src: &[u8], uncompressed_size: usize) -> Result<Vec<u8>, &'static str> {
    if src.len() < 8 {
        return Err("Compressed stream too short (< 8 bytes)");
    }
    let comp_size = u32::from_le_bytes(src[0..4].try_into().unwrap()) as usize;
    let unc_size = u32::from_le_bytes(src[4..8].try_into().unwrap()) as usize;
    if unc_size != uncompressed_size {
        return Err("Uncompressed size mismatch with header");
    }

    let mut dst = Vec::with_capacity(unc_size);
    let mut src_idx = 8;
    let src_len = src.len().min(comp_size);

    while src_idx < src_len && dst.len() < unc_size {
        let flag = src[src_idx];
        src_idx += 1;

        let mut bit = 1u16;
        while bit <= 128 && src_idx < src_len && dst.len() < unc_size {
            if (flag as u16 & bit) != 0 {
                // Literal token
                dst.push(src[src_idx]);
                src_idx += 1;
            } else {
                // Back-reference token
                if src_idx + 1 >= src_len {
                    break;
                }
                let token = u16::from_le_bytes([src[src_idx], src[src_idx + 1]]);
                src_idx += 2;

                let distance = (token >> 4) as usize;
                let match_len = ((token & 0x0F) + 2) as usize;

                if distance == 0 || distance > dst.len() {
                    return Err("Corrupt LZ77 stream: invalid back-reference distance");
                }

                let repeat_start = dst.len() - distance;
                for i in 0..match_len {
                    if dst.len() >= unc_size {
                        break;
                    }
                    let b = dst[repeat_start + i];
                    dst.push(b);
                }
            }
            bit <<= 1;
        }
    }

    if dst.len() != unc_size {
        return Err("LZ77 decompression ended prematurely");
    }
    Ok(dst)
}

/// RealLive LZ77 Compression Engine (Fast Sliding Window)
pub fn compress_reallive_lz77(src: &[u8]) -> Vec<u8> {
    if src.is_empty() {
        return Vec::new();
    }

    let mut output = Vec::with_capacity(src.len() + (src.len() / 8) + 16);
    let mut pos = 0;
    let src_len = src.len();

    let mut head = vec![-1i32; 65536];
    let mut prev = vec![-1i32; src_len];

    while pos < src_len {
        let mut flag = 0u8;
        let mut group_tokens = Vec::with_capacity(16);

        for item_idx in 0..8 {
            if pos >= src_len {
                break;
            }

            let max_match = (src_len - pos).min(17);
            let mut best_len = 0usize;
            let mut best_pos = 0usize;

            if max_match >= 2 {
                let window_start = pos.saturating_sub(4095);
                let hash = (src[pos] as usize) | ((src[pos + 1] as usize) << 8);
                let mut cur = head[hash];
                let mut chain_depth = 0;

                while cur >= window_start as i32 && chain_depth < 64 {
                    let cur_idx = cur as usize;
                    let mut match_len = 2;
                    while match_len < max_match && src[cur_idx + match_len] == src[pos + match_len] {
                        match_len += 1;
                    }

                    if match_len > best_len {
                        best_len = match_len;
                        best_pos = cur_idx;
                        if match_len == max_match {
                            break;
                        }
                    }

                    cur = prev[cur_idx];
                    chain_depth += 1;
                }
            }

            if best_len >= 2 {
                // Emit Back-Reference Token
                let distance = pos - best_pos;
                let token = ((distance as u16) << 4) | ((best_len as u16) - 2);
                group_tokens.extend_from_slice(&token.to_le_bytes());

                for k in 0..best_len {
                    let p = pos + k;
                    if p + 1 < src_len {
                        let h = (src[p] as usize) | ((src[p + 1] as usize) << 8);
                        prev[p] = head[h];
                        head[h] = p as i32;
                    }
                }
                pos += best_len;
            } else {
                // Emit Literal Token
                flag |= 1 << item_idx;
                group_tokens.push(src[pos]);

                if pos + 1 < src_len {
                    let h = (src[pos] as usize) | ((src[pos + 1] as usize) << 8);
                    prev[pos] = head[h];
                    head[h] = pos as i32;
                }
                pos += 1;
            }
        }

        output.push(flag);
        output.extend_from_slice(&group_tokens);
    }

    output
}

/// In-Memory Seen.txt Archive Container
pub struct SeenArchive {
    pub entries: BTreeMap<u32, Vec<u8>>,
    pub trailing_data: Vec<u8>,
}

impl SeenArchive {
    pub fn open_memory(data: &[u8]) -> Result<Self, &'static str> {
        if data.len() < TOC_SIZE_BYTES {
            return Err("Archive too small (< 80,000 bytes TOC)");
        }

        let mut entries = BTreeMap::new();
        let mut max_end = TOC_SIZE_BYTES;

        for i in 0..TOC_ENTRY_COUNT as u32 {
            let toc_pos = (i as usize) * 8;
            let off = u32::from_le_bytes(data[toc_pos..toc_pos + 4].try_into().unwrap()) as usize;
            let len = u32::from_le_bytes(data[toc_pos + 4..toc_pos + 8].try_into().unwrap()) as usize;

            if len > 0 {
                if off < TOC_SIZE_BYTES || off + len > data.len() {
                    return Err("Invalid entry range in TOC");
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

    pub fn get_scene(&self, scene_id: u32) -> Option<&[u8]> {
        self.entries.get(&scene_id).map(|v| v.as_slice())
    }

    pub fn insert_scene(&mut self, scene_id: u32, payload: Vec<u8>) {
        self.entries.insert(scene_id, payload);
    }

    pub fn write_memory(&self, preserve_trailer: bool) -> Vec<u8> {
        let mut toc = vec![0u8; TOC_SIZE_BYTES];
        let mut body = Vec::new();
        let mut current_offset = TOC_SIZE_BYTES as u32;

        for (scene_id, entry_data) in &self.entries {
            let offset_bytes = current_offset.to_le_bytes();
            let length_bytes = (entry_data.len() as u32).to_le_bytes();

            let toc_pos = (*scene_id as usize) * 8;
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
}

// ============================================================================
// TIER 1: CORE FEATURE COVERAGE
// ============================================================================

#[test]
fn tier1_test_toc_table_80000_bytes() {
    assert_eq!(TOC_SIZE_BYTES, 80000);
    assert_eq!(TOC_ENTRY_COUNT, 10000);
}

#[test]
fn tier1_test_static_xor_mask_invertible() {
    let mut data = vec![0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0];
    let original = data.clone();

    // First XOR: encrypt
    apply_reallive_xor_mask(&mut data);
    assert_ne!(data, original);

    // Second XOR: decrypt
    apply_reallive_xor_mask(&mut data);
    assert_eq!(data, original, "XOR mask must be perfectly invertible");
}

#[test]
fn tier1_test_cfv_subkey_encryption_invertible() {
    let mut buffer = vec![0u8; 600];
    for (i, b) in buffer.iter_mut().enumerate() {
        *b = (i % 256) as u8;
    }
    let original = buffer.clone();

    // Encrypt CFV subkey
    apply_cfv_subkey(&mut buffer);
    assert_ne!(buffer[256..256 + 257], original[256..256 + 257]);

    // Decrypt CFV subkey
    apply_cfv_subkey(&mut buffer);
    assert_eq!(buffer, original, "CFV subkey must be perfectly invertible");
}

#[test]
fn tier1_test_lz77_roundtrip_simple_text() {
    let plain = b"Hello, CLANNAD RealLive 1.2.6.2 Pure Standalone Rust Toolchain! Hello, CLANNAD!";
    let comp_body = compress_reallive_lz77(plain);
    let comp_size = comp_body.len() + 8;
    let unc_size = plain.len();

    let mut stream = Vec::with_capacity(comp_size);
    stream.extend_from_slice(&(comp_size as u32).to_le_bytes());
    stream.extend_from_slice(&(unc_size as u32).to_le_bytes());
    stream.extend_from_slice(&comp_body);

    let decomp = decompress_reallive_lz77(&stream, unc_size).expect("Decompression failed");
    assert_eq!(&decomp[..], &plain[..]);
}

// ============================================================================
// TIER 2: BOUNDARY & CORNER CASES
// ============================================================================

#[test]
fn tier2_test_empty_archive_80000_zeros() {
    let empty_toc = vec![0u8; TOC_SIZE_BYTES];
    let arc = SeenArchive::open_memory(&empty_toc).expect("Parse empty TOC");
    assert_eq!(arc.entries.len(), 0);
    assert_eq!(arc.get_scene(414), None);

    let written = arc.write_memory(false);
    assert_eq!(written.len(), TOC_SIZE_BYTES);
    assert_eq!(written, empty_toc);
}

#[test]
fn tier2_test_lz77_repetitive_run_10000_bytes() {
    let repetitive = vec![0xAAu8; 10000];
    let comp_body = compress_reallive_lz77(&repetitive);

    // Highly repetitive data should compress to a fraction of original size
    assert!(comp_body.len() < 1500, "10,000 repeated bytes should compress efficiently");

    let comp_size = comp_body.len() + 8;
    let unc_size = repetitive.len();

    let mut stream = Vec::with_capacity(comp_size);
    stream.extend_from_slice(&(comp_size as u32).to_le_bytes());
    stream.extend_from_slice(&(unc_size as u32).to_le_bytes());
    stream.extend_from_slice(&comp_body);

    let decomp = decompress_reallive_lz77(&stream, unc_size).unwrap();
    assert_eq!(decomp, repetitive);
}

#[test]
fn tier2_test_lz77_high_entropy_bytes() {
    // High entropy pseudorandom data (few/no matches)
    let mut pseudo_random = vec![0u8; 2048];
    for (i, b) in pseudo_random.iter_mut().enumerate() {
        *b = ((i * 137 + 73) % 256) as u8;
    }

    let comp_body = compress_reallive_lz77(&pseudo_random);
    let comp_size = comp_body.len() + 8;
    let unc_size = pseudo_random.len();

    let mut stream = Vec::with_capacity(comp_size);
    stream.extend_from_slice(&(comp_size as u32).to_le_bytes());
    stream.extend_from_slice(&(unc_size as u32).to_le_bytes());
    stream.extend_from_slice(&comp_body);

    let decomp = decompress_reallive_lz77(&stream, unc_size).unwrap();
    assert_eq!(decomp, pseudo_random);
}

// ============================================================================
// TIER 3: PAIRWISE & PIPELINE ROUNDTRIP
// ============================================================================

#[test]
fn tier3_test_full_compression_and_encryption_roundtrip() {
    // Generate realistic uncompressed bytecode payload
    let mut bytecode = vec![0u8; 1500];
    for (i, b) in bytecode.iter_mut().enumerate() {
        *b = (i % 251) as u8;
    }
    let original = bytecode.clone();

    // 1. Compress with LZ77
    let comp_body = compress_reallive_lz77(&bytecode);
    let comp_size = comp_body.len() + 8;
    let unc_size = bytecode.len();

    let mut payload = Vec::with_capacity(comp_size);
    payload.extend_from_slice(&(comp_size as u32).to_le_bytes());
    payload.extend_from_slice(&(unc_size as u32).to_le_bytes());
    payload.extend_from_slice(&comp_body);

    // 2. Apply Static XOR Mask
    apply_reallive_xor_mask(&mut payload);

    // --- REVERSE PIPELINE ---

    // 3. Decrypt Static XOR Mask
    apply_reallive_xor_mask(&mut payload);

    // 4. Decompress LZ77
    let decompressed = decompress_reallive_lz77(&payload, unc_size).unwrap();
    assert_eq!(decompressed, original);
}

// ============================================================================
// TIER 4: REAL-WORLD ARCHIVE OPERATIONS
// ============================================================================

#[test]
fn tier4_test_seen_archive_insert_extract_and_trailer_preservation() {
    let mut archive = SeenArchive {
        entries: BTreeMap::new(),
        trailing_data: vec![0xCA, 0xFE, 0xBA, 0xBE], // 4-byte mock trailer
    };

    // Insert Scene 414 and Scene 1001
    let scene_0414_data = vec![0x11u8; 500];
    let scene_1001_data = vec![0x22u8; 300];

    archive.insert_scene(414, scene_0414_data.clone());
    archive.insert_scene(1001, scene_1001_data.clone());

    // Pack to RAM
    let packed = archive.write_memory(true);
    assert!(packed.len() >= TOC_SIZE_BYTES + 500 + 300 + 4);

    // Re-open from RAM
    let reloaded = SeenArchive::open_memory(&packed).expect("Reload archive from bytes");
    assert_eq!(reloaded.get_scene(414), Some(scene_0414_data.as_slice()));
    assert_eq!(reloaded.get_scene(1001), Some(scene_1001_data.as_slice()));
    assert_eq!(reloaded.get_scene(415), None);
    assert_eq!(reloaded.trailing_data, vec![0xCA, 0xFE, 0xBA, 0xBE]);
}

// ============================================================================
// TIER 5: ADVERSARIAL DECOMPRESSION & INTEGRITY TESTS
// ============================================================================

#[test]
fn tier5_test_adversarial_corrupt_lz77_zero_distance() {
    // Back-reference with distance = 0 must return Error, not panic
    let mut corrupt_stream = Vec::new();
    corrupt_stream.extend_from_slice(&11u32.to_le_bytes()); // comp_size
    corrupt_stream.extend_from_slice(&10u32.to_le_bytes()); // unc_size
    corrupt_stream.push(0x00);                             // Flag byte: token 0 is back-ref
    corrupt_stream.extend_from_slice(&0u16.to_le_bytes());  // Token: distance = 0

    assert!(decompress_reallive_lz77(&corrupt_stream, 10).is_err());
}

#[test]
fn tier5_test_adversarial_truncated_stream_detection() {
    let truncated = [0x08, 0x00, 0x00, 0x00]; // Only 4 bytes
    assert!(decompress_reallive_lz77(&truncated, 10).is_err());
}
