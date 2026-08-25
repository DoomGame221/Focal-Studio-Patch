//! RealLive Scenario Bytecode XOR Encryption & Subkey Engine.
//!
//! Provides the standard VisualArt's RealLive 256-byte cyclic static XOR mask
//! and secondary 16-byte subkey XOR decryption/encryption for extended RealLive
//! titles such as CLANNAD Full Voice (CFV).

/// VisualArt's RealLive 256-Byte Cyclic Static XOR Mask Table.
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
    0x00, 0x6a, 0x00, 0x76,
];

/// CLANNAD Full Voice (`CFV`) 16-byte secondary subkey.
pub const KEY_CFV: [u8; 16] = [
    0xaf, 0x2f, 0xfb, 0x6b, 0xaf, 0x30, 0x77, 0x17, 0x87, 0x48, 0xfe, 0x2c, 0x68, 0x1a, 0xb9, 0xf0,
];

/// Default byte offset where the CFV subkey starts.
pub const CFV_OFFSET: usize = 256;

/// Default byte length for the CFV subkey range.
pub const CFV_LENGTH: usize = 257;

/// Secondary XOR Subkey Descriptor for extended RealLive encryption (v110002+).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XorSubkey {
    /// Byte offset within uncompressed bytecode where subkey encryption begins.
    pub offset: usize,
    /// Number of bytes to encrypt/decrypt with this cyclic 16-byte key.
    pub length: usize,
    /// 16-byte cyclic key pattern.
    pub key: [u8; 16],
}

impl XorSubkey {
    /// Creates a new subkey descriptor.
    pub const fn new(offset: usize, length: usize, key: [u8; 16]) -> Self {
        Self { offset, length, key }
    }

    /// Returns the standard CLANNAD Full Voice (CFV) subkey descriptor.
    pub const fn cfv() -> Self {
        Self {
            offset: CFV_OFFSET,
            length: CFV_LENGTH,
            key: KEY_CFV,
        }
    }
}

/// Applies the 256-byte cyclic static RealLive XOR mask in-place.
///
/// Because XOR is self-inverting, calling this function a second time restores
/// the original plaintext.
#[inline]
pub fn apply_reallive_xor_mask(data: &mut [u8]) {
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= REALLIVE_XOR_MASK[i % 256];
    }
}

/// Applies the CLANNAD Full Voice (CFV) secondary 16-byte cyclic subkey in-place.
///
/// The key is applied to bytes `[256 .. min(256 + 257, bytecode.len())]`.
/// If `bytecode.len() <= 256`, this function is a safe no-op.
#[inline]
pub fn apply_cfv_subkey(bytecode: &mut [u8]) {
    let offset = CFV_OFFSET;
    let length = CFV_LENGTH;
    if offset < bytecode.len() {
        let end = (offset + length).min(bytecode.len());
        for (i, b) in bytecode[offset..end].iter_mut().enumerate() {
            *b ^= KEY_CFV[i % 16];
        }
    }
}

/// Applies an arbitrary list of secondary XOR subkeys to uncompressed bytecode in-place.
///
/// Subkey ranges that extend beyond `bytecode.len()` are safely clamped.
pub fn apply_xor_subkeys(bytecode: &mut [u8], keys: &[XorSubkey]) {
    let size = bytecode.len();
    for sk in keys {
        if sk.offset < size {
            let end = (sk.offset + sk.length).min(size);
            for (i, b) in bytecode[sk.offset..end].iter_mut().enumerate() {
                *b ^= sk.key[i % 16];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_static_xor_mask_invertible() {
        let mut data = vec![0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0];
        let original = data.clone();

        apply_reallive_xor_mask(&mut data);
        assert_ne!(data, original);

        apply_reallive_xor_mask(&mut data);
        assert_eq!(data, original);
    }

    #[test]
    fn test_static_xor_mask_full_cycle() {
        let mut data = vec![0u8; 1024];
        for (i, b) in data.iter_mut().enumerate() {
            *b = (i % 256) as u8;
        }
        let original = data.clone();

        apply_reallive_xor_mask(&mut data);
        assert_ne!(data, original);
        for i in 0..1024 {
            assert_eq!(data[i], (i % 256) as u8 ^ REALLIVE_XOR_MASK[i % 256]);
        }

        apply_reallive_xor_mask(&mut data);
        assert_eq!(data, original);
    }

    #[test]
    fn test_cfv_subkey_invertible() {
        let mut buffer = vec![0u8; 600];
        for (i, b) in buffer.iter_mut().enumerate() {
            *b = (i % 256) as u8;
        }
        let original = buffer.clone();

        apply_cfv_subkey(&mut buffer);
        assert_ne!(&buffer[256..256 + 257], &original[256..256 + 257]);
        assert_eq!(&buffer[0..256], &original[0..256]); // Prefix untouched
        assert_eq!(&buffer[513..600], &original[513..600]); // Suffix untouched

        apply_cfv_subkey(&mut buffer);
        assert_eq!(buffer, original);
    }

    #[test]
    fn test_cfv_subkey_short_buffer_safety() {
        let mut short_buf = vec![0x42u8; 100];
        let original = short_buf.clone();
        apply_cfv_subkey(&mut short_buf);
        assert_eq!(short_buf, original); // No crash, no change for < 256 bytes

        let mut boundary_buf = vec![0x42u8; 256];
        let orig_boundary = boundary_buf.clone();
        apply_cfv_subkey(&mut boundary_buf);
        assert_eq!(boundary_buf, orig_boundary);

        let mut partial_buf = vec![0x42u8; 300];
        apply_cfv_subkey(&mut partial_buf);
        assert_ne!(&partial_buf[256..300], &vec![0x42u8; 44][..]);
        apply_cfv_subkey(&mut partial_buf);
        assert_eq!(partial_buf, vec![0x42u8; 300]);
    }

    #[test]
    fn test_custom_subkeys() {
        let mut data = vec![0u8; 100];
        let key = [0x55; 16];
        let subkey = XorSubkey::new(10, 20, key);

        apply_xor_subkeys(&mut data, &[subkey]);
        for i in 0..100 {
            if (10..30).contains(&i) {
                assert_eq!(data[i], 0x55);
            } else {
                assert_eq!(data[i], 0);
            }
        }

        apply_xor_subkeys(&mut data, &[subkey]);
        assert_eq!(data, vec![0u8; 100]);
    }
}
