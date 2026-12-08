//! `<vas_g00>` XML metadata parser & writer compatible with `vaconv`.

use std::fmt::Write;
use std::path::Path;

use super::codec::{G00Error, G00Image, G00Part, G00Region};

fn parse_attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = attrs;
    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let Some(eq) = rest.find('=') else {
            break;
        };
        let k = rest[..eq].trim();
        let after_eq = rest[eq + 1..].trim_start();
        let quote = after_eq.chars().next()?;
        if quote != '"' && quote != '\'' {
            break;
        }
        let val_start = &after_eq[quote.len_utf8()..];
        let Some(end_q) = val_start.find(quote) else {
            break;
        };
        let val = &val_start[..end_q];
        if k == key {
            return Some(val);
        }
        rest = &val_start[end_q + quote.len_utf8()..];
    }
    None
}

fn parse_i32_attr(attrs: &str, key: &str) -> Result<i32, G00Error> {
    let raw = parse_attr(attrs, key).unwrap_or("0").trim();
    raw.parse::<i32>()
        .map_err(|e| G00Error::Format(format!("g00 metadata: invalid integer {key}={raw:?}: {e}")))
}

fn parse_u32_attr(attrs: &str, key: &str) -> Result<u32, G00Error> {
    let raw = parse_attr(attrs, key).unwrap_or("0").trim();
    raw.parse::<u32>()
        .map_err(|e| G00Error::Format(format!("g00 metadata: invalid unsigned {key}={raw:?}: {e}")))
}

/// Parses `<vas_g00>` XML metadata text.
pub fn read_metadata_xml(xml: &str) -> Result<(Option<u8>, Vec<G00Region>), G00Error> {
    let vas_start = xml
        .find("<vas_g00")
        .ok_or_else(|| G00Error::Format("g00 metadata: expected <vas_g00> root tag".into()))?;
    let vas_end = xml[vas_start..]
        .find('>')
        .ok_or_else(|| G00Error::Format("g00 metadata: unclosed <vas_g00> tag".into()))?;
    let vas_attrs = &xml[vas_start + "<vas_g00".len()..vas_start + vas_end];
    let format = if let Some(fmt_str) = parse_attr(vas_attrs, "format") {
        let trimmed = fmt_str.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.parse::<u8>().map_err(|_| {
                G00Error::Format(format!("g00 metadata: invalid format {fmt_str:?}"))
            })?)
        }
    } else {
        None
    };

    let mut regions = Vec::new();
    let mut cursor = vas_start + vas_end + 1;
    while let Some(rel_start) = xml[cursor..].find('<') {
        let tag_start = cursor + rel_start;
        if xml[tag_start..].starts_with("<?") || xml[tag_start..].starts_with("<!--") {
            let end = xml[tag_start..].find('>').map_or(xml.len(), |i| tag_start + i + 1);
            cursor = end;
            continue;
        }
        let Some(rel_gt) = xml[tag_start..].find('>') else {
            break;
        };
        let raw_tag = xml[tag_start + 1..tag_start + rel_gt].trim();
        let attrs_slice = raw_tag.trim_end_matches('/').trim();

        if attrs_slice == "region" || attrs_slice.starts_with("region ") || attrs_slice.starts_with("region\t") {
            let attrs = attrs_slice["region".len()..].trim();
            regions.push(G00Region {
                x1: parse_i32_attr(attrs, "x1")?,
                y1: parse_i32_attr(attrs, "y1")?,
                x2: parse_i32_attr(attrs, "x2")?,
                y2: parse_i32_attr(attrs, "y2")?,
                origin_x: 0,
                origin_y: 0,
                parts: Vec::new(),
            });
        } else if attrs_slice == "origin" || attrs_slice.starts_with("origin ") || attrs_slice.starts_with("origin\t") {
            if let Some(last) = regions.last_mut() {
                let attrs = attrs_slice["origin".len()..].trim();
                last.origin_x = parse_i32_attr(attrs, "x")?;
                last.origin_y = parse_i32_attr(attrs, "y")?;
            }
        } else if attrs_slice == "part" || attrs_slice.starts_with("part ") || attrs_slice.starts_with("part\t") {
            if let Some(last) = regions.last_mut() {
                let attrs = attrs_slice["part".len()..].trim();
                last.parts.push(G00Part {
                    x: parse_i32_attr(attrs, "x")?,
                    y: parse_i32_attr(attrs, "y")?,
                    width: parse_u32_attr(attrs, "w")?,
                    height: parse_u32_attr(attrs, "h")?,
                    trans: parse_i32_attr(attrs, "trans")?,
                });
            }
        }

        cursor = tag_start + rel_gt + 1;
    }

    Ok((format, regions))
}

/// Reads a `<vas_g00>` XML metadata file from disk.
pub fn read_metadata_file<P: AsRef<Path>>(path: P) -> Result<(Option<u8>, Vec<G00Region>), G00Error> {
    let xml = std::fs::read_to_string(path)?;
    read_metadata_xml(&xml)
}

/// Serializes `<vas_g00>` XML metadata for a `G00Image`.
pub fn write_metadata_xml(img: &G00Image) -> String {
    let owned_default;
    let regions: &[G00Region] = if img.regions.is_empty() && img.format == 2 {
        owned_default = [G00Region::full_image(img.width, img.height)];
        &owned_default
    } else {
        &img.regions
    };

    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(out, "<vas_g00 format=\"{}\">", img.format);
    let _ = writeln!(out, "  <regions>");
    for r in regions {
        if r.origin_x != 0 || r.origin_y != 0 {
            let _ = writeln!(
                out,
                "    <region x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">",
                r.x1, r.y1, r.x2, r.y2
            );
            let _ = writeln!(out, "      <origin x=\"{}\" y=\"{}\"></origin>", r.origin_x, r.origin_y);
            let _ = writeln!(out, "    </region>");
        } else {
            let _ = writeln!(
                out,
                "    <region x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"></region>",
                r.x1, r.y1, r.x2, r.y2
            );
        }
    }
    let _ = writeln!(out, "  </regions>");
    let _ = writeln!(out, "</vas_g00>");
    out
}

/// Writes `<vas_g00>` XML metadata to disk.
pub fn write_metadata_file<P: AsRef<Path>>(path: P, img: &G00Image) -> Result<(), G00Error> {
    if let Some(parent) = path.as_ref().parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, write_metadata_xml(img))?;
    Ok(())
}
