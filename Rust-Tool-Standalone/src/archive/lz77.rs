//! RealLive LZ77 Ring Buffer Compressor and Decompressor.
//!
//! Implements the exact RealLive scenario byte compression algorithm:
//! - Sliding window: 4096 bytes (`0x1000`)
//! - Max match distance: 4095 bytes (`0x0FFF`)
//! - Match length: 2 to 17 bytes (encoded as 4 bits `match_len - 2`)
//! - Control flag byte: 8 items per byte, bit $i = 1$ for literal, bit $i = 0$ for 2-byte back-reference.
//! - Header prefix: 8 bytes LE `[compressed_size: u32][uncompressed_size: u32]`.

use std::fmt;

/// RealLive LZ77 Sliding Window Size (4,096 bytes).
pub const LZ77_WINDOW_SIZE: usize = 4096;

/// Maximum backward match distance (4,095 bytes).
pub const LZ77_MAX_DISTANCE: usize = 4095;

/// Minimum match length required to emit a back-reference (2 bytes).
pub const LZ77_MIN_MATCH: usize = 2;

/// Maximum match length encoded in a single back-reference token (17 bytes).
pub const LZ77_MAX_MATCH: usize = 17;

/// 256-entry lookup table for reversing bits in a byte (matching C++ `reverseBits[256]`).
pub const REVERSE_BITS_TABLE: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = (i as u8).reverse_bits();
        i += 1;
    }
    table
};

/// Errors encountered during archive or LZ77 compression/decompression operations.
#[derive(Debug)]
pub enum ArchiveError {
    Io(std::io::Error),
    TooSmall { expected: usize, actual: usize },
    InvalidTocEntry { scene_id: u32, offset: u32, length: u32, archive_len: usize },
    CorruptStream(&'static str),
    SizeMismatch { header_unc: usize, expected_unc: usize },
    SceneNotFound(u32),
    InvalidSceneId(u32),
    InvalidHeader(String),
    Other(String),
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::TooSmall { expected, actual } => {
                write!(f, "Data too small: expected at least {expected} bytes, got {actual}")
            }
            Self::InvalidTocEntry { scene_id, offset, length, archive_len } => {
                write!(
                    f,
                    "Invalid TOC entry for SEEN{scene_id:04}: offset {offset}, length {length} exceeds archive size {archive_len}"
                )
            }
            Self::CorruptStream(msg) => write!(f, "Corrupt LZ77 stream: {msg}"),
            Self::SizeMismatch { header_unc, expected_unc } => {
                write!(
                    f,
                    "Uncompressed size mismatch: header declares {header_unc}, expected {expected_unc}"
                )
            }
            Self::SceneNotFound(id) => write!(f, "Scene SEEN{id:04} not found in archive"),
            Self::InvalidSceneId(id) => write!(f, "Invalid scene ID {id} (must be 0..9999)"),
            Self::InvalidHeader(msg) => write!(f, "Invalid scene header: {msg}"),
            Self::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for ArchiveError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ArchiveError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<&'static str> for ArchiveError {
    fn from(s: &'static str) -> Self {
        Self::CorruptStream(s)
    }
}

/// Decompresses a RealLive LZ77 byte stream with an 8-byte prefix into uncompressed raw bytes.
///
/// # Format:
/// - `src[0..4]`: 32-bit LE `compressed_size` (total length including the 8-byte header).
/// - `src[4..8]`: 32-bit LE `uncompressed_size`.
/// - `src[8..]`: Flag-controlled token stream.
pub fn decompress_reallive_lz77(src: &[u8], uncompressed_size: usize) -> Result<Vec<u8>, ArchiveError> {
    if src.len() < 8 {
        return Err(ArchiveError::TooSmall {
            expected: 8,
            actual: src.len(),
        });
    }

    let comp_size = u32::from_le_bytes(src[0..4].try_into().unwrap()) as usize;
    let unc_size = u32::from_le_bytes(src[4..8].try_into().unwrap()) as usize;

    if unc_size != uncompressed_size {
        return Err(ArchiveError::SizeMismatch {
            header_unc: unc_size,
            expected_unc: uncompressed_size,
        });
    }

    if unc_size == 0 {
        return Ok(Vec::new());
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
                // Literal token: 1 raw byte
                dst.push(src[src_idx]);
                src_idx += 1;
            } else {
                // Back-reference token: 2 bytes little-endian
                if src_idx + 1 >= src_len {
                    return Err(ArchiveError::CorruptStream(
                        "Truncated back-reference token in LZ77 stream",
                    ));
                }
                let token = u16::from_le_bytes([src[src_idx], src[src_idx + 1]]);
                src_idx += 2;

                let distance = (token >> 4) as usize;
                let match_len = ((token & 0x0F) + 2) as usize;

                if distance == 0 || distance > dst.len() {
                    return Err(ArchiveError::CorruptStream(
                        "Invalid back-reference distance (zero or out of window)",
                    ));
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
        return Err(ArchiveError::CorruptStream(
            "LZ77 decompression ended prematurely before reaching uncompressed size",
        ));
    }

    Ok(dst)
}

/// Decompresses a RealLive LZ77 stream reading the expected uncompressed size directly from header.
pub fn decompress_reallive_lz77_auto(src: &[u8]) -> Result<Vec<u8>, ArchiveError> {
    if src.len() < 8 {
        return Err(ArchiveError::TooSmall {
            expected: 8,
            actual: src.len(),
        });
    }
    let unc_size = u32::from_le_bytes(src[4..8].try_into().unwrap()) as usize;
    decompress_reallive_lz77(src, unc_size)
}

/// Compresses a slice of uncompressed bytecode into a raw RealLive LZ77 bitstream (without 8-byte header).
///
/// Uses a sliding hash-chain match finder over a 4096-byte window, matching up to 17 bytes per back-reference.
pub fn compress_reallive_lz77(src: &[u8]) -> Vec<u8> {
    if src.is_empty() {
        return Vec::new();
    }

    let src_len = src.len();
    let mut output = Vec::with_capacity(src_len + (src_len / 8) + 16);
    let mut pos = 0;

    // 2-byte hash table for fast sliding window match lookup (65,536 entries)
    let mut head = vec![-1i32; 65536];
    let mut prev = vec![-1i32; src_len];

    while pos < src_len {
        let mut flag = 0u8;
        let mut group_tokens = Vec::with_capacity(16);

        for item_idx in 0..8 {
            if pos >= src_len {
                break;
            }

            let max_match = (src_len - pos).min(LZ77_MAX_MATCH);
            let mut best_len = 0usize;
            let mut best_pos = 0usize;

            if max_match >= LZ77_MIN_MATCH {
                let window_start = pos.saturating_sub(LZ77_MAX_DISTANCE);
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

            if best_len >= LZ77_MIN_MATCH {
                // Emit Back-Reference Token: 2 bytes little-endian
                let distance = pos - best_pos;
                let token = ((distance as u16) << 4) | ((best_len as u16) - 2);
                group_tokens.extend_from_slice(&token.to_le_bytes());

                // Update hash chain for consumed bytes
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
                // Emit Literal Token: 1 raw byte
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

/// Compresses uncompressed bytecode into a complete RealLive LZ77 stream with the 8-byte LE prefix header.
pub fn compress_reallive_lz77_with_header(src: &[u8]) -> Vec<u8> {
    let comp_body = compress_reallive_lz77(src);
    let comp_size = comp_body.len() + 8;
    let unc_size = src.len();

    let mut stream = Vec::with_capacity(comp_size);
    stream.extend_from_slice(&(comp_size as u32).to_le_bytes());
    stream.extend_from_slice(&(unc_size as u32).to_le_bytes());
    stream.extend_from_slice(&comp_body);
    stream
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reverse_bits_table() {
        for i in 0..256 {
            assert_eq!(REVERSE_BITS_TABLE[i], (i as u8).reverse_bits());
        }
    }

    #[test]
    fn test_lz77_empty() {
        let plain = b"";
        let stream = compress_reallive_lz77_with_header(plain);
        assert_eq!(stream.len(), 8);
        assert_eq!(u32::from_le_bytes(stream[0..4].try_into().unwrap()), 8);
        assert_eq!(u32::from_le_bytes(stream[4..8].try_into().unwrap()), 0);

        let decomp = decompress_reallive_lz77(&stream, 0).unwrap();
        assert_eq!(decomp, Vec::<u8>::new());
    }

    #[test]
    fn test_lz77_roundtrip_simple() {
        let plain = b"Hello, CLANNAD RealLive 1.2.6.2 Pure Standalone Rust Toolchain! Hello, CLANNAD!";
        let stream = compress_reallive_lz77_with_header(plain);
        let decomp = decompress_reallive_lz77(&stream, plain.len()).unwrap();
        assert_eq!(&decomp[..], &plain[..]);

        let auto_decomp = decompress_reallive_lz77_auto(&stream).unwrap();
        assert_eq!(&auto_decomp[..], &plain[..]);
    }

    #[test]
    fn test_lz77_roundtrip_long_run() {
        let plain = vec![0x33u8; 8192];
        let stream = compress_reallive_lz77_with_header(&plain);
        assert!(stream.len() < 1200); // Massive compression on runs
        let decomp = decompress_reallive_lz77(&stream, plain.len()).unwrap();
        assert_eq!(decomp, plain);
    }

    #[test]
    fn test_lz77_corrupted_short_stream() {
        let short = [0x01, 0x02, 0x03];
        assert!(decompress_reallive_lz77(&short, 10).is_err());
    }

    #[test]
    fn test_lz77_corrupted_size_mismatch() {
        let plain = b"Testing size mismatch header";
        let stream = compress_reallive_lz77_with_header(plain);
        assert!(decompress_reallive_lz77(&stream, plain.len() + 10).is_err());
    }

    #[test]
    fn test_lz77_corrupted_zero_distance() {
        let mut corrupt_stream = Vec::new();
        corrupt_stream.extend_from_slice(&11u32.to_le_bytes()); // comp_size
        corrupt_stream.extend_from_slice(&10u32.to_le_bytes()); // unc_size
        corrupt_stream.push(0x00);                             // Flag byte: token 0 is back-ref
        corrupt_stream.extend_from_slice(&0u16.to_le_bytes());  // Token: distance = 0

        assert!(decompress_reallive_lz77(&corrupt_stream, 10).is_err());
    }
}
