//! RealLive V2 Bytecode Header & Metadata Table Generator.
//!
//! Implements the exact 464-byte (`0x1D0`) RealLive header layout, Kidoku line number
//! table generator, Dramatis Personae table serializer, and scenario end trailer.

use std::convert::TryInto;

/// RealLive 1.2.6.2 File Header Size in bytes (0x1D0).
pub const HEADER_SIZE: usize = 0x1D0; // 464 bytes
pub const COMPILER_VERSION_10002: i32 = 10002;
pub const ENTRY_POINTS_COUNT: usize = 100;
pub const SEEN_END_TRAILER_SIZE: usize = 46;

/// Default compressed/in-archive magic identifier: 0x000001D0 (4 bytes LE)
pub const MAGIC_COMPRESSED: [u8; 4] = [0xD0, 0x01, 0x00, 0x00];

/// Standalone raw scenario magic identifier: "KPRL"
pub const MAGIC_KPRL: [u8; 4] = [0x4B, 0x50, 0x52, 0x4C];

/// RLdev compiler signature magic identifier: "RDRL"
pub const MAGIC_RDRL: [u8; 4] = [0x52, 0x44, 0x52, 0x4C];

/// Canonical 14-byte Shift-JIS representation of "ＳｅｅｎＥｎｄ" (Full-width SJIS)
pub const SEEN_END_BYTES: [u8; 14] = [
    0x82, 0x72, // Ｓ
    0x82, 0x85, // ｅ
    0x82, 0x85, // ｅ
    0x82, 0x8E, // ｎ
    0x82, 0x64, // Ｅ
    0x82, 0x8E, // ｎ
    0x82, 0x84, // ｄ
];

/// RealLive V2 Header representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealLiveHeader {
    pub magic: [u8; 4],
    pub compiler_version: i32,
    pub kidoku_offset: u32,
    pub kidoku_count: u32,
    pub kidoku_bytes: u32,
    pub dramatis_offset: u32,
    pub dramatis_count: u32,
    pub dramatis_bytes: u32,
    pub bytecode_offset: u32,
    pub uncompressed_size: u32,
    pub compressed_size: u32,
    pub val_0x2c: i32,
    pub val_0x30: i32,
    pub entry_points: [i32; 100],
    pub reserved: [u8; 12],
}

impl Default for RealLiveHeader {
    fn default() -> Self {
        Self::new()
    }
}

impl RealLiveHeader {
    /// Creates a new default header initialized for RealLive 1.2.6.2.
    pub fn new() -> Self {
        Self {
            magic: MAGIC_COMPRESSED,
            compiler_version: COMPILER_VERSION_10002,
            kidoku_offset: HEADER_SIZE as u32,
            kidoku_count: 0,
            kidoku_bytes: 0,
            dramatis_offset: HEADER_SIZE as u32,
            dramatis_count: 0,
            dramatis_bytes: 0,
            bytecode_offset: HEADER_SIZE as u32,
            uncompressed_size: HEADER_SIZE as u32,
            compressed_size: HEADER_SIZE as u32,
            val_0x2c: 0,
            val_0x30: 3,
            entry_points: [0i32; 100],
            reserved: [0u8; 12],
        }
    }

    /// Parses a 464-byte RealLive V2 header from a byte slice.
    pub fn parse(data: &[u8]) -> Result<Self, &'static str> {
        if data.len() < HEADER_SIZE {
            return Err("Header buffer too small (< 464 bytes)");
        }

        let mut magic = [0u8; 4];
        magic.copy_from_slice(&data[0x00..0x04]);

        let compiler_version = i32::from_le_bytes(data[0x04..0x08].try_into().unwrap());
        let kidoku_offset = u32::from_le_bytes(data[0x08..0x0C].try_into().unwrap());
        let kidoku_count = u32::from_le_bytes(data[0x0C..0x10].try_into().unwrap());
        let kidoku_bytes = u32::from_le_bytes(data[0x10..0x14].try_into().unwrap());
        let dramatis_offset = u32::from_le_bytes(data[0x14..0x18].try_into().unwrap());
        let dramatis_count = u32::from_le_bytes(data[0x18..0x1C].try_into().unwrap());
        let dramatis_bytes = u32::from_le_bytes(data[0x1C..0x20].try_into().unwrap());
        let bytecode_offset = u32::from_le_bytes(data[0x20..0x24].try_into().unwrap());
        let uncompressed_size = u32::from_le_bytes(data[0x24..0x28].try_into().unwrap());
        let compressed_size = u32::from_le_bytes(data[0x28..0x2C].try_into().unwrap());
        let val_0x2c = i32::from_le_bytes(data[0x2C..0x30].try_into().unwrap());
        let val_0x30 = i32::from_le_bytes(data[0x30..0x34].try_into().unwrap());

        let mut entry_points = [0i32; 100];
        for (i, entry) in entry_points.iter_mut().enumerate() {
            let start = 0x34 + i * 4;
            *entry = i32::from_le_bytes(data[start..start + 4].try_into().unwrap());
        }

        let mut reserved = [0u8; 12];
        reserved.copy_from_slice(&data[0x1C4..0x1D0]);

        Ok(Self {
            magic,
            compiler_version,
            kidoku_offset,
            kidoku_count,
            kidoku_bytes,
            dramatis_offset,
            dramatis_count,
            dramatis_bytes,
            bytecode_offset,
            uncompressed_size,
            compressed_size,
            val_0x2c,
            val_0x30,
            entry_points,
            reserved,
        })
    }

    /// Serializes the header into an exact 464-byte binary block.
    pub fn to_bytes(&self) -> [u8; HEADER_SIZE] {
        let mut out = [0u8; HEADER_SIZE];
        out[0x00..0x04].copy_from_slice(&self.magic);
        out[0x04..0x08].copy_from_slice(&self.compiler_version.to_le_bytes());
        out[0x08..0x0C].copy_from_slice(&self.kidoku_offset.to_le_bytes());
        out[0x0C..0x10].copy_from_slice(&self.kidoku_count.to_le_bytes());
        out[0x10..0x14].copy_from_slice(&self.kidoku_bytes.to_le_bytes());
        out[0x14..0x18].copy_from_slice(&self.dramatis_offset.to_le_bytes());
        out[0x18..0x1C].copy_from_slice(&self.dramatis_count.to_le_bytes());
        out[0x1C..0x20].copy_from_slice(&self.dramatis_bytes.to_le_bytes());
        out[0x20..0x24].copy_from_slice(&self.bytecode_offset.to_le_bytes());
        out[0x24..0x28].copy_from_slice(&self.uncompressed_size.to_le_bytes());
        out[0x28..0x2C].copy_from_slice(&self.compressed_size.to_le_bytes());
        out[0x2C..0x30].copy_from_slice(&self.val_0x2c.to_le_bytes());
        out[0x30..0x34].copy_from_slice(&self.val_0x30.to_le_bytes());

        for i in 0..100 {
            let start = 0x34 + i * 4;
            out[start..start + 4].copy_from_slice(&self.entry_points[i].to_le_bytes());
        }

        out[0x1C4..0x1D0].copy_from_slice(&self.reserved);
        out
    }
}

/// Builds the Kidoku (read line) binary table from a list of line numbers / entrypoint markers.
pub fn build_kidoku_table(lines: &[i32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(lines.len() * 4);
    for &line in lines {
        out.extend_from_slice(&line.to_le_bytes());
    }
    out
}

/// Builds the Dramatis Personae binary table from character names.
///
/// Each entry is encoded as:
/// - `Length + 1`: `u32` LE (length of Shift-JIS name bytes + 1 for NUL)
/// - `NameBytes`: Shift-JIS encoded bytes
/// - `NUL`: `0x00` (1 byte terminator)
pub fn build_dramatis_table(characters: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    for name in characters {
        let (sjis_bytes, _, _) = encoding_rs::SHIFT_JIS.encode(name);
        let len_with_nul = (sjis_bytes.len() + 1) as u32;
        out.extend_from_slice(&len_with_nul.to_le_bytes());
        out.extend_from_slice(&sjis_bytes);
        out.push(0x00);
    }
    out
}

/// Emits the canonical 46-byte RealLive SeenEnd trailer.
///
/// Layout:
/// - 14-byte Shift-JIS `"ＳｅｅｎＥｎｄ"` (`82 72 82 85 82 85 82 8e 82 64 82 8e 82 84`)
/// - 32-byte `0xFF` padding
pub fn build_seen_end_trailer() -> [u8; SEEN_END_TRAILER_SIZE] {
    let mut out = [0xFFu8; SEEN_END_TRAILER_SIZE];
    out[0..14].copy_from_slice(&SEEN_END_BYTES);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_header_default() {
        let header = RealLiveHeader::new();
        assert_eq!(header.magic, MAGIC_COMPRESSED);
        assert_eq!(header.compiler_version, 10002);
        assert_eq!(header.kidoku_offset, 0x1D0);
        assert_eq!(header.val_0x2c, 0);
        assert_eq!(header.val_0x30, 3);
        assert_eq!(header.to_bytes().len(), 464);
    }

    #[test]
    fn test_kidoku_table() {
        let lines = [1000000, 10, 20, 30];
        let bytes = build_kidoku_table(&lines);
        assert_eq!(bytes.len(), 16);
        assert_eq!(i32::from_le_bytes(bytes[0..4].try_into().unwrap()), 1000000);
    }

    #[test]
    fn test_dramatis_table() {
        let names = vec!["渚".to_string(), "朋也".to_string()];
        let table = build_dramatis_table(&names);
        assert!(!table.is_empty());
        let len0 = u32::from_le_bytes(table[0..4].try_into().unwrap());
        assert_eq!(len0, 3); // 2 bytes SJIS + 1 byte NUL
    }

    #[test]
    fn test_seen_end_trailer() {
        let trailer = build_seen_end_trailer();
        assert_eq!(trailer.len(), 46);
        assert_eq!(&trailer[0..14], &SEEN_END_BYTES);
        assert_eq!(&trailer[14..], &[0xFF; 32]);
    }
}
