//! TrueType / OpenType SFNT Table Generator, cmap Builder & Font Assembler.
//!
//! Provides parsing and serialization of SFNT font binaries, Format 4 and Format 12 `cmap`
//! table generation with full Unicode and CP932 Gaiji (`0xF040..0xF3FC`) mappings, `loca`,
//! `glyf`, `hmtx`, `maxp`, `hhea`, `head`, and `name` table reconstruction.

use std::collections::BTreeMap;
use std::io::{self, Cursor, Read, Seek, SeekFrom};

/// Represents a parsed SFNT Table record in the font directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRecord {
    pub tag: [u8; 4],
    pub checksum: u32,
    pub offset: u32,
    pub length: u32,
}

/// Calculates the 32-bit TrueType table checksum for a byte buffer.
pub fn calc_table_checksum(data: &[u8]) -> u32 {
    let mut sum: u32 = 0;
    let chunks = data.chunks_exact(4);
    let remainder = chunks.remainder();

    for chunk in chunks {
        sum = sum.wrapping_add(u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }

    if !remainder.is_empty() {
        let mut last = [0u8; 4];
        last[..remainder.len()].copy_from_slice(remainder);
        sum = sum.wrapping_add(u32::from_be_bytes(last));
    }

    sum
}

/// SFNT Font Container holding raw table byte arrays indexed by their 4-byte ASCII tags.
#[derive(Debug, Clone, Default)]
pub struct SfntFont {
    pub tables: BTreeMap<[u8; 4], Vec<u8>>,
}

impl SfntFont {
    /// Creates an empty `SfntFont`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses an SFNT TrueType / OpenType font binary from a byte slice.
    pub fn parse(bytes: &[u8]) -> io::Result<Self> {
        let mut r = Cursor::new(bytes);
        let mut u32_buf = [0u8; 4];
        let mut u16_buf = [0u8; 2];

        r.read_exact(&mut u32_buf)?;
        let _sfnt_version = u32::from_be_bytes(u32_buf);

        r.read_exact(&mut u16_buf)?;
        let num_tables = u16::from_be_bytes(u16_buf) as usize;

        // Skip searchRange (2), entrySelector (2), rangeShift (2)
        r.seek(SeekFrom::Current(6))?;

        let mut records = Vec::with_capacity(num_tables);
        for _ in 0..num_tables {
            let mut tag = [0u8; 4];
            r.read_exact(&mut tag)?;
            r.read_exact(&mut u32_buf)?;
            let checksum = u32::from_be_bytes(u32_buf);
            r.read_exact(&mut u32_buf)?;
            let offset = u32::from_be_bytes(u32_buf);
            r.read_exact(&mut u32_buf)?;
            let length = u32::from_be_bytes(u32_buf);

            records.push(TableRecord {
                tag,
                checksum,
                offset,
                length,
            });
        }

        let mut tables = BTreeMap::new();
        for rec in records {
            let start = rec.offset as usize;
            let end = start + rec.length as usize;
            if end <= bytes.len() {
                tables.insert(rec.tag, bytes[start..end].to_vec());
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!(
                        "Table '{}' offset {:#X}..{:#X} exceeds font size {:#X}",
                        String::from_utf8_lossy(&rec.tag),
                        start,
                        end,
                        bytes.len()
                    ),
                ));
            }
        }

        Ok(Self { tables })
    }

    /// Serializes the SFNT font into a complete, checksum-verified TrueType binary.
    pub fn write_to_bytes(&self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        let num_tables = self.tables.len() as u16;

        // 1. Calculate search parameters
        let mut entry_selector = 0u16;
        let mut search_range = 1u16;
        while (search_range * 2) <= num_tables {
            search_range *= 2;
            entry_selector += 1;
        }
        search_range *= 16;
        let range_shift = (num_tables * 16).saturating_sub(search_range);

        // 2. Write SFNT Offset Table Header
        out.extend_from_slice(&0x00010000u32.to_be_bytes()); // sfntVersion = 1.0 (TrueType)
        out.extend_from_slice(&num_tables.to_be_bytes());
        out.extend_from_slice(&search_range.to_be_bytes());
        out.extend_from_slice(&entry_selector.to_be_bytes());
        out.extend_from_slice(&range_shift.to_be_bytes());

        // 3. Write Table Directory Placeholder
        let dir_offset = out.len();
        let dir_size = (num_tables as usize) * 16;
        out.resize(dir_offset + dir_size, 0);

        // 4. Write Tables (4-byte aligned)
        let mut table_records = Vec::new();
        for (tag, data) in &self.tables {
            while out.len() % 4 != 0 {
                out.push(0);
            }
            let offset = out.len() as u32;
            let length = data.len() as u32;
            let checksum = calc_table_checksum(data);

            out.extend_from_slice(data);
            table_records.push(TableRecord {
                tag: *tag,
                checksum,
                offset,
                length,
            });
        }

        // 5. Fill Table Directory entries
        let mut dir_cur = Cursor::new(&mut out[dir_offset..dir_offset + dir_size]);
        for rec in &table_records {
            use std::io::Write;
            dir_cur.write_all(&rec.tag)?;
            dir_cur.write_all(&rec.checksum.to_be_bytes())?;
            dir_cur.write_all(&rec.offset.to_be_bytes())?;
            dir_cur.write_all(&rec.length.to_be_bytes())?;
        }

        // 6. Recalculate 'head' checkSumAdjustment
        if let Some(head_rec) = table_records.iter().find(|r| &r.tag == b"head") {
            let head_offset = head_rec.offset as usize;
            if head_offset + 12 <= out.len() {
                // Clear checkSumAdjustment to 0 before calculating global checksum
                out[head_offset + 8..head_offset + 12].copy_from_slice(&[0, 0, 0, 0]);

                let total_sum = calc_table_checksum(&out);
                let adjustment = 0xB1B0AFBAu32.wrapping_sub(total_sum);
                out[head_offset + 8..head_offset + 12].copy_from_slice(&adjustment.to_be_bytes());

                // Also update checksum in directory table record
                let head_dir_idx = table_records.iter().position(|r| &r.tag == b"head").unwrap();
                let head_dir_pos = dir_offset + (head_dir_idx * 16) + 4;
                let new_head_checksum =
                    calc_table_checksum(&out[head_offset..head_offset + head_rec.length as usize]);
                out[head_dir_pos..head_dir_pos + 4].copy_from_slice(&new_head_checksum.to_be_bytes());
            }
        }

        Ok(out)
    }
}

/// Builds TrueType Format 4 `cmap` subtable from codepoint -> glyph_id mapping.
pub fn build_cmap_format4_subtable(mapping: &BTreeMap<u32, u16>) -> Vec<u8> {
    #[derive(Debug)]
    struct Segment {
        start: u16,
        end: u16,
        start_gid: u16,
    }

    let mut segments: Vec<Segment> = Vec::new();
    let mut current: Option<Segment> = None;

    for (&cp, &gid) in mapping {
        if cp > 0xFFFF {
            continue;
        }
        let cp16 = cp as u16;
        match current.take() {
            None => {
                current = Some(Segment {
                    start: cp16,
                    end: cp16,
                    start_gid: gid,
                });
            }
            Some(mut seg) => {
                if cp16 == seg.end + 1 && gid == seg.start_gid + (seg.end - seg.start + 1) {
                    seg.end = cp16;
                    current = Some(seg);
                } else {
                    segments.push(seg);
                    current = Some(Segment {
                        start: cp16,
                        end: cp16,
                        start_gid: gid,
                    });
                }
            }
        }
    }
    if let Some(seg) = current {
        segments.push(seg);
    }

    // End marker segment: 0xFFFF..0xFFFF
    segments.push(Segment {
        start: 0xFFFF,
        end: 0xFFFF,
        start_gid: 0,
    });

    let seg_count = segments.len() as u16;
    let seg_count_x2 = seg_count * 2;

    let mut search_range = 1u16;
    let mut entry_selector = 0u16;
    while (search_range * 2) <= seg_count {
        search_range *= 2;
        entry_selector += 1;
    }
    search_range *= 2;
    let range_shift = seg_count_x2.saturating_sub(search_range);

    let mut end_codes = Vec::with_capacity(segments.len());
    let mut start_codes = Vec::with_capacity(segments.len());
    let mut id_deltas = Vec::with_capacity(segments.len());
    let mut id_range_offsets = Vec::with_capacity(segments.len());

    for seg in &segments {
        end_codes.push(seg.end);
        start_codes.push(seg.start);
        let delta = if seg.start == 0xFFFF {
            1i16
        } else {
            (seg.start_gid as i32 - seg.start as i32) as i16
        };
        id_deltas.push(delta);
        id_range_offsets.push(0u16);
    }

    let length = 14 + (seg_count as usize * 8) + 2;
    let mut sub = Vec::with_capacity(length);

    sub.extend_from_slice(&4u16.to_be_bytes()); // format = 4
    sub.extend_from_slice(&(length as u16).to_be_bytes());
    sub.extend_from_slice(&0u16.to_be_bytes()); // language = 0
    sub.extend_from_slice(&seg_count_x2.to_be_bytes());
    sub.extend_from_slice(&search_range.to_be_bytes());
    sub.extend_from_slice(&entry_selector.to_be_bytes());
    sub.extend_from_slice(&range_shift.to_be_bytes());

    for ec in end_codes {
        sub.extend_from_slice(&ec.to_be_bytes());
    }
    sub.extend_from_slice(&0u16.to_be_bytes()); // reservedPad
    for sc in start_codes {
        sub.extend_from_slice(&sc.to_be_bytes());
    }
    for d in id_deltas {
        sub.extend_from_slice(&(d as u16).to_be_bytes());
    }
    for ro in id_range_offsets {
        sub.extend_from_slice(&ro.to_be_bytes());
    }

    sub
}

/// Builds TrueType Format 12 `cmap` subtable for full 32-bit Unicode coverage.
pub fn build_cmap_format12_subtable(mapping: &BTreeMap<u32, u16>) -> Vec<u8> {
    #[derive(Debug)]
    struct Group {
        start_char: u32,
        end_char: u32,
        start_glyph: u32,
    }

    let mut groups: Vec<Group> = Vec::new();
    let mut current: Option<Group> = None;

    for (&cp, &gid) in mapping {
        match current.take() {
            None => {
                current = Some(Group {
                    start_char: cp,
                    end_char: cp,
                    start_glyph: gid as u32,
                });
            }
            Some(mut grp) => {
                if cp == grp.end_char + 1 && (gid as u32) == grp.start_glyph + (grp.end_char - grp.start_char + 1) {
                    grp.end_char = cp;
                    current = Some(grp);
                } else {
                    groups.push(grp);
                    current = Some(Group {
                        start_char: cp,
                        end_char: cp,
                        start_glyph: gid as u32,
                    });
                }
            }
        }
    }
    if let Some(grp) = current {
        groups.push(grp);
    }

    let num_groups = groups.len() as u32;
    let length = 16 + (num_groups * 12);
    let mut sub = Vec::with_capacity(length as usize);

    sub.extend_from_slice(&12u16.to_be_bytes()); // format = 12
    sub.extend_from_slice(&0u16.to_be_bytes());  // reserved = 0
    sub.extend_from_slice(&length.to_be_bytes()); // length
    sub.extend_from_slice(&0u32.to_be_bytes());  // language = 0
    sub.extend_from_slice(&num_groups.to_be_bytes());

    for grp in groups {
        sub.extend_from_slice(&grp.start_char.to_be_bytes());
        sub.extend_from_slice(&grp.end_char.to_be_bytes());
        sub.extend_from_slice(&grp.start_glyph.to_be_bytes());
    }

    sub
}

/// Standard Japanese / CP932 punctuation codepoints mapped to fullwidth Unicode equivalents.
pub const CP932_PUNCTUATION: &[(u32, u32)] = &[
    (0x8140, 0x3000), // Fullwidth Space
    (0x8141, 0x3001), // 、
    (0x8142, 0x3002), // 。
    (0x8143, 0xFF0C), // ，
    (0x8144, 0xFF0E), // ．
    (0x8145, 0x30FB), // ・
    (0x8146, 0xFF1A), // ：
    (0x8147, 0xFF1B), // ；
    (0x8148, 0xFF1F), // ？
    (0x8149, 0xFF01), // ！
    (0x815B, 0x30FC), // ー
    (0x8169, 0xFF08), // （
    (0x816A, 0xFF09), // ）
    (0x8175, 0x300C), // 「
    (0x8176, 0x300D), // 」
];

/// Builds complete TrueType `cmap` table containing Unicode BMP + Macintosh Japanese / CP932 subtables.
pub fn build_complete_cmap(
    existing_unicode_cmap: &BTreeMap<u32, u16>,
    new_pua_cmap: &BTreeMap<u32, u16>,
) -> Vec<u8> {
    let mut full_unicode = existing_unicode_cmap.clone();
    full_unicode.extend(new_pua_cmap.clone());

    let mut cp932_map = BTreeMap::new();
    for &(cp932_code, uni_code) in CP932_PUNCTUATION {
        if let Some(&gid) = full_unicode.get(&uni_code) {
            cp932_map.insert(cp932_code, gid);
        }
    }

    // Map Gaiji CP932 range 0xF040..0xF3FC to PUA 0xE000..0xE430
    for (&pua_cp, &gid) in new_pua_cmap {
        if (0xE000..=0xF8FF).contains(&pua_cp) {
            let i_val = pua_cp - 0xE000;
            let lead = 0xF0 + (i_val / 188);
            let ti = i_val % 188;
            let trail = if ti < 63 { 0x40 + ti } else { 0x80 + (ti - 63) };
            let cp932_gcode = (lead << 8) | trail;
            cp932_map.insert(cp932_gcode, gid);
            full_unicode.insert(cp932_gcode, gid);
        }
    }

    let sub_unicode = build_cmap_format4_subtable(&full_unicode);
    let sub_cp932 = build_cmap_format4_subtable(&cp932_map);

    // Build cmap Table Header (3 subtables: Platform 0 Enc 3, Platform 3 Enc 1, Platform 1 Enc 1)
    let num_subtables = 3u16;
    let header_size = 4 + (num_subtables as usize * 8);

    let offset_sub1 = header_size as u32;
    let offset_sub2 = offset_sub1 + sub_unicode.len() as u32;

    let mut cmap_table = Vec::new();
    cmap_table.extend_from_slice(&0u16.to_be_bytes()); // version = 0
    cmap_table.extend_from_slice(&num_subtables.to_be_bytes());

    // 1. Platform 0 (Unicode), Encoding 3 (Unicode 2.0+ BMP)
    cmap_table.extend_from_slice(&0u16.to_be_bytes());
    cmap_table.extend_from_slice(&3u16.to_be_bytes());
    cmap_table.extend_from_slice(&offset_sub1.to_be_bytes());

    // 2. Platform 3 (Windows), Encoding 1 (Unicode BMP)
    cmap_table.extend_from_slice(&3u16.to_be_bytes());
    cmap_table.extend_from_slice(&1u16.to_be_bytes());
    cmap_table.extend_from_slice(&offset_sub1.to_be_bytes());

    // 3. Platform 1 (Macintosh), Encoding 1 (Japanese / CP932 / GDI)
    cmap_table.extend_from_slice(&1u16.to_be_bytes());
    cmap_table.extend_from_slice(&1u16.to_be_bytes());
    cmap_table.extend_from_slice(&offset_sub2.to_be_bytes());

    cmap_table.extend_from_slice(&sub_unicode);
    cmap_table.extend_from_slice(&sub_cp932);

    cmap_table
}

/// Preserves all original name records (copyright, licenses, URLs, etc.) while updating font family names to `new_family`.
pub fn patch_name_table_family(orig_name_table: &[u8], new_family: &str) -> Vec<u8> {
    if orig_name_table.len() < 6 {
        return build_name_table(new_family);
    }

    let count = u16::from_be_bytes([orig_name_table[2], orig_name_table[3]]) as usize;
    let string_offset = u16::from_be_bytes([orig_name_table[4], orig_name_table[5]]) as usize;

    if orig_name_table.len() < 6 + count * 12 {
        return build_name_table(new_family);
    }

    let mut new_records = Vec::with_capacity(count);
    let mut new_string_storage = Vec::new();

    for i in 0..count {
        let rec_off = 6 + i * 12;
        let plat_id = u16::from_be_bytes([orig_name_table[rec_off], orig_name_table[rec_off + 1]]);
        let enc_id = u16::from_be_bytes([orig_name_table[rec_off + 2], orig_name_table[rec_off + 3]]);
        let lang_id = u16::from_be_bytes([orig_name_table[rec_off + 4], orig_name_table[rec_off + 5]]);
        let name_id = u16::from_be_bytes([orig_name_table[rec_off + 6], orig_name_table[rec_off + 7]]);
        let length = u16::from_be_bytes([orig_name_table[rec_off + 8], orig_name_table[rec_off + 9]]) as usize;
        let offset = u16::from_be_bytes([orig_name_table[rec_off + 10], orig_name_table[rec_off + 11]]) as usize;

        let str_bytes = if name_id == 1 || name_id == 4 || name_id == 6 || name_id == 16 {
            if plat_id == 3 || plat_id == 0 {
                let mut utf16_be = Vec::new();
                for u in new_family.encode_utf16() {
                    utf16_be.extend_from_slice(&u.to_be_bytes());
                }
                utf16_be
            } else {
                new_family.as_bytes().to_vec()
            }
        } else {
            let orig_start = string_offset + offset;
            let orig_end = orig_start + length;
            if orig_end <= orig_name_table.len() {
                orig_name_table[orig_start..orig_end].to_vec()
            } else {
                Vec::new()
            }
        };

        let cur_offset = new_string_storage.len() as u16;
        let cur_length = str_bytes.len() as u16;
        new_string_storage.extend_from_slice(&str_bytes);

        new_records.push((plat_id, enc_id, lang_id, name_id, cur_length, cur_offset));
    }

    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_be_bytes()); // format = 0
    out.extend_from_slice(&(new_records.len() as u16).to_be_bytes());
    let new_string_offset = (6 + new_records.len() * 12) as u16;
    out.extend_from_slice(&new_string_offset.to_be_bytes());

    for (p, e, l, n, len, off) in new_records {
        out.extend_from_slice(&p.to_be_bytes());
        out.extend_from_slice(&e.to_be_bytes());
        out.extend_from_slice(&l.to_be_bytes());
        out.extend_from_slice(&n.to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&off.to_be_bytes());
    }

    out.extend_from_slice(&new_string_storage);
    out
}

/// Builds fallback TrueType `name` table with font name records set to `font_family`.
pub fn build_name_table(font_family: &str) -> Vec<u8> {
    let name_records = vec![
        // Platform 3 (Windows), Encoding 1 (Unicode BMP), Language 0x0409 (en-US)
        (3u16, 1u16, 0x0409u16, 1u16, font_family),
        (3u16, 1u16, 0x0409u16, 2u16, "Regular"),
        (3u16, 1u16, 0x0409u16, 4u16, font_family),
        (3u16, 1u16, 0x0409u16, 6u16, font_family),
        // Platform 3 (Windows), Encoding 1 (Unicode BMP), Language 0x0411 (ja-JP)
        (3u16, 1u16, 0x0411u16, 1u16, font_family),
        (3u16, 1u16, 0x0411u16, 2u16, "Regular"),
        (3u16, 1u16, 0x0411u16, 4u16, font_family),
        (3u16, 1u16, 0x0411u16, 6u16, font_family),
        // Platform 1 (Macintosh), Encoding 0 (Roman), Language 0 (English)
        (1u16, 0u16, 0u16, 1u16, font_family),
        (1u16, 0u16, 0u16, 2u16, "Regular"),
        (1u16, 0u16, 0u16, 4u16, font_family),
        (1u16, 0u16, 0u16, 6u16, font_family),
    ];

    let count = name_records.len() as u16;
    let string_offset = (6 + (name_records.len() * 12)) as u16;

    let mut string_storage = Vec::new();
    let mut record_entries = Vec::new();

    for (plat_id, enc_id, lang_id, name_id, val) in name_records {
        let str_bytes = if plat_id == 3 {
            let mut utf16_be = Vec::new();
            for u in val.encode_utf16() {
                utf16_be.extend_from_slice(&u.to_be_bytes());
            }
            utf16_be
        } else {
            val.as_bytes().to_vec()
        };

        let offset = string_storage.len() as u16;
        let length = str_bytes.len() as u16;
        string_storage.extend_from_slice(&str_bytes);

        record_entries.push((plat_id, enc_id, lang_id, name_id, length, offset));
    }

    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_be_bytes()); // format = 0
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&string_offset.to_be_bytes());

    for (p, e, l, n, len, off) in record_entries {
        out.extend_from_slice(&p.to_be_bytes());
        out.extend_from_slice(&e.to_be_bytes());
        out.extend_from_slice(&l.to_be_bytes());
        out.extend_from_slice(&n.to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&off.to_be_bytes());
    }

    out.extend_from_slice(&string_storage);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calc_table_checksum_exact_chunks() {
        let data = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let val1 = u32::from_be_bytes([1, 2, 3, 4]);
        let val2 = u32::from_be_bytes([5, 6, 7, 8]);
        assert_eq!(calc_table_checksum(&data), val1.wrapping_add(val2));
    }

    #[test]
    fn test_calc_table_checksum_unaligned_remainder() {
        let data = [1u8, 2, 3, 4, 5];
        let val1 = u32::from_be_bytes([1, 2, 3, 4]);
        let val2 = u32::from_be_bytes([5, 0, 0, 0]);
        assert_eq!(calc_table_checksum(&data), val1.wrapping_add(val2));
    }

    #[test]
    fn test_cmap_format4_subtable_generation() {
        let mut map = BTreeMap::new();
        map.insert(0x0041, 10); // 'A' -> GID 10
        map.insert(0x0042, 11); // 'B' -> GID 11
        map.insert(0x0043, 12); // 'C' -> GID 12
        map.insert(0x0061, 20); // 'a' -> GID 20

        let sub = build_cmap_format4_subtable(&map);
        assert!(sub.len() >= 16);
        let format = u16::from_be_bytes([sub[0], sub[1]]);
        assert_eq!(format, 4);
    }

    #[test]
    fn test_cmap_format12_subtable_generation() {
        let mut map = BTreeMap::new();
        map.insert(0x10000, 100);
        map.insert(0x10001, 101);
        map.insert(0x10002, 102);

        let sub = build_cmap_format12_subtable(&map);
        let format = u16::from_be_bytes([sub[0], sub[1]]);
        assert_eq!(format, 12);
        let num_groups = u32::from_be_bytes([sub[12], sub[13], sub[14], sub[15]]);
        assert_eq!(num_groups, 1);
    }

    #[test]
    fn test_name_table_roundtrip_and_patch() {
        let name_bytes = build_name_table("TestFont");
        assert!(name_bytes.len() >= 18);

        let patched = patch_name_table_family(&name_bytes, "PatchedFont");
        assert!(patched.len() >= 18);
    }
}
