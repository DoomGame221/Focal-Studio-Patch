//! Single-file and parallel (`rayon`) batch conversion workflows for G00 <-> PNG.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::codec::{
    read_g00_file, read_png_file, write_g00_file, write_png_file, G00Error, G00Region,
};
use super::metadata::{read_metadata_file, write_metadata_file};

/// Output G00 format policy for `PNG -> G00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum G00FormatChoice {
    /// Use XML metadata if present, otherwise Format 2 if alpha < 255 exists, else Format 0.
    Auto,
    Format0,
    Format1,
    Format2,
}

impl std::str::FromStr for G00FormatChoice {
    type Err = G00Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "0" => Ok(Self::Format0),
            "1" => Ok(Self::Format1),
            "2" => Ok(Self::Format2),
            other => Err(G00Error::Format(format!(
                "Unknown G00 format {other:?} (expected auto, 0, 1, or 2)"
            ))),
        }
    }
}

/// Summary of a batch G00 <-> PNG conversion run.
#[derive(Debug, Clone)]
pub struct BatchReport {
    pub total: usize,
    pub succeeded: usize,
    /// Number of `<vas_g00>` XML files written (`G00 -> PNG`) or matched/loaded (`PNG -> G00`).
    pub xml_count: usize,
    pub failed: Vec<(PathBuf, String)>,
}

fn find_xml_case_insensitive(dir: &Path, stem_lower: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
            && p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.to_ascii_lowercase() == stem_lower)
        {
            return Some(p);
        }
    }
    None
}

fn find_xml_for_png_single(
    input: &Path,
    meta_path: Option<&Path>,
) -> Result<Option<PathBuf>, G00Error> {
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let xml_name = format!("{stem}.xml");
    let stem_lower = stem.to_ascii_lowercase();

    match meta_path {
        Some(mp) => {
            if mp.is_file() {
                return Ok(Some(mp.to_path_buf()));
            }
            if mp.is_dir() {
                let exact = mp.join(&xml_name);
                if exact.is_file() {
                    return Ok(Some(exact));
                }
                let sub_dir = mp.join("xml");
                if sub_dir.is_dir() {
                    let sub_exact = sub_dir.join(&xml_name);
                    if sub_exact.is_file() {
                        return Ok(Some(sub_exact));
                    }
                    if let Some(found) = find_xml_case_insensitive(&sub_dir, &stem_lower) {
                        return Ok(Some(found));
                    }
                }
                if let Some(found) = find_xml_case_insensitive(mp, &stem_lower) {
                    return Ok(Some(found));
                }
                return Ok(None);
            }
            Err(G00Error::Format(format!(
                "XML metadata path not found: {}",
                mp.display()
            )))
        }
        None => {
            let sibling = input.with_extension("xml");
            if sibling.is_file() {
                return Ok(Some(sibling));
            }
            if let Some(parent) = input.parent() {
                let xml_sub = parent.join("xml");
                if xml_sub.is_dir() {
                    let sub_exact = xml_sub.join(&xml_name);
                    if sub_exact.is_file() {
                        return Ok(Some(sub_exact));
                    }
                    if let Some(found) = find_xml_case_insensitive(&xml_sub, &stem_lower) {
                        return Ok(Some(found));
                    }
                }
            }
            Ok(None)
        }
    }
}

fn convert_g00_to_png_single_inner(
    input: &Path,
    output: Option<&Path>,
    meta_path: Option<&Path>,
    no_meta: bool,
) -> Result<(PathBuf, bool), G00Error> {
    let img = read_g00_file(input)?;
    let out_png = match output {
        Some(p) => {
            if p.is_dir() {
                p.join(
                    input
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                        + ".png",
                )
            } else {
                p.to_path_buf()
            }
        }
        None => input.with_extension("png"),
    };

    write_png_file(&out_png, &img)?;

    let mut xml_written = false;
    if !no_meta && img.format == 2 {
        let out_meta = match meta_path {
            Some(mp) => {
                let treat_as_dir = mp.is_dir()
                    || mp
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_none_or(|e| !e.eq_ignore_ascii_case("xml"));
                if treat_as_dir {
                    mp.join(
                        out_png
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string()
                            + ".xml",
                    )
                } else {
                    mp.to_path_buf()
                }
            }
            None => out_png.with_extension("xml"),
        };
        write_metadata_file(&out_meta, &img)?;
        xml_written = true;
    }

    Ok((out_png, xml_written))
}

/// Converts a single `.g00` file to `.png` (plus `<stem>.xml` when Format 2 and `!no_meta`).
pub fn convert_g00_to_png_single(
    input: &Path,
    output: Option<&Path>,
    meta_path: Option<&Path>,
    no_meta: bool,
) -> Result<PathBuf, G00Error> {
    convert_g00_to_png_single_inner(input, output, meta_path, no_meta).map(|(p, _)| p)
}

fn convert_png_to_g00_single_inner(
    input: &Path,
    output: Option<&Path>,
    format: G00FormatChoice,
    meta_path: Option<&Path>,
    no_meta: bool,
    compress: bool,
) -> Result<(PathBuf, bool), G00Error> {
    let mut img = read_png_file(input)?;
    let mut loaded_meta = false;

    if !no_meta {
        if let Some(mp) = find_xml_for_png_single(input, meta_path)? {
            let (meta_fmt, regions) = read_metadata_file(&mp)?;
            loaded_meta = true;
            if let Some(f) = meta_fmt {
                img.format = f;
            }
            if !regions.is_empty() {
                img.regions = regions;
                if img.format == 0 {
                    img.format = 2;
                }
            }
        }
    }

    match format {
        G00FormatChoice::Auto => {
            if !loaded_meta {
                let has_alpha = img.rgba.chunks_exact(4).any(|px| px[3] < 255);
                img.format = if has_alpha { 2 } else { 0 };
            }
        }
        G00FormatChoice::Format0 => img.format = 0,
        G00FormatChoice::Format1 => img.format = 1,
        G00FormatChoice::Format2 => img.format = 2,
    }

    if img.format == 2 && img.regions.is_empty() {
        img.regions = vec![G00Region::full_image(img.width, img.height)];
    }

    let out_g00 = match output {
        Some(p) => {
            if p.is_dir() {
                p.join(
                    input
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                        + ".g00",
                )
            } else {
                p.to_path_buf()
            }
        }
        None => input.with_extension("g00"),
    };

    write_g00_file(&out_g00, &img, compress)?;
    Ok((out_g00, loaded_meta))
}

/// Converts a single `.png` file to `.g00` (loading `<stem>.xml` metadata when present and `!no_meta`).
pub fn convert_png_to_g00_single(
    input: &Path,
    output: Option<&Path>,
    format: G00FormatChoice,
    meta_path: Option<&Path>,
    no_meta: bool,
    compress: bool,
) -> Result<PathBuf, G00Error> {
    convert_png_to_g00_single_inner(input, output, format, meta_path, no_meta, compress)
        .map(|(p, _)| p)
}

fn collect_files_with_ext(
    dir: &Path,
    ext_lower: &str,
    recursive: bool,
) -> Result<Vec<PathBuf>, G00Error> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        for entry in std::fs::read_dir(&cur)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                if recursive {
                    stack.push(path);
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case(ext_lower))
            {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn index_xml_files_by_stem(dir: &Path) -> Result<HashMap<String, PathBuf>, G00Error> {
    let xmls = collect_files_with_ext(dir, "xml", true)?;
    let mut map = HashMap::with_capacity(xmls.len());
    for path in xmls {
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            map.entry(stem.to_ascii_lowercase()).or_insert(path);
        }
    }
    Ok(map)
}

fn run_with_jobs<T, F>(jobs: usize, f: F) -> Result<T, G00Error>
where
    F: FnOnce() -> T + Send,
    T: Send,
{
    if jobs == 0 {
        Ok(f())
    } else {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(jobs)
            .build()
            .map_err(|e| G00Error::Format(format!("Failed to build rayon thread pool: {e}")))?;
        Ok(pool.install(f))
    }
}

/// Converts a directory of `.g00` files to `.png` (+ `.xml` for Format 2) in parallel via `rayon`.
pub fn convert_g00_to_png_batch(
    input_dir: &Path,
    output_dir: &Path,
    recursive: bool,
    meta_dir: Option<&Path>,
    no_meta: bool,
    jobs: usize,
) -> Result<BatchReport, G00Error> {
    if !input_dir.is_dir() {
        return Err(G00Error::Format(format!(
            "Input path is not a directory: {}",
            input_dir.display()
        )));
    }
    std::fs::create_dir_all(output_dir)?;
    if let Some(mdir) = meta_dir {
        if !no_meta {
            std::fs::create_dir_all(mdir)?;
        }
    }
    let files = collect_files_with_ext(input_dir, "g00", recursive)?;
    let total = files.len();

    let results: Vec<Result<bool, (PathBuf, String)>> = run_with_jobs(jobs, || {
        files
            .par_iter()
            .map(|src| {
                let rel = src.strip_prefix(input_dir).unwrap_or(src.as_path());
                let dst = output_dir.join(rel).with_extension("png");
                let xml_dst = meta_dir.map(|mdir| {
                    if recursive {
                        mdir.join(rel).with_extension("xml")
                    } else {
                        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
                        mdir.join(format!("{stem}.xml"))
                    }
                });
                convert_g00_to_png_single_inner(src, Some(&dst), xml_dst.as_deref(), no_meta)
                    .map(|(_, wrote_xml)| wrote_xml)
                    .map_err(|e| (src.clone(), e.to_string()))
            })
            .collect()
    })?;

    let mut succeeded = 0usize;
    let mut xml_count = 0usize;
    let mut failed = Vec::new();
    for res in results {
        match res {
            Ok(wrote_xml) => {
                succeeded += 1;
                if wrote_xml {
                    xml_count += 1;
                }
            }
            Err(err) => failed.push(err),
        }
    }

    Ok(BatchReport {
        total,
        succeeded,
        xml_count,
        failed,
    })
}

/// Converts a directory of `.png` files (with optional `.xml` metadata) to `.g00` in parallel via `rayon`.
#[allow(clippy::too_many_arguments)]
pub fn convert_png_to_g00_batch(
    input_dir: &Path,
    output_dir: &Path,
    recursive: bool,
    format: G00FormatChoice,
    meta_dir: Option<&Path>,
    no_meta: bool,
    compress: bool,
    jobs: usize,
) -> Result<BatchReport, G00Error> {
    if !input_dir.is_dir() {
        return Err(G00Error::Format(format!(
            "Input path is not a directory: {}",
            input_dir.display()
        )));
    }
    let xml_index = match (meta_dir, no_meta) {
        (Some(mdir), false) => {
            if !mdir.is_dir() {
                return Err(G00Error::Format(format!(
                    "XML metadata directory not found: {}",
                    mdir.display()
                )));
            }
            Some(index_xml_files_by_stem(mdir)?)
        }
        _ => None,
    };

    std::fs::create_dir_all(output_dir)?;
    let files = collect_files_with_ext(input_dir, "png", recursive)?;
    let total = files.len();

    let results: Vec<Result<bool, (PathBuf, String)>> = run_with_jobs(jobs, || {
        files
            .par_iter()
            .map(|src| {
                let rel = src.strip_prefix(input_dir).unwrap_or(src.as_path());
                let dst = output_dir.join(rel).with_extension("g00");
                let xml_override = meta_dir.and_then(|mdir| {
                    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
                    let xml_name = format!("{stem}.xml");
                    if recursive {
                        let c = mdir.join(rel).with_extension("xml");
                        if c.is_file() {
                            return Some(c);
                        }
                    }
                    let direct = mdir.join(&xml_name);
                    if direct.is_file() {
                        return Some(direct);
                    }
                    let sub_xml = mdir.join("xml").join(&xml_name);
                    if sub_xml.is_file() {
                        return Some(sub_xml);
                    }
                    xml_index
                        .as_ref()
                        .and_then(|idx| idx.get(&stem.to_ascii_lowercase()).cloned())
                });
                convert_png_to_g00_single_inner(
                    src,
                    Some(&dst),
                    format,
                    xml_override.as_deref(),
                    no_meta,
                    compress,
                )
                .map(|(_, used_xml)| used_xml)
                .map_err(|e| (src.clone(), e.to_string()))
            })
            .collect()
    })?;

    let mut succeeded = 0usize;
    let mut xml_count = 0usize;
    let mut failed = Vec::new();
    for res in results {
        match res {
            Ok(used_xml) => {
                succeeded += 1;
                if used_xml {
                    xml_count += 1;
                }
            }
            Err(err) => failed.push(err),
        }
    }

    Ok(BatchReport {
        total,
        succeeded,
        xml_count,
        failed,
    })
}
