use clannad_thai_tool_rs::ttf_builder::{build_complete_cmap, build_name_table, SfntFont};
use clannad_thai_tool_rs::ttf_glyph_composer::compose_cluster_glyph;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use ttf_parser::Face;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("=== Testing Pure Rust TTF Patching Pipeline ===");

    let root = PathBuf::from(r"c:\Users\Doomg\Downloads\My-Coding-Project\Clannad-Experimental-Lab");
    let base_font_path = root.join("Build-Font").join("DFRule71-OG.ttf");
    let thai_font_path = PathBuf::from(r"C:\Windows\Fonts\tahoma.ttf");
    let mapping_path = root.join("Rust-Tool").join("thai_pua_mapping.json");

    let base_bytes = fs::read(&base_font_path)?;
    let thai_bytes = fs::read(&thai_font_path)?;
    let mapping_json: serde_json::Value = serde_json::from_str(&fs::read_to_string(&mapping_path)?)?;

    let base_face = Face::parse(&base_bytes, 0)?;
    let thai_face = Face::parse(&thai_bytes, 0)?;

    println!("Base font: {} (upm: {}, glyphs: {})",
        base_font_path.display(),
        base_face.units_per_em(),
        base_face.number_of_glyphs()
    );
    println!("Thai font: {} (upm: {}, glyphs: {})",
        thai_font_path.display(),
        thai_face.units_per_em(),
        thai_face.number_of_glyphs()
    );

    // 1. Extract existing unicode cmap from base font
    let mut existing_unicode_cmap = BTreeMap::new();
    if let Some(cmap) = base_face.tables().cmap {
        for sub in cmap.subtables {
            if sub.is_unicode() {
                sub.codepoints(|cp| {
                    if let Some(gid) = sub.glyph_index(cp) {
                        existing_unicode_cmap.insert(cp, gid.0);
                    }
                });
                break;
            }
        }
    }
    println!("Extracted {} Unicode cmap mappings from base font", existing_unicode_cmap.len());

    // 2. Parse SFNT tables
    let mut sfnt = SfntFont::parse(&base_bytes)?;
    println!("Parsed {} SFNT tables", sfnt.tables.len());

    let orig_loca_bytes = sfnt.tables.get(b"loca").ok_or("loca table missing")?.clone();
    let orig_glyf_bytes = sfnt.tables.get(b"glyf").ok_or("glyf table missing")?.clone();
    let orig_hmtx_bytes = sfnt.tables.get(b"hmtx").ok_or("hmtx table missing")?.clone();
    let orig_num_glyphs = base_face.number_of_glyphs();

    let p2c = mapping_json["pua_to_cluster"].as_object().ok_or("Invalid pua_to_cluster")?;
    println!("Processing {} Thai clusters from pua_to_cluster...", p2c.len());

    // Decode original loca offsets (format 1 - 32 bit): keep entries 0..orig_num_glyphs
    let mut loca_offsets = Vec::with_capacity((orig_num_glyphs as usize) + 1 + p2c.len());
    for i in 0..orig_num_glyphs as usize {
        let off = u32::from_be_bytes([
            orig_loca_bytes[i * 4],
            orig_loca_bytes[i * 4 + 1],
            orig_loca_bytes[i * 4 + 2],
            orig_loca_bytes[i * 4 + 3],
        ]);
        loca_offsets.push(off);
    }

    let mut new_glyf_bytes = orig_glyf_bytes;
    let mut new_hmtx_bytes = orig_hmtx_bytes;
    let mut new_pua_cmap = BTreeMap::new();

    // Sort by PUA codepoint
    let mut sorted_pua: Vec<(u32, String)> = Vec::new();
    for (pua_str, cluster_val) in p2c {
        let hex_str = pua_str.trim_start_matches("0x").trim_start_matches("0X");
        if let Ok(cp) = u32::from_str_radix(hex_str, 16) {
            if let Some(cl_str) = cluster_val.as_str() {
                sorted_pua.push((cp, cl_str.to_string()));
            }
        }
    }
    sorted_pua.sort_by_key(|k| k.0);

    let mut next_gid = orig_num_glyphs;

    for (pua_cp, cluster_str) in &sorted_pua {
        let gid = next_gid;
        next_gid += 1;
        new_pua_cmap.insert(*pua_cp, gid);

        if let Some(comp_glyph) = compose_cluster_glyph(
            cluster_str,
            &thai_face,
            &thai_bytes,
            base_face.units_per_em(),
            1.30,
        ) {
            new_hmtx_bytes.extend_from_slice(&comp_glyph.advance_width.to_be_bytes());
            new_hmtx_bytes.extend_from_slice(&comp_glyph.lsb.to_be_bytes());

            while new_glyf_bytes.len() % 2 != 0 {
                new_glyf_bytes.push(0);
            }
            let glyph_offset = new_glyf_bytes.len() as u32;
            loca_offsets.push(glyph_offset);
            new_glyf_bytes.extend_from_slice(&comp_glyph.raw_glyf_data);
        } else {
            // Empty glyph
            new_hmtx_bytes.extend_from_slice(&500u16.to_be_bytes());
            new_hmtx_bytes.extend_from_slice(&0i16.to_be_bytes());
            let glyph_offset = new_glyf_bytes.len() as u32;
            loca_offsets.push(glyph_offset);
        }
    }

    // Push final end offset for loca
    while new_glyf_bytes.len() % 2 != 0 {
        new_glyf_bytes.push(0);
    }
    loca_offsets.push(new_glyf_bytes.len() as u32);

    let new_total_glyphs = next_gid;
    println!("Total glyphs after patching: {} (+{})", new_total_glyphs, new_total_glyphs - orig_num_glyphs);

    // 3. Build new loca table (format 1)
    let mut new_loca_bytes = Vec::with_capacity(loca_offsets.len() * 4);
    for off in loca_offsets {
        new_loca_bytes.extend_from_slice(&off.to_be_bytes());
    }

    // 4. Update maxp table (numGlyphs at offset 4..6)
    let mut maxp_bytes = sfnt.tables.get(b"maxp").ok_or("maxp table missing")?.clone();
    maxp_bytes[4..6].copy_from_slice(&new_total_glyphs.to_be_bytes());

    // 5. Update hhea table (numberOfHMetrics at offset 34..36)
    let mut hhea_bytes = sfnt.tables.get(b"hhea").ok_or("hhea table missing")?.clone();
    hhea_bytes[34..36].copy_from_slice(&new_total_glyphs.to_be_bytes());

    // 6. Update head table (indexToLocFormat = 1 at offset 50..52)
    let mut head_bytes = sfnt.tables.get(b"head").ok_or("head table missing")?.clone();
    head_bytes[50..52].copy_from_slice(&1u16.to_be_bytes());

    // 7. Build complete cmap table
    let new_cmap_bytes = build_complete_cmap(&existing_unicode_cmap, &new_pua_cmap);

    // 8. Build name table with internal family name 'DFRuLei-W7'
    let new_name_bytes = build_name_table("DFRuLei-W7");

    // Insert modified tables into SFNT
    sfnt.tables.insert(*b"glyf", new_glyf_bytes);
    sfnt.tables.insert(*b"loca", new_loca_bytes);
    sfnt.tables.insert(*b"hmtx", new_hmtx_bytes);
    sfnt.tables.insert(*b"maxp", maxp_bytes);
    sfnt.tables.insert(*b"hhea", hhea_bytes);
    sfnt.tables.insert(*b"head", head_bytes);
    sfnt.tables.insert(*b"cmap", new_cmap_bytes);
    sfnt.tables.insert(*b"name", new_name_bytes);

    // 9. Serialize font
    let output_bytes = sfnt.write_to_bytes()?;
    let out_path = root.join("Rust-Tool").join("test_rust_patched_font.ttf");
    fs::write(&out_path, &output_bytes)?;
    println!("Wrote patched font: {} ({} bytes)", out_path.display(), output_bytes.len());

    // 10. Verify generated font with ttf-parser
    let parsed_face = Face::parse(&output_bytes, 0)?;
    let mut fam = None;
    for n in parsed_face.names() {
        if n.name_id == ttf_parser::name_id::FAMILY && n.is_unicode() {
            fam = n.to_string();
            break;
        }
    }
    println!("Verification parsed successfully! Family: {:?}, glyphs: {}", fam, parsed_face.number_of_glyphs());

    Ok(())
}
