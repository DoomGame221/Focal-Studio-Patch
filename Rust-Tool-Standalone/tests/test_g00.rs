//! Verification suite for Pure Rust RealLive G00 <-> PNG codec and parallel batch conversion.

use std::path::Path;
use tempfile::TempDir;

use clannad_tool_standalone::g00::{
    convert_g00_to_png_batch, convert_g00_to_png_single, convert_png_to_g00_batch,
    convert_png_to_g00_single, decode_g00, encode_g00, read_g00_file, read_metadata_xml,
    read_png_file, write_metadata_xml, write_png_file, G00FormatChoice, G00Image, G00Region,
};

#[test]
fn test_g00_format0_synthetic_roundtrip() {
    let w = 16u32;
    let h = 12u32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            rgba.extend_from_slice(&[(x * 16) as u8, (y * 20) as u8, ((x + y) * 7) as u8, 255]);
        }
    }
    let img = G00Image {
        width: w,
        height: h,
        format: 0,
        rgba: rgba.clone(),
        regions: Vec::new(),
    };
    let encoded = encode_g00(&img, false).expect("encode fmt0");
    assert_eq!(encoded[0], 0);
    let decoded = decode_g00(&encoded).expect("decode fmt0");
    assert_eq!(decoded.width, w);
    assert_eq!(decoded.height, h);
    assert_eq!(decoded.format, 0);
    assert_eq!(decoded.rgba, rgba);
}

#[test]
fn test_g00_format1_synthetic_roundtrip_and_color_limit() {
    let w = 8u32;
    let h = 8u32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let v = ((x + y) % 4) as u8 * 60;
            rgba.extend_from_slice(&[v, 255 - v, 128, if (x + y) % 2 == 0 { 255 } else { 180 }]);
        }
    }
    let img = G00Image {
        width: w,
        height: h,
        format: 1,
        rgba: rgba.clone(),
        regions: Vec::new(),
    };
    let encoded = encode_g00(&img, false).expect("encode fmt1");
    assert_eq!(encoded[0], 1);
    let decoded = decode_g00(&encoded).expect("decode fmt1");
    assert_eq!(decoded.rgba, rgba);

    // >256 unique colors must error cleanly
    let mut too_many = Vec::with_capacity(300 * 4);
    for i in 0..300u32 {
        too_many.extend_from_slice(&[(i & 0xFF) as u8, ((i >> 8) & 0xFF) as u8, 42, 255]);
    }
    let bad = G00Image {
        width: 300,
        height: 1,
        format: 1,
        rgba: too_many,
        regions: Vec::new(),
    };
    assert!(encode_g00(&bad, false).is_err());
}

#[test]
fn test_g00_format2_multi_region_and_xml_roundtrip() {
    let w = 20u32;
    let h = 16u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..6 {
        for x in 0..8 {
            let i = (y * w as usize + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[200, 100, 50, 220]);
        }
    }
    for y in 8..15 {
        for x in 10..19 {
            let i = (y * w as usize + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[30, 180, 240, 150]);
        }
    }
    let regions = vec![
        G00Region {
            x1: 0,
            y1: 0,
            x2: 7,
            y2: 5,
            origin_x: 3,
            origin_y: 4,
            parts: Vec::new(),
        },
        G00Region {
            x1: 10,
            y1: 8,
            x2: 18,
            y2: 14,
            origin_x: 1,
            origin_y: 2,
            parts: Vec::new(),
        },
    ];
    let img = G00Image {
        width: w,
        height: h,
        format: 2,
        rgba: rgba.clone(),
        regions: regions.clone(),
    };

    let xml = write_metadata_xml(&img);
    let (parsed_fmt, parsed_regions) = read_metadata_xml(&xml).expect("parse xml");
    assert_eq!(parsed_fmt, Some(2));
    assert_eq!(parsed_regions.len(), 2);
    assert_eq!(parsed_regions[0].origin_x, 3);
    assert_eq!(parsed_regions[1].x1, 10);

    for compress in [false, true] {
        let g00_bytes = encode_g00(&img, compress).expect("encode fmt2");
        assert_eq!(g00_bytes[0], 2);
        let decoded = decode_g00(&g00_bytes).expect("decode fmt2");
        assert_eq!(decoded.width, w);
        assert_eq!(decoded.height, h);
        assert_eq!(decoded.rgba, rgba);
        assert_eq!(decoded.regions.len(), 2);
        assert_eq!(decoded.regions[0].origin_x, 3);
    }
}

#[test]
fn test_g00_parallel_batch_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let g00_in = tmp.path().join("g00_in");
    let png_out = tmp.path().join("png_out");
    let g00_repacked = tmp.path().join("g00_repacked");
    std::fs::create_dir_all(g00_in.join("sub")).unwrap();

    let img0 = G00Image {
        width: 8,
        height: 8,
        format: 0,
        rgba: vec![120u8; 8 * 8 * 4].chunks(4).flat_map(|c| [c[0], c[0], 200, 255]).collect(),
        regions: Vec::new(),
    };
    let img2 = G00Image {
        width: 10,
        height: 10,
        format: 2,
        rgba: vec![50u8, 100, 150, 128].repeat(100),
        regions: vec![G00Region::full_image(10, 10)],
    };

    std::fs::write(g00_in.join("a.g00"), encode_g00(&img0, false).unwrap()).unwrap();
    std::fs::write(g00_in.join("sub").join("b.g00"), encode_g00(&img2, true).unwrap()).unwrap();

    let rep1 = convert_g00_to_png_batch(&g00_in, &png_out, true, None, false, 2).expect("batch g00->png");
    assert_eq!(rep1.total, 2);
    assert_eq!(rep1.succeeded, 2);
    assert_eq!(rep1.xml_count, 1);
    assert!(rep1.failed.is_empty());
    assert!(png_out.join("a.png").is_file());
    assert!(png_out.join("sub").join("b.png").is_file());
    assert!(png_out.join("sub").join("b.xml").is_file());

    let rep2 = convert_png_to_g00_batch(
        &png_out,
        &g00_repacked,
        true,
        G00FormatChoice::Auto,
        None,
        false,
        true,
        2,
    )
    .expect("batch png->g00");
    assert_eq!(rep2.total, 2);
    assert_eq!(rep2.succeeded, 2);
    assert!(rep2.failed.is_empty());

    let dec0 = read_g00_file(g00_repacked.join("a.g00")).unwrap();
    assert_eq!(dec0.format, 0);
    assert_eq!(dec0.rgba, img0.rgba);
    let dec2 = read_g00_file(g00_repacked.join("sub").join("b.g00")).unwrap();
    assert_eq!(dec2.format, 2);
    assert_eq!(dec2.rgba, img2.rgba);
}

#[test]
fn test_g00_real_steam_assets_pixel_identical_roundtrip() {
    let steam_g00 = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\CLANNAD\g00");
    if !steam_g00.is_dir() {
        return;
    }

    let tmp = TempDir::new().unwrap();
    let cases = [
        ("AKA.g00", 0u8, false),
        ("STT_WAR00.g00", 1u8, false),
        ("cgak10.g00", 2u8, true),
    ];

    for (filename, expected_fmt, compress_fmt2) in cases {
        let src = steam_g00.join(filename);
        if !src.is_file() {
            continue;
        }
        let orig = read_g00_file(&src).expect("decode real Steam g00");
        assert_eq!(orig.format, expected_fmt, "unexpected format for {filename}");

        let png_path = tmp.path().join(filename).with_extension("png");
        let repacked_path = tmp.path().join(format!("repacked_{filename}"));

        convert_g00_to_png_single(&src, Some(&png_path), None, false).expect("g00 -> png");
        let png_loaded = read_png_file(&png_path).expect("read written png");
        assert_eq!(png_loaded.rgba, orig.rgba, "PNG mismatch for {filename}");

        let fmt_choice = match expected_fmt {
            0 => G00FormatChoice::Format0,
            1 => G00FormatChoice::Format1,
            2 => G00FormatChoice::Auto, // picks Format 2 + regions from XML
            _ => unreachable!(),
        };
        convert_png_to_g00_single(&png_path, Some(&repacked_path), fmt_choice, None, false, compress_fmt2)
            .expect("png -> g00");

        let reloaded = read_g00_file(&repacked_path).expect("re-decode g00");
        assert_eq!(reloaded.format, expected_fmt);
        assert_eq!(reloaded.width, orig.width);
        assert_eq!(reloaded.height, orig.height);
        assert_eq!(reloaded.rgba, orig.rgba, "RGBA round-trip mismatch for {filename}");
        if expected_fmt == 2 {
            assert_eq!(reloaded.regions.len(), orig.regions.len());
        }
    }

    // Also verify write_png_file directly works on grayscale/opaque image
    let direct_png = tmp.path().join("direct.png");
    let sample = G00Image {
        width: 4,
        height: 4,
        format: 0,
        rgba: vec![255; 4 * 4 * 4],
        regions: Vec::new(),
    };
    write_png_file(&direct_png, &sample).unwrap();
    assert_eq!(read_png_file(&direct_png).unwrap().rgba, sample.rgba);
}

#[test]
fn test_g00_separate_xml_folder_and_auto_xml_subfolder() {
    let tmp = TempDir::new().unwrap();
    let g00_in = tmp.path().join("g00_in");
    let png_out = tmp.path().join("png_out");
    let xml_out = tmp.path().join("xml_out");
    let g00_out = tmp.path().join("g00_out");
    std::fs::create_dir_all(&g00_in).unwrap();

    let regions = vec![G00Region {
        x1: 1,
        y1: 2,
        x2: 9,
        y2: 8,
        origin_x: 4,
        origin_y: 5,
        parts: Vec::new(),
    }];
    let w = 12u32;
    let h = 10u32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 2..=8 {
        for x in 1..=9 {
            let i = (y * w as usize + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[90, 120, 200, 180]);
        }
    }
    let img2 = G00Image {
        width: w,
        height: h,
        format: 2,
        rgba,
        regions,
    };
    std::fs::write(g00_in.join("sprite.g00"), encode_g00(&img2, true).unwrap()).unwrap();

    // 1. G00 -> PNG with dedicated XML output directory
    let rep1 = convert_g00_to_png_batch(&g00_in, &png_out, false, Some(&xml_out), false, 2)
        .expect("g00 -> png with meta_dir");
    assert_eq!(rep1.total, 1);
    assert_eq!(rep1.succeeded, 1);
    assert_eq!(rep1.xml_count, 1);
    assert!(png_out.join("sprite.png").is_file());
    assert!(xml_out.join("sprite.xml").is_file());
    assert!(!png_out.join("sprite.xml").exists());

    // 2. PNG -> G00 with dedicated XML input directory
    let rep2 = convert_png_to_g00_batch(
        &png_out,
        &g00_out,
        false,
        G00FormatChoice::Auto,
        Some(&xml_out),
        false,
        true,
        2,
    )
    .expect("png -> g00 with meta_dir");
    assert_eq!(rep2.total, 1);
    assert_eq!(rep2.succeeded, 1);
    assert_eq!(rep2.xml_count, 1);

    let reloaded = read_g00_file(g00_out.join("sprite.g00")).unwrap();
    assert_eq!(reloaded.format, 2);
    assert_eq!(reloaded.regions.len(), 1);
    assert_eq!(reloaded.regions[0].x1, 1);
    assert_eq!(reloaded.regions[0].origin_x, 4);
    assert_eq!(reloaded.rgba, img2.rgba);

    // 3. Auto-detect <png_dir>/xml/<stem>.xml when meta_dir is None (Images/Thai/xml layout)
    let sub_xml_dir = png_out.join("xml");
    std::fs::create_dir_all(&sub_xml_dir).unwrap();
    std::fs::copy(xml_out.join("sprite.xml"), sub_xml_dir.join("sprite.xml")).unwrap();
    let g00_auto = tmp.path().join("g00_auto");
    let rep3 = convert_png_to_g00_batch(
        &png_out,
        &g00_auto,
        false,
        G00FormatChoice::Auto,
        None,
        false,
        false,
        2,
    )
    .expect("png -> g00 auto xml subfolder");
    assert_eq!(rep3.xml_count, 1);
    let reloaded_auto = read_g00_file(g00_auto.join("sprite.g00")).unwrap();
    assert_eq!(reloaded_auto.format, 2);
    assert_eq!(reloaded_auto.regions[0].origin_y, 5);
}
