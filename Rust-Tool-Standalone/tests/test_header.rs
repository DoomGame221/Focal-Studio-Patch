// ============================================================================
// test_header.rs - Comprehensive 5-Tier Verification Suite for RealLive V2 Header
// CLANNAD Standalone Rust Toolchain
// ============================================================================
//
// Tiers Covered:
//   - Tier 1: Core Feature Coverage (0x1D0 header layout, compiler version 10002, 100 entry points)
//   - Tier 2: Boundary & Corner Cases (Zero kidoku, max entrypoints, metadata #Z-1/#Z-2, padding)
//   - Tier 3: Pairwise Combinations (Offset consistency chain, Pascal Dramatis Personae tables)
//   - Tier 4: Real-World Scenarios (Simulated SEEN0414 & SEEN0001 system headers)
//   - Tier 5: Adversarial Coverage Hardening (46-byte SeenEnd trailer, corrupt header detection)
//
// ============================================================================

use std::convert::TryInto;

/// RealLive 1.2.6.2 File Header Size in bytes (0x1D0).
pub const HEADER_SIZE: usize = 0x1D0; // 464 bytes
pub const COMPILER_VERSION_10002: i32 = 10002;
pub const ENTRY_POINTS_COUNT: usize = 100;
pub const SEEN_END_TRAILER_SIZE: usize = 46;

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

/// RealLive V2 Header representation for validation.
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

impl RealLiveHeader {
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

// ============================================================================
// TIER 1: CORE FEATURE COVERAGE
// ============================================================================

#[test]
fn tier1_test_header_size_exact_464_bytes() {
    assert_eq!(HEADER_SIZE, 464);
    assert_eq!(HEADER_SIZE, 0x1D0);
}

#[test]
fn tier1_test_magic_identifiers_supported() {
    // 1. Standalone raw scenario magic: "KPRL"
    let magic_kprl = *b"KPRL";
    // 2. Compressed scenario in archive: 0x000001D0
    let magic_1d0 = [0xD0, 0x01, 0x00, 0x00];
    // 3. RLdev compiler signature: "RDRL"
    let magic_rdrl = *b"RDRL";

    let mut data = [0u8; HEADER_SIZE];
    data[0x00..0x04].copy_from_slice(&magic_kprl);
    data[0x04..0x08].copy_from_slice(&COMPILER_VERSION_10002.to_le_bytes());
    data[0x08..0x0C].copy_from_slice(&(0x1D0u32).to_le_bytes());

    let parsed = RealLiveHeader::parse(&data).expect("Valid header parse");
    assert_eq!(parsed.magic, magic_kprl);
    assert_eq!(parsed.compiler_version, 10002);

    data[0x00..0x04].copy_from_slice(&magic_1d0);
    let parsed2 = RealLiveHeader::parse(&data).expect("Valid header parse");
    assert_eq!(parsed2.magic, magic_1d0);

    data[0x00..0x04].copy_from_slice(&magic_rdrl);
    let parsed3 = RealLiveHeader::parse(&data).expect("Valid header parse");
    assert_eq!(parsed3.magic, magic_rdrl);
}

#[test]
fn tier1_test_entry_points_table_100_slots() {
    let mut header = RealLiveHeader {
        magic: *b"KPRL",
        compiler_version: 10002,
        kidoku_offset: 0x1D0,
        kidoku_count: 10,
        kidoku_bytes: 40,
        dramatis_offset: 0x1F8,
        dramatis_count: 0,
        dramatis_bytes: 0,
        bytecode_offset: 0x1F8,
        uncompressed_size: 1024,
        compressed_size: 1024,
        val_0x2c: 0,
        val_0x30: 3,
        entry_points: [0i32; 100],
        reserved: [0u8; 12],
    };

    // Assign specific offsets to entry points
    header.entry_points[0] = 0;       // Main entry point
    header.entry_points[1] = 128;     // Subroutine 1
    header.entry_points[41] = 512;    // Special entry point (e.g. name injection)
    header.entry_points[99] = 1000;   // Last slot

    let bytes = header.to_bytes();
    assert_eq!(bytes.len(), HEADER_SIZE);

    let parsed = RealLiveHeader::parse(&bytes).expect("Roundtrip parse");
    assert_eq!(parsed.entry_points[0], 0);
    assert_eq!(parsed.entry_points[1], 128);
    assert_eq!(parsed.entry_points[41], 512);
    assert_eq!(parsed.entry_points[99], 1000);
    assert_eq!(parsed.entry_points[2], 0); // Unused slot remains 0
}

#[test]
fn tier1_test_kidoku_table_structure_encoding() {
    let kidoku_lines: [i32; 5] = [
        1000000, // Entrypoint 0 marker
        14,      // Line 14
        15,      // Line 15
        16,      // Line 16
        20,      // Line 20
    ];

    let mut kidoku_bytes = Vec::new();
    for &line in &kidoku_lines {
        kidoku_bytes.extend_from_slice(&line.to_le_bytes());
    }

    assert_eq!(kidoku_bytes.len(), 5 * 4); // 20 bytes

    // Verify reading back
    let mut read_lines = Vec::new();
    for chunk in kidoku_bytes.chunks_exact(4) {
        read_lines.push(i32::from_le_bytes(chunk.try_into().unwrap()));
    }
    assert_eq!(&read_lines[..], &kidoku_lines[..]);
}

// ============================================================================
// TIER 2: BOUNDARY & CORNER CASES
// ============================================================================

#[test]
fn tier2_test_header_with_zero_kidoku_and_dramatis() {
    let header = RealLiveHeader {
        magic: [0xD0, 0x01, 0x00, 0x00],
        compiler_version: 10002,
        kidoku_offset: 0x1D0,
        kidoku_count: 0,
        kidoku_bytes: 0,
        dramatis_offset: 0x1D0,
        dramatis_count: 0,
        dramatis_bytes: 0,
        bytecode_offset: 0x1D0,
        uncompressed_size: 256,
        compressed_size: 120,
        val_0x2c: 0,
        val_0x30: 3,
        entry_points: [0i32; 100],
        reserved: [0u8; 12],
    };

    let bytes = header.to_bytes();
    let parsed = RealLiveHeader::parse(&bytes).unwrap();
    assert_eq!(parsed.kidoku_count, 0);
    assert_eq!(parsed.dramatis_count, 0);
    assert_eq!(parsed.bytecode_offset, 0x1D0);
}

#[test]
fn tier2_test_scenario_metadata_val_0x2c_and_0x30() {
    let header = RealLiveHeader {
        magic: *b"KPRL",
        compiler_version: 10002,
        kidoku_offset: 0x1D0,
        kidoku_count: 1,
        kidoku_bytes: 4,
        dramatis_offset: 0x1D4,
        dramatis_count: 0,
        dramatis_bytes: 0,
        bytecode_offset: 0x1D4,
        uncompressed_size: 500,
        compressed_size: 500,
        val_0x2c: 9,  // #Z-1
        val_0x30: 12, // #Z-2 (val_0x2c + 3)
        entry_points: [0i32; 100],
        reserved: [0u8; 12],
    };

    let bytes = header.to_bytes();
    let parsed = RealLiveHeader::parse(&bytes).unwrap();
    assert_eq!(parsed.val_0x2c, 9);
    assert_eq!(parsed.val_0x30, 12);
}

#[test]
fn tier2_test_reserved_padding_is_strictly_zeros() {
    let header = RealLiveHeader {
        magic: *b"KPRL",
        compiler_version: 10002,
        kidoku_offset: 0x1D0,
        kidoku_count: 0,
        kidoku_bytes: 0,
        dramatis_offset: 0x1D0,
        dramatis_count: 0,
        dramatis_bytes: 0,
        bytecode_offset: 0x1D0,
        uncompressed_size: 100,
        compressed_size: 100,
        val_0x2c: 0,
        val_0x30: 3,
        entry_points: [0i32; 100],
        reserved: [0u8; 12],
    };

    let bytes = header.to_bytes();
    assert_eq!(&bytes[0x1C4..0x1D0], &[0u8; 12]);
}

// ============================================================================
// TIER 3: PAIRWISE & INVARIANTS CONSISTENCY
// ============================================================================

#[test]
fn tier3_test_header_offsets_consistency_chain() {
    let kidoku_count = 291u32;
    let kidoku_bytes = kidoku_count * 4; // 1,164 bytes
    let kidoku_offset = 0x1D0u32;        // 464

    let dramatis_offset = kidoku_offset + kidoku_bytes; // 1,628 (0x65C)

    // Build Dramatis Personae table for 3 characters
    let characters = ["朋也", "渚", "春原"];
    let mut dramatis_table_bytes = Vec::new();
    for name in &characters {
        let (sjis_name, _, _) = encoding_rs::SHIFT_JIS.encode(name);
        let len_with_nul = (sjis_name.len() + 1) as u32;
        dramatis_table_bytes.extend_from_slice(&len_with_nul.to_le_bytes());
        dramatis_table_bytes.extend_from_slice(&sjis_name);
        dramatis_table_bytes.push(0x00); // NUL terminator
    }
    let dramatis_count = characters.len() as u32;
    let dramatis_bytes = dramatis_table_bytes.len() as u32;

    let bytecode_offset = dramatis_offset + dramatis_bytes;

    let header = RealLiveHeader {
        magic: *b"KPRL",
        compiler_version: 10002,
        kidoku_offset,
        kidoku_count,
        kidoku_bytes,
        dramatis_offset,
        dramatis_count,
        dramatis_bytes,
        bytecode_offset,
        uncompressed_size: 57510,
        compressed_size: 57510,
        val_0x2c: 0,
        val_0x30: 3,
        entry_points: [0i32; 100],
        reserved: [0u8; 12],
    };

    // Assert the exact invariant chain
    assert_eq!(header.kidoku_offset + header.kidoku_bytes, header.dramatis_offset);
    assert_eq!(header.dramatis_offset + header.dramatis_bytes, header.bytecode_offset);
}

#[test]
fn tier3_test_kidoku_in_stream_markers() {
    // RealLive in-stream Kidoku checkpoints:
    // '!' (0x21) + kidoku_idx (u16 LE) -> Entrypoint checkpoint
    // '@' (0x40) + kidoku_idx (u16 LE) -> Standard line checkpoint
    // '\n' (0x0A) + line_no (u16 LE)   -> Line number reference

    let mut stream = Vec::new();

    // Emit entrypoint checkpoint for kidoku index 0
    stream.push(b'!');
    stream.extend_from_slice(&0u16.to_le_bytes());

    // Emit line checkpoint for kidoku index 1
    stream.push(b'@');
    stream.extend_from_slice(&1u16.to_le_bytes());

    // Emit debug line reference for line 414
    stream.push(0x0A);
    stream.extend_from_slice(&414u16.to_le_bytes());

    assert_eq!(stream.len(), 9);
    assert_eq!(stream[0], 0x21); // '!'
    assert_eq!(u16::from_le_bytes([stream[1], stream[2]]), 0);
    assert_eq!(stream[3], 0x40); // '@'
    assert_eq!(u16::from_le_bytes([stream[4], stream[5]]), 1);
    assert_eq!(stream[6], 0x0A); // '\n'
    assert_eq!(u16::from_le_bytes([stream[7], stream[8]]), 414);
}

// ============================================================================
// TIER 4: REAL-WORLD SCENARIOS
// ============================================================================

#[test]
fn tier4_test_seen0414_header_simulation() {
    // SEEN0414: 291 dialogue lines, 57,510 bytes bytecode, 1 entrypoint
    let kidoku_count = 291u32;
    let kidoku_bytes = kidoku_count * 4;
    let dramatis_offset = 0x1D0 + kidoku_bytes;

    let header = RealLiveHeader {
        magic: [0xD0, 0x01, 0x00, 0x00],
        compiler_version: 10002,
        kidoku_offset: 0x1D0,
        kidoku_count,
        kidoku_bytes,
        dramatis_offset,
        dramatis_count: 0,
        dramatis_bytes: 0,
        bytecode_offset: dramatis_offset,
        uncompressed_size: 57510,
        compressed_size: 19420, // Compressed in Seen.txt
        val_0x2c: 0,
        val_0x30: 3,
        entry_points: [0i32; 100],
        reserved: [0u8; 12],
    };

    let serialized = header.to_bytes();
    let parsed = RealLiveHeader::parse(&serialized).unwrap();
    assert_eq!(parsed.uncompressed_size, 57510);
    assert_eq!(parsed.compressed_size, 19420);
    assert_eq!(parsed.kidoku_count, 291);
}

#[test]
fn tier4_test_seen0001_protected_system_header_simulation() {
    // SEEN0001: 9,920 uncompressed bytes, 11 kidoku entries
    let header = RealLiveHeader {
        magic: [0xD0, 0x01, 0x00, 0x00],
        compiler_version: 10002,
        kidoku_offset: 0x1D0,
        kidoku_count: 11,
        kidoku_bytes: 44,
        dramatis_offset: 0x1FC,
        dramatis_count: 0,
        dramatis_bytes: 0,
        bytecode_offset: 0x1FC,
        uncompressed_size: 9920,
        compressed_size: 3728,
        val_0x2c: 0,
        val_0x30: 3,
        entry_points: [0i32; 100],
        reserved: [0u8; 12],
    };

    let serialized = header.to_bytes();
    let parsed = RealLiveHeader::parse(&serialized).unwrap();
    assert_eq!(parsed.uncompressed_size, 9920);
    assert_eq!(parsed.kidoku_count, 11);
}

// ============================================================================
// TIER 5: ADVERSARIAL COVERAGE & TRAILER VERIFICATION
// ============================================================================

#[test]
fn tier5_test_seen_end_trailer_exact_46_bytes() {
    let mut trailer = Vec::with_capacity(SEEN_END_TRAILER_SIZE);
    trailer.extend_from_slice(&SEEN_END_BYTES); // 14 bytes
    trailer.extend_from_slice(&[0xFFu8; 32]);   // 32 bytes padding

    assert_eq!(trailer.len(), 46, "SeenEnd trailer must be exactly 46 bytes");
    assert_eq!(&trailer[0..14], &SEEN_END_BYTES);
    assert_eq!(&trailer[14..46], &[0xFFu8; 32]);
}

#[test]
fn tier5_test_adversarial_corrupt_short_header_rejected() {
    let short_data = [0u8; 400]; // Less than 464 bytes
    assert!(RealLiveHeader::parse(&short_data).is_err());
}
