//! In-Memory Seen.txt Archive, LZ77 Compression & RealLive XOR Engine.
//!
//! This module provides:
//! - Pure in-memory Table of Contents (TOC) management for `Seen.txt` (10,000 slots × 8 bytes = 80,000 bytes).
//! - RealLive LZ77 ring buffer compression and decompression (4096-byte window, match lengths 2..17).
//! - RealLive 256-byte static XOR encryption mask & CLANNAD Full Voice (CFV) subkey handling.
//! - Direct in-memory unpack, repack, and scene insertion without external tools or temporary files.

pub mod container;
pub mod crypto;
pub mod lz77;

pub use container::{
    format_scene_filename, parse_scene_id_from_filename, SeenArchive, SeenTocEntry,
    EMPTY_ARCHIVE_MAGIC, TOC_ENTRY_COUNT, TOC_ENTRY_SIZE, TOC_SIZE_BYTES,
};
pub use crypto::{
    apply_cfv_subkey, apply_reallive_xor_mask, apply_xor_subkeys, XorSubkey, CFV_LENGTH,
    CFV_OFFSET, KEY_CFV, REALLIVE_XOR_MASK,
};
pub use lz77::{
    compress_reallive_lz77, compress_reallive_lz77_with_header, decompress_reallive_lz77,
    decompress_reallive_lz77_auto, ArchiveError, LZ77_MAX_DISTANCE, LZ77_MAX_MATCH,
    LZ77_MIN_MATCH, LZ77_WINDOW_SIZE, REVERSE_BITS_TABLE,
};

/// Compresses uncompressed bytecode with RealLive LZ77 and applies the XOR encryption mask.
///
/// If `is_cfv` is true, the secondary 16-byte CLANNAD Full Voice subkey is applied before compression.
pub fn compress_and_encrypt(uncompressed: &[u8], is_cfv: bool) -> Result<Vec<u8>, ArchiveError> {
    let mut uncompressed_copy = uncompressed.to_vec();
    if is_cfv {
        apply_cfv_subkey(&mut uncompressed_copy);
    }

    let comp_body = compress_reallive_lz77(&uncompressed_copy);
    let comp_size = comp_body.len() + 8;
    let unc_size = uncompressed.len();

    let mut payload = Vec::with_capacity(comp_size);
    payload.extend_from_slice(&(comp_size as u32).to_le_bytes());
    payload.extend_from_slice(&(unc_size as u32).to_le_bytes());
    payload.extend_from_slice(&comp_body);

    apply_reallive_xor_mask(&mut payload);
    Ok(payload)
}

/// Decrypts the RealLive XOR mask and decompresses the RealLive LZ77 stream into raw bytecode.
///
/// If `is_cfv` is true, the secondary 16-byte CLANNAD Full Voice subkey is reversed after decompression.
pub fn decrypt_and_decompress(compressed: &[u8], is_cfv: bool) -> Result<Vec<u8>, ArchiveError> {
    if compressed.len() < 8 {
        return Err(ArchiveError::TooSmall {
            expected: 8,
            actual: compressed.len(),
        });
    }

    let mut unmasked = compressed.to_vec();
    apply_reallive_xor_mask(&mut unmasked);

    let unc_size = u32::from_le_bytes(unmasked[4..8].try_into().unwrap()) as usize;
    let mut decompressed = decompress_reallive_lz77(&unmasked, unc_size)?;

    if is_cfv {
        apply_cfv_subkey(&mut decompressed);
    }

    Ok(decompressed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compress_encrypt_roundtrip_standard() {
        let plain = b"Scenario bytecode payload for CLANNAD standard edition 1.2.6.2";
        let encrypted = compress_and_encrypt(plain, false).expect("Compress and encrypt");
        assert_ne!(&encrypted[..], &plain[..]);

        let decrypted = decrypt_and_decompress(&encrypted, false).expect("Decrypt and decompress");
        assert_eq!(&decrypted[..], &plain[..]);
    }

    #[test]
    fn test_compress_encrypt_roundtrip_cfv() {
        let mut plain = vec![0u8; 1024];
        for (i, b) in plain.iter_mut().enumerate() {
            *b = (i % 253) as u8;
        }

        let encrypted = compress_and_encrypt(&plain, true).expect("Compress and encrypt CFV");
        assert_ne!(&encrypted[..], &plain[..]);

        let decrypted = decrypt_and_decompress(&encrypted, true).expect("Decrypt and decompress CFV");
        assert_eq!(decrypted, plain);
    }

    #[test]
    fn test_empty_compress_encrypt_roundtrip() {
        let plain = b"";
        let encrypted = compress_and_encrypt(plain, false).unwrap();
        assert_eq!(encrypted.len(), 8);

        let decrypted = decrypt_and_decompress(&encrypted, false).unwrap();
        assert_eq!(decrypted, Vec::<u8>::new());
    }
}
